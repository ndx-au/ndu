//! Linux measurements. Local and SSH sources feed the same counter parser.
use crate::profile::{Host, Metric};
use std::{
    collections::BTreeMap, ffi::CString, io, os::unix::process::CommandExt, process::Command,
    sync::atomic::AtomicBool, time::Duration,
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
}

impl Usage {
    fn from_free(total: u64, free: u64, unit: u64) -> Option<Self> {
        Some(Self {
            used: total.checked_sub(free)?.checked_mul(unit)?,
            total: total.checked_mul(unit)?,
        })
    }
}

#[cfg(not(target_os = "macos"))]
pub fn disk(path: &str) -> Option<Usage> {
    // statvfs alone would silently report the parent volume for an ordinary directory.
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    if !mounts
        .lines()
        .any(|line| line.split_ascii_whitespace().nth(4) == Some(path))
    {
        return None;
    }
    let name = CString::new(path).ok()?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: name is NUL-terminated and statvfs initializes the output on success.
    let stat = unsafe {
        if libc::statvfs(name.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    Usage::from_free(stat.f_blocks, stat.f_bfree, stat.f_frsize).filter(|u| u.total > 0)
}

pub const DISK_PROBE: &str = "ops-mon:statvfs";

// Network mounts can block inside statvfs. Only the short-lived probe touches
// the mount. A timeout leaves disk unavailable, while procfs remains usable.
fn probe(path: &str, timeout: Duration, stop: &AtomicBool) -> Option<Usage> {
    let output = crate::collector::run(
        Command::new(std::env::current_exe().ok()?)
            .arg0(DISK_PROBE)
            .arg(path),
        timeout,
        stop,
    )
    .ok()?;
    let (used, total) = std::str::from_utf8(&output).ok()?.trim().split_once(' ')?;
    Some(Usage {
        used: used.parse().ok()?,
        total: total.parse().ok()?,
    })
}

#[cfg(target_os = "macos")]
mod darwin;
#[cfg(target_os = "macos")]
pub use darwin::{disk, local};

/// Build a [`Sample`] from native Darwin Mach/sysctl counters.
///
/// Linux-only fields (`io_pressure`, `memory_pressure`) and absent network
/// interface counters remain `None` so downstream `Observation` / `MachineSample`
/// report them as unavailable without fabricating zeros.
#[allow(clippy::too_many_arguments)]
pub fn from_darwin_counters(
    boot_sec: i64,
    uptime: f64,
    cpu_load: [u64; 4],
    memory: Option<Usage>,
    swap: Option<Usage>,
    disk: Option<Usage>,
    load: Option<f64>,
) -> Sample {
    // HOST_CPU_LOAD_INFO returns [user, system, idle, nice]; normalize to Linux order.
    let [user, system, idle, nice] = cpu_load;
    Sample {
        boot_id: boot_sec.to_string(),
        uptime,
        cpu: [user, nice, system, idle, 0, 0, 0, 0],
        net: None,
        memory,
        swap,
        disk: disk.filter(|u| u.total > 0 && u.used <= u.total),
        io_pressure: None,
        memory_pressure: None,
        load,
    }
}

mod machine;
pub use machine::{MachineSample, SCHEMA_VERSION};

#[cfg(not(target_os = "macos"))]
pub fn local(host: &Host, timeout: Duration, stop: &AtomicBool) -> io::Result<Sample> {
    let disk = if host.metrics.contains(&Metric::Disk) {
        probe(&host.mount, timeout, stop)
    } else {
        None
    };
    let optional = |name| std::fs::read_to_string(name).unwrap_or_default();
    Raw {
        stat: &std::fs::read_to_string("/proc/stat")?,
        meminfo: &optional("/proc/meminfo"),
        io_pressure: &optional("/proc/pressure/io"),
        memory_pressure: &optional("/proc/pressure/memory"),
        loadavg: &optional("/proc/loadavg"),
        uptime: &std::fs::read_to_string("/proc/uptime")?,
        net_dev: &optional("/proc/net/dev"),
        boot_id: &optional("/proc/sys/kernel/random/boot_id"),
        disk,
    }
    .parse(host)
}

pub struct Raw<'a> {
    pub stat: &'a str,
    pub meminfo: &'a str,
    pub io_pressure: &'a str,
    pub memory_pressure: &'a str,
    pub loadavg: &'a str,
    pub uptime: &'a str,
    pub net_dev: &'a str,
    pub boot_id: &'a str,
    pub disk: Option<Usage>,
}

type Interfaces = BTreeMap<String, [u64; 2]>;

#[derive(Clone)]
pub struct Sample {
    boot_id: String,
    uptime: f64,
    cpu: [u64; 8],
    net: Option<Interfaces>,
    memory: Option<Usage>,
    swap: Option<Usage>,
    disk: Option<Usage>,
    io_pressure: Option<f64>,
    memory_pressure: Option<f64>,
    load: Option<f64>,
}

fn number(s: &str) -> Option<f64> {
    s.split_ascii_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.)
}

