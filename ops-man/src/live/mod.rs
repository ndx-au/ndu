//! Read-only local provider adapters. The replay path never enters this module.
mod rcop;
mod sleepi;
mod snapshot;

use crate::{Reading, Source, State, now_ms};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid},
};
use std::{
    cell::RefCell,
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const DEADLINE: Duration = Duration::from_secs(2);
const MAX_BYTES: usize = 1 << 20;

thread_local! {
    static SHUTDOWN: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

// A terminal worker owns all its provider calls, including the two parallel
// local readers. Standalone CLI calls have no session shutdown flag.
pub(super) fn with_shutdown<T>(stop: Option<Arc<AtomicBool>>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SHUTDOWN.replace(self.0.take());
        }
    }
    let _restore = Restore(SHUTDOWN.replace(stop));
    work()
}

fn cancelled() -> bool {
    SHUTDOWN.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|stop| stop.load(Ordering::Relaxed))
    })
}

fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

fn reason(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    if [
        "token",
        "secret",
        "password",
        "bearer",
        "://",
        "api_key",
        "authorization",
        "=",
    ]
    .iter()
    .any(|key| lower.contains(key))
        || value.chars().any(char::is_control)
    {
        return "[redacted]".into();
    }
    value.chars().take(256).collect()
}

// Only read after poll signals bytes or EOF. Bound both a silent source and
// one that never closes its pipe, even if it has spawned a helper.
fn capture(child: &mut Child, deadline: Instant) -> Result<Vec<u8>, State> {
    let mut pipe = child.stdout.take().ok_or(State::Unavailable)?;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        if cancelled() {
            return Err(State::Unavailable);
        }
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or(State::TimedOut)?;
        let remaining = if SHUTDOWN.with(|stop| stop.borrow().is_some()) {
            remaining.min(Duration::from_millis(40))
        } else {
            remaining
        };
        let timeout = Timespec::try_from(remaining).map_err(|_| State::TimedOut)?;
        match poll(&mut [PollFd::new(&pipe, PollFlags::IN)], Some(&timeout)) {
            Ok(0) => continue,
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => return Err(State::Unavailable),
            Ok(_) => {}
        }
        let n = pipe.read(&mut buf).map_err(|_| State::Unavailable)?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > MAX_BYTES {
            return Err(State::Oversized);
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    Ok(bytes)
}

pub(super) fn invoke(name: &str, args: &[&str]) -> Result<Vec<u8>, State> {
    let (status, bytes) = run(name, args, DEADLINE)?;
    if status.success() {
        return Ok(bytes);
    }
    if name == "rcop"
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && val["error"]
            .as_str()
            .is_some_and(|e| e.contains("Permission denied") || e.contains("os error 13"))
    {
        return Err(State::Denied);
    }
    // Sleepi does not expose structured config errors. Distinguish
    // missing or unreadable default config without publishing paths or stderr.
    if name == "sleepi"
        && status.code() == Some(1)
        && let Some(home) = std::env::var_os("HOME")
    {
        let cfg = std::path::Path::new(&home).join(".sleepi/config.json");
        match std::fs::OpenOptions::new().read(true).open(&cfg) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(State::Unsupported),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(State::Denied),
            _ => {}
        }
    }
    Err(State::Unavailable)
}

pub(super) fn run(
    name: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>), State> {
    if cancelled() {
        return Err(State::Unavailable);
    }
    let deadline = Instant::now() + timeout;
    let mut child = Command::new(name)
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::PermissionDenied => State::Denied,
            _ => State::Unavailable,
        })?;
    let output = capture(&mut child, deadline);
    // Keep the leader waitable until after group cleanup. Reaping it first
    // (including via try_wait) would allow a new process to reuse its PGID.
    let pid = Pid::from_raw(child.id() as i32).ok_or(State::Unavailable)?;
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let completed = loop {
        match waitid(WaitId::Pid(pid), options) {
            Ok(Some(_)) => break true,
            Ok(None) if output.is_err() || cancelled() || Instant::now() >= deadline => {
                break false;
            }
            Ok(None) => thread::sleep(Duration::from_millis(2)),
            Err(rustix::io::Errno::INTR) => continue,
            // Another reaper already collected the child. Never signal a
            // process group when we can no longer establish ownership.
            Err(rustix::io::Errno::CHILD) => return Err(State::Unavailable),
            Err(_) => break false,
        }
    };
    let _ = kill_process_group(pid, Signal::KILL);
    if !completed {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| State::Unavailable)?;
    let bytes = output?;
    if !completed {
        return Err(State::TimedOut);
    }
    Ok((status, bytes))
}

