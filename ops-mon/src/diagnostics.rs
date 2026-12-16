//! Dashboard-only local details. These records never enter MachineSample.
use crate::profile::Metric;
use crate::sample::{Observation, Reading};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::atomic::AtomicBool,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field<T> {
    Value(T),
    Baseline,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Restricted,
    Unavailable,
    Unsupported,
}

impl<T> Field<T> {
    pub fn value(self) -> Option<T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }
}

type Counters<const N: usize> = BTreeMap<String, [u64; N]>;
type CounterRows<T> = Field<Vec<(String, Field<T>)>>;

struct Process {
    group: u32,
    name: String,
    start: u64,
    ticks: u64,
    rss: Field<u64>,
    io: Field<[u64; 2]>,
}

pub struct Raw {
    cores: Field<Counters<8>>,
    devices: Field<Counters<3>>,
    interfaces: Field<Counters<2>>,
    pressure: [Field<f64>; 3],
    processes: Field<BTreeMap<u32, Process>>,
    scan_limited: bool,
    ticks_per_second: f64,
}

#[cfg(target_os = "linux")]
#[path = "diagnostics/linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::read;

#[cfg(not(target_os = "linux"))]
pub fn read(_: &AtomicBool) -> Raw {
    Raw {
        cores: native_cores(),
        devices: Field::Unsupported,
        interfaces: Field::Unsupported,
        pressure: [Field::Unsupported; 3],
        processes: Field::Unsupported,
        scan_limited: false,
        ticks_per_second: 1.,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn native_cores() -> Field<Counters<8>> {
    Field::Unsupported
}

#[cfg(target_os = "macos")]
#[allow(deprecated)]
fn native_cores() -> Field<Counters<8>> {
    use std::{ptr, slice, sync::OnceLock};
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    let host = *HOST.get_or_init(|| unsafe { libc::mach_host_self() });
    let (mut cpus, mut words) = (0, 0);
    let mut info = ptr::null_mut();
    // SAFETY: Mach fills the out parameters and allocates the returned buffer.
    let status = unsafe {
        libc::host_processor_info(
            host,
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut cpus,
            &mut info,
            &mut words,
        )
    };
    if status != 0 || info.is_null() {
        return Field::Unavailable;
    }
    let mut cores = BTreeMap::new();
    if cpus.checked_mul(4) == Some(words) && words > 0 {
        // SAFETY: the buffer contains words initialized by Mach until deallocation.
        let values = unsafe { slice::from_raw_parts(info, words as usize) };
        for (index, cpu) in values.chunks_exact(4).enumerate() {
            let [user, system, idle, nice] =
                [cpu[0], cpu[1], cpu[2], cpu[3]].map(|n| u64::from(n as u32));
            cores.insert(
                format!("cpu{index}"),
                [user, nice, system, idle, 0, 0, 0, 0],
            );
        }
    }
    // SAFETY: the buffer belongs to this task and was allocated by Mach.
    unsafe {
        libc::vm_deallocate(
            libc::mach_task_self(),
            info as libc::vm_address_t,
            words as libc::vm_size_t * std::mem::size_of::<libc::integer_t>() as libc::vm_size_t,
        );
    }
    if cores.is_empty() {
        Field::Unavailable
    } else {
        Field::Value(cores)
    }
}

pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub cpu: Field<f64>,
    pub rss: Field<u64>,
    pub io: Field<[f64; 2]>,
}

pub struct Details {
    pub cpu_busy: Field<f64>,
    pub cores: CounterRows<f64>,
    pub devices: CounterRows<[f64; 3]>,
    pub interfaces: CounterRows<[f64; 2]>,
    pub pressure: [Field<f64>; 3],
    pub processes: Field<Vec<ProcessRow>>,
    pub scan_limited: bool,
}

type Metrics = [Option<f64>; 7];
pub const WINDOW: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct History(VecDeque<(Duration, Metrics)>);

impl History {
    fn record(&mut self, now: Duration, values: Metrics) {
        while self.0.front().is_some_and(|(t, _)| now - *t > WINDOW) || self.0.len() >= 301 {
            self.0.pop_front();
        }
        self.0.push_back((now, values));
    }

    pub fn points(&self, now: Duration) -> impl Iterator<Item = (Duration, Metrics)> + '_ {
        self.0
            .iter()
            .copied()
            .filter(move |(t, _)| now.saturating_sub(*t) <= WINDOW)
    }
}

