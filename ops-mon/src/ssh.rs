//! One bounded, noninteractive OpenSSH process per remote poll.
use crate::{
    profile::{CollectionConfig, Host},
    sample::{Raw, Sample, Usage},
};
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

// No profile data enters this script. NUL separates proc files, including missing
// optional fields. The final separator distinguishes a complete reply from EOF.
pub const QUERY: &str = r#"export LC_ALL=C
head -n 1 /proc/stat || exit 1
for file in meminfo pressure/io pressure/memory loadavg uptime net/dev sys/kernel/random/boot_id; do
    printf '\000'
    cat "/proc/$file" 2>/dev/null
done
printf '\000'
df -aPk 2>/dev/null
printf '\000'"#;

pub const COMPACT_QUERY: &str = r#"export LC_ALL=C
head -n 1 /proc/stat || exit 1
printf '\000'
grep -E '^(MemTotal|MemAvailable|SwapTotal|SwapFree):' /proc/meminfo 2>/dev/null
printf '\000'
grep '^some ' /proc/pressure/io 2>/dev/null
printf '\000'
grep '^some ' /proc/pressure/memory 2>/dev/null
printf '\000'
awk '{print $1}' /proc/loadavg 2>/dev/null
printf '\000'
awk '{print $1}' /proc/uptime 2>/dev/null
printf '\000'
awk '/:/{print}' /proc/net/dev 2>/dev/null
printf '\000'
cat /proc/sys/kernel/random/boot_id 2>/dev/null
printf '\000'
df -Pk 2>/dev/null
printf '\000'"#;

static CONTROL_SEQ: AtomicU64 = AtomicU64::new(1);

/// Scoped per-process SSH ControlMaster directory cleaned up on drop.
pub struct SshControl {
    dir: PathBuf,
    aliases: Mutex<BTreeSet<String>>,
}