fn read(name: &str) -> Result<Reading, State> {
    if name == "rcop"
        && let Some(path) = std::env::var_os("OPS_MAN_RCOP_SNAPSHOT")
    {
        return snapshot::read(std::path::Path::new(&path));
    }
    let last = rcop::limit().to_string();
    let history = ["incidents", "--history", "--last", &last, "--json"];
    let snapshot_cmd = ["snapshot", "--json"];
    let use_snapshot = std::env::var_os("OPS_MAN_RCOP_MODE").is_some_and(|v| v == "snapshot");
    let (args, parse): (_, fn(_, _) -> _) = match (name, use_snapshot) {
        ("rcop", true) => (snapshot_cmd.as_slice(), snapshot::parse_document),
        ("rcop", false) => (history.as_slice(), rcop::parse),
        ("sleepi", _) => (sleepi::ARGS, sleepi::parse),
        _ => return Err(State::Unsupported),
    };
    let bytes = invoke(name, args)?;
    let value = serde_json::from_slice(&bytes).map_err(|_| State::Malformed)?;
    parse(value, now_ms())
}

#[derive(Default)]
struct Backoff {
    retry: Option<(Instant, State)>,
    failures: u32,
}

impl Backoff {
    fn sample(&mut self, now: Instant, fetch: impl FnOnce() -> Result<Reading, State>) -> Reading {
        if let Some((at, state)) = self.retry
            && now < at
        {
            return Reading::failed(state);
        }
        match fetch() {
            Ok(sample) => {
                *self = Self::default();
                sample
            }
            Err(state) => {
                self.retry = Some((now + Duration::from_secs(5 << self.failures), state));
                self.failures = (self.failures + 1).min(3);
                Reading::failed(state)
            }
        }
    }
}

pub(super) type Samples = [Reading; 2];

pub(super) fn relevant(command: &str, provider: &str) -> bool {
    match command {
        "services" => provider == "sleepi",
        "resources" | "workloads" | "events" => provider == "rcop",
        _ => true,
    }
}

pub(super) fn collect(command: &str, mut update: impl FnMut(&Samples, usize)) -> Samples {
    // Only the local host uses these gates. An SSH target runs its own CLI.
    static GATES: std::sync::LazyLock<[Mutex<Backoff>; 2]> =
        std::sync::LazyLock::new(Default::default);
    let mut samples = std::array::from_fn(|_| Reading::failed(State::Unavailable));
    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        for (index, name) in ["rcop", "sleepi"].into_iter().enumerate() {
            if !relevant(command, name) {
                continue;
            }
            let tx = tx.clone();
            let stop = SHUTDOWN.with(|slot| slot.borrow().clone());
            let _ = thread::Builder::new().spawn_scoped(scope, move || {
                with_shutdown(stop, || {
                    let sample = match GATES[index].try_lock() {
                        Ok(mut gate) => gate.sample(Instant::now(), || read(name)),
                        Err(_) => Reading::failed(State::Unavailable),
                    };
                    let _ = tx.send((index, sample));
                })
            });
        }
        drop(tx);
        for (number, (index, sample)) in rx.into_iter().enumerate() {
            samples[index] = sample;
            if number == 0 && relevant(command, "rcop") && relevant(command, "sleepi") {
                update(&samples, index);
            }
        }
    });
    samples
}

#[test]
fn retry_window() {
    let start = Instant::now();
    let mut gate = Backoff::default();
    let mut calls = 0;
    for (secs, succeeds, expected_calls) in [
        (0, false, 1),
        (4, false, 1),
        (5, false, 2),
        (14, false, 2),
        (15, true, 3),
        (16, true, 4),
    ] {
        gate.sample(start + Duration::from_secs(secs), || {
            calls += 1;
            if succeeds {
                Ok(Reading::failed(State::Fresh))
            } else {
                Err(State::TimedOut)
            }
        });
        assert_eq!(calls, expected_calls);
    }
}
