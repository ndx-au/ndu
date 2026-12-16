//! A single bounded pass over configured local and SSH sources.
use crate::{
    LOCAL,
    profile::{Host, Profile},
    sample::{self, MachineSample, Observation, Sample},
    ssh,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    env, fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_WORKERS: usize = 4;
const DELTA_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Ok,
    Timeout,
    Error,
}

impl From<&io::Error> for Outcome {
    fn from(error: &io::Error) -> Self {
        if error.kind() == io::ErrorKind::TimedOut {
            Self::Timeout
        } else {
            Self::Error
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Freshness {
    Fresh,
    Stale,
    Unavailable,
}

#[derive(Serialize)]
struct HostResult<'a> {
    id: &'a str,
    label: &'a str,
    source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssh_alias: Option<&'a str>,
    outcome: Outcome,
    freshness: Freshness,
    sampled_at_unix_ms: Option<u64>,
    sample: Option<MachineSample>,
}

#[derive(Serialize)]
struct Snapshot<'a> {
    version: u32,
    collected_at_unix_ms: u64,
    hosts: Vec<HostResult<'a>>,
}

struct Measurement {
    outcome: Outcome,
    sampled_at_unix_ms: Option<u64>,
    observation: Observation,
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn default_config() -> Option<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|path| !path.is_empty())
                .map(|path| PathBuf::from(path).join(".config"))
        });
    base.map(|base| base.join("ndu/hosts.json"))
}

pub fn profile(config: Option<&Path>) -> Result<Profile, String> {
    let default = default_config();
    let Some(path) = config.or(default.as_deref()) else {
        return Profile::parse(LOCAL);
    };
    match fs::read_to_string(path) {
        Ok(json) => Profile::parse(&json).map_err(|e| format!("{path:?}: {e}")),
        Err(e) if config.is_none() && e.kind() == io::ErrorKind::NotFound => Profile::parse(LOCAL),
        Err(e) => Err(format!("{path:?}: {e}")),
    }
}

fn targets(profile: &Profile) -> Vec<Host> {
    let mut aliases = HashSet::new();
    let mut has_local = false;
    let mut hosts: Vec<_> = profile
        .hosts
        .iter()
        .filter(|host| {
            !host.mesh
                && match &host.ssh {
                    Some(alias) => aliases.insert(alias),
                    None => !std::mem::replace(&mut has_local, true),
                }
        })
        .cloned()
        .collect();
    if !has_local {
        let mut local = Profile::parse(LOCAL)
            .expect("valid built-in profile")
            .hosts
            .remove(0);
        // Avoid a duplicate ID when the profile names a remote host "local".
        if hosts.iter().any(|host| host.id == local.id) {
            local.id = (1..)
                .map(|n| format!("local-{n}"))
                .find(|id| hosts.iter().all(|host| host.id != *id))
                .expect("finite profile");
        }
        hosts.insert(0, local);
    }
    hosts
}

fn agent_deadline() -> Option<Duration> {
    env::var("NDU_INTERNAL_FLEET_MS")
        .ok()?
        .parse::<u64>()
        .ok()
        .filter(|ms| *ms <= 30000)
        .map(Duration::from_millis)
}

fn measure(profile: &Profile, host: &Host, start: Instant, stop: &AtomicBool) -> Measurement {
    let mut deadline = Instant::now() + Duration::from_secs(profile.timeout_seconds);
    // Leave time for the parent to receive the partial report, even with queued SSH hosts.
    if let Some(limit) = agent_deadline() {
        deadline = deadline.min(start + limit);
    }
    let poll = || -> io::Result<Sample> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if stop.load(Ordering::Relaxed) || remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match &host.ssh {
            // A one-shot invocation does not leave a persistent SSH master.
            Some(alias) => {
                ssh::collect_with_options(host, alias, remaining, stop, &profile.collection, None)
                    .map(|(sample, _)| sample)
            }
            None => sample::local(host, remaining, stop),
        }
    };

    let mut observation = Observation::default();
    let mut sampled_at_unix_ms = None;
    let outcome = match poll() {
        Ok(sample) => {
            observation.record(Ok(sample), start.elapsed());
            sampled_at_unix_ms = Some(unix_ms());
            // Allow counters to advance without imposing the TUI refresh period.
            let remaining = deadline.saturating_duration_since(Instant::now());
            thread::sleep(DELTA_INTERVAL.min(remaining));
            match poll() {
                Ok(sample) => {
                    observation.record(Ok(sample), start.elapsed());
                    sampled_at_unix_ms = Some(unix_ms());
                    Outcome::Ok
                }
                Err(error) => Outcome::from(&error),
            }
        }
        Err(error) => Outcome::from(&error),
    };
    Measurement {
        outcome,
        sampled_at_unix_ms,
        observation,
    }
}