pub(crate) fn pressure(text: &str) -> Option<f64> {
    let some = text.lines().find_map(|line| line.strip_prefix("some "))?;
    let avg = some
        .split_ascii_whitespace()
        .find_map(|field| field.strip_prefix("avg10="))?;
    number(avg).filter(|v| *v <= 100.)
}

fn interfaces(text: &str, selected: Option<&str>) -> Option<Interfaces> {
    let mut net = Interfaces::new();
    for line in text.lines().filter(|line| line.contains(':')) {
        let (name, values) = line.rsplit_once(':')?;
        let name = name.trim();
        if selected.map_or(name == "lo", |id| name != id) {
            continue;
        }
        let mut values = values.split_ascii_whitespace();
        let bytes = [values.next()?.parse().ok()?, values.nth(7)?.parse().ok()?];
        if net.insert(name.to_owned(), bytes).is_some() {
            return None;
        }
    }
    (!net.is_empty()).then_some(net)
}

impl Raw<'_> {
    pub fn parse(&self, host: &Host) -> io::Result<Sample> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid Linux counters");
        let mut stat = self
            .stat
            .lines()
            .next()
            .unwrap_or_default()
            .split_ascii_whitespace();
        if stat.next() != Some("cpu") {
            return Err(invalid());
        }
        // guest and guest_nice are already included in user and nice.
        let mut cpu = [0; 8];
        for tick in &mut cpu {
            *tick = stat
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or_else(invalid)?;
        }
        let kib = |key: &str| {
            self.meminfo
                .lines()
                .find_map(|line| line.strip_prefix(key))?
                .trim()
                .strip_suffix("kB")?
                .trim()
                .parse()
                .ok()
        };
        let usage = |total, free| Usage::from_free(kib(total)?, kib(free)?, 1024);
        Ok(Sample {
            boot_id: self.boot_id.trim().to_owned(),
            uptime: number(self.uptime).ok_or_else(invalid)?,
            cpu,
            net: interfaces(self.net_dev, host.interface.as_deref()),
            memory: usage("MemTotal:", "MemAvailable:").filter(|u| u.total > 0),
            swap: usage("SwapTotal:", "SwapFree:"),
            disk: self.disk.filter(|u| u.total > 0 && u.used <= u.total),
            io_pressure: pressure(self.io_pressure),
            memory_pressure: pressure(self.memory_pressure),
            load: number(self.loadavg),
        })
    }
}

fn busy(old: &Sample, new: &Sample) -> Option<f64> {
    let mut delta = [0; 8];
    for (index, tick) in delta.iter_mut().enumerate() {
        *tick = new.cpu[index].checked_sub(old.cpu[index])?;
    }
    busy_ticks(delta)
}

pub(crate) fn busy_ticks(ticks: [u64; 8]) -> Option<f64> {
    let total: u128 = ticks.iter().map(|&tick| u128::from(tick)).sum();
    let working = total - u128::from(ticks[3]) - u128::from(ticks[4]);
    (total > 0).then(|| 100. * working as f64 / total as f64)
}

impl Sample {
    pub(crate) fn same_boot(&self, next: &Self) -> bool {
        next.boot_id == self.boot_id && next.uptime >= self.uptime
    }
}

