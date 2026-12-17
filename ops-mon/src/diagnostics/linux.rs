use super::*;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    sync::atomic::Ordering,
    time::Instant,
};

const MAX_PROCESSES: usize = 2048;
const MAX_ENTRIES: usize = 4096;
const SCAN_TIME: Duration = Duration::from_millis(100);
const MAX_TABLE: usize = 512 * 1024;
const MAX_PROCESS: usize = 8 * 1024;

fn bounded(path: impl AsRef<Path>, limit: usize) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other("procfs record exceeds read limit"));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_field<T>(path: &str, parse: impl FnOnce(&str) -> Option<T>) -> Field<T> {
    match bounded(path, MAX_TABLE) {
        Ok(text) => parse(&text).map_or(Field::Unavailable, Field::Value),
        Err(error) => read_error(error),
    }
}

fn columns<const N: usize>(fields: &[&str], indexes: [usize; N]) -> Option<[u64; N]> {
    let mut result = [0; N];
    for (value, index) in result.iter_mut().zip(indexes) {
        *value = fields.get(index)?.parse().ok()?;
    }
    Some(result)
}

pub(crate) fn read(stop: &AtomicBool) -> Raw {
    let cores = read_field("/proc/stat", |text| {
        text.lines()
            .skip(1)
            .take_while(|line| line.starts_with("cpu"))
            .map(|line| {
                let fields: Vec<_> = line.split_ascii_whitespace().collect();
                Some((
                    fields.first()?.to_string(),
                    columns(&fields, [1, 2, 3, 4, 5, 6, 7, 8])?,
                ))
            })
            .collect()
    });
    let devices = read_field("/proc/diskstats", |text| {
        text.lines()
            .map(|line| {
                let fields: Vec<_> = line.split_ascii_whitespace().collect();
                // Major/minor participates in identity even when a name is reused.
                let id = format!("{} {}:{}", fields.get(2)?, fields.first()?, fields.get(1)?);
                Some((id, columns(&fields, [5, 9, 12])?))
            })
            .collect()
    });
    let interfaces = read_field("/proc/net/dev", |text| {
        text.lines()
            .skip(2)
            .map(|line| {
                let (name, counters) = line.rsplit_once(':')?;
                let fields: Vec<_> = counters.split_ascii_whitespace().collect();
                Some((name.trim().to_owned(), columns(&fields, [0, 8])?))
            })
            .collect()
    });
    let pressure = [
        "/proc/pressure/cpu",
        "/proc/pressure/memory",
        "/proc/pressure/io",
    ]
    .map(|path| read_field(path, crate::sample::pressure));
    // SAFETY: these selectors require no pointers and are constant for this system.
    let (ticks, pages) = unsafe {
        (
            libc::sysconf(libc::_SC_CLK_TCK),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    let (processes, scan_limited) = if ticks > 0 && pages > 0 {
        scan(stop, pages as u64)
    } else {
        (Field::Unavailable, false)
    };
    Raw {
        cores,
        devices,
        interfaces,
        pressure,
        processes,
        scan_limited,
        ticks_per_second: ticks.max(1) as f64,
    }
}

fn scan(stop: &AtomicBool, page_bytes: u64) -> (Field<BTreeMap<u32, Process>>, bool) {
    let begin = Instant::now();
    let entries = match fs::read_dir("/proc") {
        Ok(entries) => entries,
        Err(error) => return (read_error(error), false),
    };
    let mut rows = BTreeMap::new();
    let mut restricted = false;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_ENTRIES
            || rows.len() >= MAX_PROCESSES
            || begin.elapsed() >= SCAN_TIME
            || stop.load(Ordering::Relaxed)
        {
            return (Field::Value(rows), true);
        }
        let Ok(entry) = entry else {
            continue;
        };
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let path = entry.path();
        let text = match bounded(path.join("stat"), MAX_PROCESS) {
            Ok(text) => text,
            Err(error) => {
                restricted |= error.kind() == io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        let Some(mut row) = parse_process(&text, page_bytes) else {
            continue;
        };
        row.io = match bounded(path.join("io"), MAX_PROCESS) {
            Ok(text) => parse_io(&text).map_or(Field::Unavailable, Field::Value),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => read_error(error),
        };
        // A process can disappear or be reused between stat and the I/O read.
        if bounded(path.join("stat"), MAX_PROCESS)
            .ok()
            .and_then(|text| parse_process(&text, page_bytes))
            .is_some_and(|current| current.start == row.start)
        {
            rows.insert(pid, row);
        }
    }
    if rows.is_empty() && restricted {
        (Field::Restricted, false)
    } else {
        (Field::Value(rows), restricted)
    }
}

fn parse_process(text: &str, page_bytes: u64) -> Option<Process> {
    let (_, tail) = text.split_once('(')?;
    let (name, stat) = tail.rsplit_once(')')?;
    let fields: Vec<_> = stat.split_ascii_whitespace().collect();
    let [user, system, start] = columns(&fields, [11, 12, 19])?;
    let rss = fields
        .get(21)?
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(page_bytes));
    let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    Some(Process {
        group: fields.get(2)?.parse().ok()?,
        name,
        start,
        ticks: user.checked_add(system)?,
        rss: rss.map_or(Field::Unavailable, Field::Value),
        io: Field::Unavailable,
    })
}

fn parse_io(text: &str) -> Option<[u64; 2]> {
    let field = |key| {
        text.lines()
            .find_map(|line| line.strip_prefix(key))?
            .trim()
            .parse()
            .ok()
    };
    Some([field("read_bytes:")?, field("write_bytes:")?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proc_stat_uses_final_parenthesis_and_native_units() {
        let mut fields = ["0"; 22];
        fields[0] = "R";
        fields[11] = "37";
        fields[12] = "13";
        fields[19] = "600";
        fields[21] = "12";
        let stat = format!("42 (task) helper\u{1b}) {}", fields.join(" "));
        let row = parse_process(&stat, 4096).unwrap();
        assert_eq!(row.name, "task) helper");
        assert_eq!(row.start, 600);
        assert_eq!(row.ticks, 50);
        assert_eq!(row.rss, Field::Value(49152));
        assert_eq!(
            parse_io("rchar: 999\nread_bytes: 512\nwrite_bytes: 1024"),
            Some([512, 1024])
        );
        assert_eq!(parse_io("rchar: 999\nwrite_bytes: 1024"), None);
    }
}