fn report(profile: &Profile, mut output: impl io::Write) -> Result<u8, String> {
    let mut hosts = targets(profile);
    if agent_deadline().is_some() {
        hosts.sort_by_key(|host| host.ssh.is_some());
    }
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        signal_hook::flag::register(signal, stop.clone()).map_err(|e| e.to_string())?;
    }
    let measurements = thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..hosts.len().min(profile.parallelism).min(MAX_WORKERS) {
            workers.push(
                thread::Builder::new()
                    .spawn_scoped(scope, || {
                        let mut finished = Vec::new();
                        while let Some(host) = hosts.get(next.fetch_add(1, Ordering::Relaxed)) {
                            finished.push((host, measure(profile, host, start, &stop)));
                        }
                        finished
                    })
                    .map_err(|e| e.to_string())?,
            );
        }
        let mut results = Vec::new();
        for worker in workers {
            results.extend(worker.join().map_err(|_| "sample worker panicked")?);
        }
        Ok::<_, String>(results)
    })?;

    let now = start.elapsed();
    let collected_at_unix_ms = unix_ms();
    let mut collected: std::collections::HashMap<_, _> = measurements
        .into_iter()
        .map(|(host, measured)| (host.id.as_str(), measured))
        .collect();
    let mut entries = Vec::with_capacity(hosts.len());
    for host in &hosts {
        let measured = collected
            .remove(host.id.as_str())
            .ok_or("missing host outcome")?;
        let sample = measured
            .sampled_at_unix_ms
            .map(|_| measured.observation.machine(now));
        if let Some(sample) = &sample {
            sample.validate()?;
        }
        let freshness = match &sample {
            Some(sample) if sample.age_ms >= profile.stale_seconds * 1000 => Freshness::Stale,
            Some(_) => Freshness::Fresh,
            None => Freshness::Unavailable,
        };
        entries.push(HostResult {
            id: &host.id,
            label: &host.label,
            source: if host.ssh.is_some() { "ssh" } else { "local" },
            ssh_alias: host.ssh.as_deref(),
            outcome: measured.outcome,
            freshness,
            sampled_at_unix_ms: measured.sampled_at_unix_ms,
            sample,
        });
    }

    let status = fleet_status(entries.iter().map(|row| (row.outcome, &row.freshness)));
    let snapshot = Snapshot {
        version: sample::SCHEMA_VERSION,
        collected_at_unix_ms,
        hosts: entries,
    };
    serde_json::to_writer(&mut output, &snapshot).map_err(|e| e.to_string())?;
    output.write_all(b"\n").map_err(|e| e.to_string())?;
    Ok(status)
}

pub fn emit(profile: &Profile) -> Result<u8, String> {
    report(profile, io::stdout().lock())
}

fn fleet_status<'a>(rows: impl Iterator<Item = (Outcome, &'a Freshness)>) -> u8 {
    let mut fresh = false;
    let mut complete = true;
    for (outcome, freshness) in rows {
        let usable = matches!(freshness, Freshness::Fresh);
        fresh |= usable;
        complete &= usable && outcome == Outcome::Ok;
    }
    if !fresh {
        4
    } else if complete {
        0
    } else {
        3
    }
}

#[test]
fn stale_samples_do_not_count_as_live_coverage() {
    let old = (Outcome::Ok, &Freshness::Stale);
    let live = (Outcome::Ok, &Freshness::Fresh);
    let down = (Outcome::Timeout, &Freshness::Unavailable);
    assert_eq!(fleet_status([old, down].into_iter()), 4);
    assert_eq!(fleet_status([live, old].into_iter()), 3);
    assert_eq!(fleet_status([live].into_iter()), 0);
}