fn rates(old: &Sample, new: &Sample, elapsed: Duration) -> Option<[f64; 2]> {
    let (before, after) = (old.net.as_ref()?, new.net.as_ref()?);
    if before.len() != after.len() || elapsed.is_zero() {
        return None;
    }
    let mut delta = [0u128; 2];
    for (name, bytes) in after {
        let last = before.get(name)?;
        for i in 0..2 {
            delta[i] += bytes[i].checked_sub(last[i])? as u128;
        }
    }
    Some(delta.map(|v| v as f64 / elapsed.as_secs_f64()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    Unavailable,
    Unknown,
    Disabled,
    Percent(f64),
    Space(Usage),
    AvailableBytes(u64),
    Load(f64),
    Uptime(u64),
    Rate(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Offline,
    Fresh,
    Failed,
    Stale,
    Recovered,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HostTelemetry {
    pub bytes_delivered: u64,
    pub bytes_attempted: u64,
    pub last_sample_bytes: Option<u64>,
    pub retry_count: u64,
    pub consecutive_failures: u32,
    pub poll_count: u64,
    pub success_count: u64,
}

#[derive(Default, Clone)]
pub struct Observation {
    last: Option<(Sample, Duration)>,
    cpu: Option<f64>,
    rates: Option<[f64; 2]>,
    failed: bool,
    recovered: bool,
    telemetry: HostTelemetry,
    mesh_age: Duration,
    mesh_memory_available: Option<u64>,
}

impl Observation {
    pub fn record(&mut self, result: io::Result<Sample>, now: Duration) {
        self.record_with_bytes(result.map(|s| (s, 0)), 0, now);
    }

    pub fn record_with_bytes(
        &mut self,
        result: io::Result<(Sample, usize)>,
        attempted_bytes: usize,
        now: Duration,
    ) {
        self.telemetry.poll_count = self.telemetry.poll_count.saturating_add(1);
        self.telemetry.bytes_attempted = self
            .telemetry
            .bytes_attempted
            .saturating_add(attempted_bytes as u64);
        let Ok((next, bytes)) = result else {
            self.failed = true;
            self.telemetry.retry_count = self.telemetry.retry_count.saturating_add(1);
            self.telemetry.consecutive_failures =
                self.telemetry.consecutive_failures.saturating_add(1);
            return;
        };
        let bytes = bytes as u64;
        self.telemetry.bytes_delivered = self.telemetry.bytes_delivered.saturating_add(bytes);
        self.telemetry.last_sample_bytes = Some(bytes);
        self.telemetry.consecutive_failures = 0;
        self.telemetry.success_count = self.telemetry.success_count.saturating_add(1);
        self.cpu = None;
        self.rates = None;
        if let Some((old, then)) = &self.last
            && old.same_boot(&next)
        {
            self.cpu = busy(old, &next);
            self.rates = rates(old, &next, now.saturating_sub(*then));
        }
        self.last = Some((next, now));
        self.recovered = self.failed;
        self.failed = false;
    }

    pub(crate) fn continues(&self, next: &Sample) -> bool {
        !self.failed
            && self
                .last
                .as_ref()
                .is_some_and(|(old, _)| old.same_boot(next))
    }

    pub fn telemetry(&self) -> HostTelemetry {
        self.telemetry
    }

    pub fn age_ms(&self, now: Duration) -> Option<u64> {
        self.last.as_ref().map(|(_, then)| {
            now.saturating_sub(*then)
                .saturating_add(self.mesh_age)
                .as_millis() as u64
        })
    }

    /// Apply an untrusted mesh provider frame. Missing fields stay unavailable.
    pub fn record_mesh(
        &mut self,
        session: String,
        seq: u64,
        provider: crate::mesh::OpsMonProvider,
        now: Duration,
        frame_age: Duration,
    ) {
        if !provider.present {
            self.failed = true;
            return;
        }
        self.mesh_age =
            frame_age.saturating_add(Duration::from_millis(provider.age_ms.unwrap_or(0)));
        self.mesh_memory_available = provider.memory_available_bytes;
        self.cpu = provider.cpu_percent;
        self.rates = None;
        self.last = Some((
            Sample {
                boot_id: session,
                uptime: seq as f64,
                cpu: [0; 8],
                net: None,
                memory: None,
                swap: None,
                disk: None,
                io_pressure: None,
                memory_pressure: None,
                load: None,
            },
            now,
        ));
        self.recovered = self.failed;
        self.failed = false;
    }

    pub fn mesh_connection(&mut self, connected: bool, recovered: bool) {
        self.failed |= !connected;
        self.recovered |= recovered;
    }

    pub fn status(&self, now: Duration, stale_seconds: u64) -> (Status, Option<u64>) {
        use Status::*;
        let Some(_) = &self.last else {
            return (if self.failed { Offline } else { Waiting }, None);
        };
        let age = self.age_ms(now).unwrap_or_default() / 1000;
        let status = if age >= stale_seconds {
            Stale
        } else if self.failed {
            Failed
        } else if self.recovered {
            Recovered
        } else {
            Fresh
        };
        (status, Some(age))
    }

    pub fn reading(&self, metric: Metric) -> Reading {
        use Reading::*;
        let Some((last, _)) = &self.last else {
            return Unavailable;
        };
        match metric {
            Metric::Cpu => self.cpu.map_or(Unknown, Percent),
            Metric::Memory => self
                .mesh_memory_available
                .map(AvailableBytes)
                .unwrap_or_else(|| last.memory.map_or(Unavailable, Space)),
            Metric::Swap => match last.swap {
                Some(Usage { total: 0, .. }) => Disabled,
                Some(u) => Space(u),
                None => Unavailable,
            },
            Metric::Disk => last.disk.map_or(Unavailable, Space),
            Metric::IoPressure => last.io_pressure.map_or(Unavailable, Percent),
            Metric::MemoryPressure => last.memory_pressure.map_or(Unavailable, Percent),
            Metric::Load => last.load.map_or(Unavailable, Load),
            Metric::Uptime => Uptime(last.uptime as u64),
            Metric::NetworkRx | Metric::NetworkTx if last.net.is_none() => Unavailable,
            Metric::NetworkRx => self.rates.map_or(Unknown, |r| Rate(r[0])),
            Metric::NetworkTx => self.rates.map_or(Unknown, |r| Rate(r[1])),
        }
    }
}

#[cfg(test)]
mod tests;