impl SshControl {
    pub fn new() -> io::Result<Self> {
        let base = std::env::temp_dir();
        let seq = CONTROL_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("om-ssh-{}-{seq}", std::process::id()));
        // Unix domain socket paths are bounded (~104-108 bytes); %C expands to 40 chars.
        if dir.join("%C").as_os_str().len() >= 100 {
            return Err(io::Error::other("SSH ControlPath exceeds socket limit"));
        }
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        Ok(Self {
            dir,
            aliases: Mutex::new(BTreeSet::new()),
        })
    }

    #[cfg(test)]
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn control_path(&self) -> String {
        self.dir.join("%C").to_string_lossy().into_owned()
    }

    fn record_alias(&self, alias: &str) {
        if let Ok(mut set) = self.aliases.lock() {
            set.insert(alias.to_owned());
        }
    }

    pub fn cleanup(&self) {
        let aliases: Vec<String> = self
            .aliases
            .lock()
            .map(|mut set| std::mem::take(&mut *set).into_iter().collect())
            .unwrap_or_default();
        let has_sockets = fs::read_dir(&self.dir)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
        if has_sockets && !aliases.is_empty() {
            let control_path = self.control_path();
            let mut children = Vec::with_capacity(aliases.len());
            for alias in aliases {
                if let Ok(child) = Command::new("ssh")
                    .args([
                        "-T",
                        "-n",
                        "-a",
                        "-x",
                        "-oBatchMode=yes",
                        "-oStrictHostKeyChecking=yes",
                        "-oUpdateHostKeys=no",
                        "-oClearAllForwardings=yes",
                        "-oPermitLocalCommand=no",
                        &format!("-oControlPath={control_path}"),
                        "-O",
                        "exit",
                        "--",
                        &alias,
                    ])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    children.push(child);
                }
            }
            let deadline = std::time::Instant::now() + Duration::from_millis(300);
            for mut child in children {
                loop {
                    if let Ok(Some(_)) = child.try_wait() {
                        break;
                    }
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Drop for SshControl {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn disk(line: &str, mount: &str) -> Option<Usage> {
    let mut fields = line.split_ascii_whitespace();
    fields.next()?;
    let mut bytes = || fields.next()?.parse::<u64>().ok()?.checked_mul(1024);
    let total = bytes()?;
    let used = bytes()?;
    fields
        .nth(2)
        .filter(|p| *p == mount && fields.next().is_none())?;
    Some(Usage { total, used })
}

fn parse(host: &Host, reply: &[u8]) -> io::Result<Sample> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid SSH reply");
    let mut fields = std::str::from_utf8(reply)
        .map_err(|_| invalid())?
        .split('\0');
    let mut next = || fields.next().ok_or_else(invalid);
    let counters = Raw {
        stat: next()?,
        meminfo: next()?,
        io_pressure: next()?,
        memory_pressure: next()?,
        loadavg: next()?,
        uptime: next()?,
        net_dev: next()?,
        boot_id: next()?,
        disk: next()?.lines().find_map(|line| disk(line, &host.mount)),
    };
    if !next()?.is_empty() || fields.next().is_some() {
        return Err(invalid());
    }
    counters.parse(host)
}

pub fn build_command(
    alias: &str,
    collection: &CollectionConfig,
    control: Option<&SshControl>,
) -> Command {
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-T",
        "-n",
        "-a",
        "-x",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oClearAllForwardings=yes",
        "-oPermitLocalCommand=no",
        "-oForkAfterAuthentication=no",
    ]);
    cmd.arg(if collection.compression {
        "-oCompression=yes"
    } else {
        "-oCompression=no"
    });
    if collection.ssh_reuse
        && let Some(ctrl) = control
    {
        ctrl.record_alias(alias);
        cmd.arg("-oControlMaster=auto");
        cmd.arg(format!("-oControlPath={}", ctrl.control_path()));
        cmd.arg(format!(
            "-oControlPersist={}",
            collection.control_persist_seconds
        ));
    } else {
        cmd.arg("-oControlPath=none");
    }
    let query = if collection.compact {
        COMPACT_QUERY
    } else {
        QUERY
    };
    cmd.args(["--", alias, query]);
    cmd
}

pub fn collect_with_options(
    host: &Host,
    alias: &str,
    timeout: Duration,
    stop: &AtomicBool,
    collection: &CollectionConfig,
    control: Option<&SshControl>,
) -> io::Result<(Sample, usize)> {
    let mut cmd = build_command(alias, collection, control);
    let reply = crate::collector::run(&mut cmd, timeout, stop)?;
    let bytes = reply.len();
    let sample = parse(host, &reply)?;
    Ok((sample, bytes))
}

#[cfg(test)]
#[allow(dead_code)]
pub fn collect(
    host: &Host,
    alias: &str,
    timeout: Duration,
    stop: &AtomicBool,
) -> io::Result<Sample> {
    collect_with_options(
        host,
        alias,
        timeout,
        stop,
        &CollectionConfig::default(),
        None,
    )
    .map(|(sample, _)| sample)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        profile::{Metric::*, Profile},
        sample::{Observation, Reading::*},
    };

    #[test]
    fn complete_reply_selects_exact_sources() {
        let mut host = Profile::parse(crate::LOCAL).unwrap().hosts.remove(0);
        host.interface = Some("eth0".into());
        let reply = |n| {
            format!(
                "cpu {n} 0 0 {n} 0 0 0 0\0SwapTotal: 0 kB\nSwapFree: 0 kB\0\0\0\x30\0{n}\0eth0: {n} 0 0 0 0 0 0 0 0\neth1: {n} 0 0 0 0 0 0 0 0\0boot\0dev 10 4 6 40% /\ndev 20 5 15 25% /work\0"
            )
        };
        let first = reply(1);
        assert!(parse(&host, &first.as_bytes()[..first.len() - 1]).is_err());
        assert!(parse(&host, first.replace("cpu", "bad").as_bytes()).is_err());
        let mut obs = Observation::default();
        host.mount = "/missing".into();
        obs.record(parse(&host, first.as_bytes()), Duration::ZERO);
        assert_eq!(obs.reading(Disk), Unavailable);
        assert_eq!(obs.reading(Swap), Disabled);
        assert_eq!(obs.reading(Cpu), Unknown);
        assert_eq!(
            obs.reading(crate::profile::Metric::Load),
            crate::sample::Reading::Load(0.)
        );
        assert_eq!(obs.reading(IoPressure), Unavailable);
        host.mount = "/work".into();
        obs.record(parse(&host, reply(3).as_bytes()), Duration::from_secs(1));
        assert_eq!(
            obs.reading(Disk),
            Space(Usage {
                total: 20480,
                used: 5120
            })
        );
        for malformed in ["0 0", "20 21", "20 nan", "18446744073709551615 5"] {
            let input = reply(3).replace("20 5", malformed);
            let mut invalid = Observation::default();
            invalid.record(parse(&host, input.as_bytes()), Duration::ZERO);
            assert_eq!(invalid.reading(Disk), Unavailable);
        }
        assert_eq!(obs.reading(NetworkRx), Rate(2.));
        assert_eq!(obs.reading(Cpu), Percent(50.));
    }

    #[test]
    fn ssh_command_preserves_trust_and_scoping() {
        let default_cfg = CollectionConfig::default();
        let default_cmd = build_command("edge-a", &default_cfg, None);
        let default_args: Vec<_> = default_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for required in [
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oUpdateHostKeys=no",
            "-oClearAllForwardings=yes",
            "-oPermitLocalCommand=no",
            "-oControlPath=none",
            "-oCompression=no",
        ] {
            assert!(
                default_args.iter().any(|a| a == required),
                "missing {required} in {default_args:?}"
            );
        }
        assert_eq!(default_args.last().map(String::as_str), Some(QUERY));

        let ctrl = SshControl::new().unwrap();
        let ctrl_dir = ctrl.dir().to_path_buf();
        assert!(ctrl_dir.exists());
        let constrained_cfg = CollectionConfig {
            profile: crate::profile::CollectionProfileKind::Constrained,
            retry_base_seconds: 15,
            retry_max_seconds: 120,
            retry_max_attempts: 5,
            ssh_reuse: true,
            control_persist_seconds: 60,
            compact: true,
            compression: true,
        };
        let reuse_cmd = build_command("edge-a", &constrained_cfg, Some(&ctrl));
        let reuse_args: Vec<_> = reuse_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for required in [
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oUpdateHostKeys=no",
            "-oClearAllForwardings=yes",
            "-oPermitLocalCommand=no",
            "-oControlMaster=auto",
            "-oControlPersist=60",
            "-oCompression=yes",
        ] {
            assert!(
                reuse_args.iter().any(|a| a == required),
                "missing {required} in {reuse_args:?}"
            );
        }
        assert!(
            reuse_args
                .iter()
                .any(|a| a == &format!("-oControlPath={}", ctrl.control_path()))
        );
        assert_eq!(reuse_args.last().map(String::as_str), Some(COMPACT_QUERY));
        drop(ctrl);
        assert!(!ctrl_dir.exists());
    }
}