#[derive(Default)]
pub struct Diagnostic {
    last: Option<(Duration, Raw)>,
    pub details: Option<Details>,
    pub history: History,
}

impl Diagnostic {
    pub fn interrupt(&mut self, now: Duration) {
        if self.last.take().is_some() {
            self.details = None;
            self.history.record(now, [None; 7]);
        }
    }

    pub fn record(
        &mut self,
        raw: Option<Raw>,
        obs: &Observation,
        now: Duration,
        cadence: Duration,
        continuous: bool,
    ) {
        let Some(raw) = raw else {
            self.last = None;
            self.history.record(now, [None; 7]);
            return;
        };
        let previous = self.last.as_ref().filter(|(then, _)| {
            continuous && now > *then && now - *then <= cadence.saturating_mul(2)
        });
        if let Some((then, _)) = self.last.as_ref()
            && previous.is_none()
        {
            self.history
                .record(*then + now.saturating_sub(*then) / 2, [None; 7]);
        }
        let elapsed = previous.map_or(1., |(then, _)| (now - *then).as_secs_f64());
        let old = previous.map(|(_, old)| old);
        let mut cores = deltas(&raw.cores, old.map(|s| &s.cores), |ticks| {
            crate::sample::busy_ticks(ticks)
        });
        let mut devices = deltas(
            &raw.devices,
            old.map(|s| &s.devices),
            |[read, write, busy]| {
                // Linux diskstats counts 512-byte sectors, regardless of device block size.
                Some([
                    read as f64 * 512. / elapsed,
                    write as f64 * 512. / elapsed,
                    (busy as f64 / elapsed / 10.).min(100.),
                ])
            },
        );
        let interfaces = deltas(&raw.interfaces, old.map(|s| &s.interfaces), |bytes| {
            Some(bytes.map(|n| n as f64 / elapsed))
        });
        if let Field::Value(rows) = &mut cores {
            rows.sort_by(|a, b| {
                b.1.value()
                    .partial_cmp(&a.1.value())
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        if let Field::Value(rows) = &mut devices {
            let activity = |f: Field<[f64; 3]>| f.value().map(|[r, w, _]| r + w);
            rows.sort_by(|a, b| {
                activity(b.1)
                    .partial_cmp(&activity(a.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        let processes = match &raw.processes {
            Field::Value(rows) => Field::Value(
                rows.iter()
                    .map(|(&pid, p)| {
                        let old = old.and_then(|old| match &old.processes {
                            Field::Value(rows) => rows.get(&pid).filter(|old| old.start == p.start),
                            _ => None,
                        });
                        let cpu = old
                            .and_then(|old| p.ticks.checked_sub(old.ticks))
                            .map_or(Field::Baseline, |n| {
                                Field::Value(n as f64 * 100. / elapsed / raw.ticks_per_second)
                            });
                        let io = match p.io {
                            Field::Value(counters) => old
                                .and_then(|old| difference(old.io.value()?, counters))
                                .map_or(Field::Baseline, |d| {
                                    Field::Value(d.map(|n| n as f64 / elapsed))
                                }),
                            other => state(&other),
                        };
                        ProcessRow {
                            pid,
                            name: p.name.clone(),
                            cpu,
                            rss: p.rss,
                            io,
                        }
                    })
                    .collect(),
            ),
            other => state(other),
        };
        let percent = |metric| match obs.reading(metric) {
            Reading::Percent(n) => Some(n),
            Reading::Space(n) => Some(n.used as f64 * 100. / n.total as f64),
            _ => None,
        };
        let core_continues = match (&raw.cores, old.map(|s| &s.cores)) {
            (Field::Value(next), Some(Field::Value(old))) => next.keys().eq(old.keys()),
            (Field::Value(_), _) => false,
            _ => old.is_some(),
        };
        let cpu_busy = if core_continues {
            percent(Metric::Cpu).map_or(Field::Baseline, Field::Value)
        } else {
            Field::Baseline
        };
        self.history.record(
            now,
            [
                cpu_busy.value(),
                percent(Metric::Memory),
                peak_throughput(&devices),
                peak_throughput(&interfaces),
                raw.pressure[0].value(),
                raw.pressure[1].value(),
                raw.pressure[2].value(),
            ],
        );
        self.details = Some(Details {
            cpu_busy,
            cores,
            devices,
            interfaces,
            pressure: raw.pressure,
            processes,
            scan_limited: raw.scan_limited,
        });
        self.last = Some((now, raw));
    }
}

fn peak_throughput<const N: usize>(rows: &CounterRows<[f64; N]>) -> Option<f64> {
    let Field::Value(rows) = rows else {
        return None;
    };
    // A maximum avoids counting the same I/O across a disk, partition
    // and device mapper layer. A missing rate leaves a gap for the entire interval.
    (!rows.is_empty()).then_some(())?;
    rows.iter().try_fold(0.0_f64, |maximum, (_, row)| {
        let rates = row.value()?;
        Some(maximum.max(rates[0] + rates[1]))
    })
}

fn difference<const N: usize>(old: [u64; N], new: [u64; N]) -> Option<[u64; N]> {
    let mut out = [0; N];
    for (i, value) in out.iter_mut().enumerate() {
        *value = new[i].checked_sub(old[i])?;
    }
    Some(out)
}

fn deltas<const N: usize, T>(
    next: &Field<Counters<N>>,
    old: Option<&Field<Counters<N>>>,
    rate: impl Fn([u64; N]) -> Option<T>,
) -> CounterRows<T> {
    let Field::Value(next) = next else {
        return state(next);
    };
    let old = match old {
        Some(Field::Value(old)) if old.keys().eq(next.keys()) => Some(old),
        _ => None,
    };
    Field::Value(
        next.iter()
            .map(|(name, &current)| {
                let value = old
                    .and_then(|old| difference(old[name], current))
                    .and_then(&rate);
                (name.clone(), value.map_or(Field::Baseline, Field::Value))
            })
            .collect(),
    )
}

fn state<T, U>(field: &Field<T>) -> Field<U> {
    match field {
        Field::Restricted => Field::Restricted,
        Field::Unsupported => Field::Unsupported,
        Field::Baseline => Field::Baseline,
        _ => Field::Unavailable,
    }
}

#[cfg(target_os = "linux")]
fn read_error<T>(error: std::io::Error) -> Field<T> {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::PermissionDenied => Field::Restricted,
        ErrorKind::NotFound => Field::Unsupported,
        _ => Field::Unavailable,
    }
}

/// Bound local attribution independently of the fleet's aggregate wire format.
pub fn groups() -> serde_json::Value {
    let raw = read(&AtomicBool::new(false));
    let Field::Value(rows) = raw.processes else {
        return serde_json::Value::Null;
    };
    let mut groups = BTreeMap::new();
    for row in rows.into_values() {
        let Field::Value(rss) = row.rss else { continue };
        let entry = groups
            .entry(row.group)
            .or_insert((0u64, 0usize, 0u64, String::new()));
        entry.0 = entry.0.saturating_add(rss);
        entry.1 += 1;
        if rss > entry.2 {
            entry.2 = rss;
            entry.3 = row.name;
        }
    }
    let mut ranked: Vec<_> = groups.into_iter().collect();
    ranked.sort_by_key(|(_, v)| std::cmp::Reverse(v.0));
    let top:Vec<_>=ranked.into_iter().take(5).map(|(group,(rss,count,_,name))|serde_json::json!({"pgid":group,"processes":count,"rss_sum_bytes":rss,"largest_process":name})).collect();
    serde_json::json!({"scan_limited":raw.scan_limited,"groups":top})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(counter: u64, start: u64, network: &str) -> Raw {
        Raw {
            cores: Field::Value(BTreeMap::from([(
                "cpu0".into(),
                [counter, 0, 0, 0, 0, 0, 0, 0],
            )])),
            devices: Field::Value(BTreeMap::from([(
                "sda".into(),
                [counter, counter * 2, counter],
            )])),
            interfaces: Field::Value(BTreeMap::from([(
                network.into(),
                [counter * 1024, counter * 2048],
            )])),
            pressure: [Field::Value(0.5); 3],
            processes: Field::Value(BTreeMap::from([(
                27,
                Process {
                    name: "workload".into(),
                    group: 27,
                    start,
                    ticks: counter,
                    rss: Field::Value(4096),
                    io: Field::Restricted,
                },
            )])),
            scan_limited: false,
            ticks_per_second: 100.,
        }
    }

    #[test]
    fn known_rates_membership_reset_and_reused_pid() {
        let mut d = Diagnostic::default();
        let obs = Observation::default();
        let seconds = Duration::from_secs;
        let rate = seconds(2);
        d.record(Some(fixture(10, 1, "eth0")), &obs, seconds(0), rate, false);
        let first = d.details.as_ref().unwrap();
        assert_eq!(first.cpu_busy, Field::Baseline);
        assert!(matches!(&first.devices, Field::Value(rows) if rows[0].1 == Field::Baseline));
        d.record(Some(fixture(110, 1, "eth0")), &obs, seconds(2), rate, true);
        let delta = d.details.as_ref().unwrap();
        assert!(matches!(&delta.cores, Field::Value(rows) if rows[0].1 == Field::Value(100.)));
        assert!(
            matches!(&delta.devices, Field::Value(rows) if rows[0].1 == Field::Value([25600., 51200., 5.]))
        );
        assert!(
            matches!(&delta.interfaces, Field::Value(rows) if rows[0].1 == Field::Value([51200., 102400.]))
        );
        assert!(
            matches!(&delta.processes, Field::Value(rows) if rows[0].pid == 27 && rows[0].cpu == Field::Value(50.) && rows[0].io == Field::Restricted)
        );
        d.record(Some(fixture(2, 2, "eth1")), &obs, seconds(4), rate, true);
        let reset = d.details.as_ref().unwrap();
        assert!(matches!(&reset.devices, Field::Value(rows) if rows[0].1 == Field::Baseline));
        assert!(matches!(&reset.interfaces, Field::Value(rows) if rows[0].1 == Field::Baseline));
        assert!(matches!(&reset.processes, Field::Value(rows) if rows[0].cpu == Field::Baseline));
        d.record(Some(fixture(2, 2, "eth1")), &obs, seconds(6), rate, true);
        assert!(
            matches!(&d.details.as_ref().unwrap().devices, Field::Value(rows) if rows[0].1 == Field::Value([0.; 3]))
        );
    }

    #[test]
    fn history_keeps_gaps_and_expires_after_five_minutes() {
        let mut history = History::default();
        let sec = Duration::from_secs;
        history.record(sec(0), [Some(10.); 7]);
        history.record(sec(5), [None; 7]);
        history.record(sec(10), [Some(0.); 7]);
        assert_eq!(history.points(sec(300)).count(), 3);
        assert_eq!(
            history
                .points(sec(301))
                .map(|(_, p)| p[0])
                .collect::<Vec<_>>(),
            [None, Some(0.)]
        );
        history.record(sec(311), [Some(25.); 7]);
        assert_eq!(history.0.len(), 1);
    }
}
