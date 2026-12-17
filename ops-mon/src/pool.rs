//! A fixed number of workers share a round-robin cursor. A host with no
//! deadline is in flight. No queue of missed refreshes can accumulate.
use crate::{
    diagnostics::{self, Diagnostic},
    profile::{CollectionConfig, Profile},
    sample::{self, Observation, Status},
    ssh,
};
use std::{
    io,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct Schedule {
    due: Vec<Option<Duration>>,
    failures: Vec<u32>,
    cursor: usize,
}

impl Schedule {
    fn new(count: usize) -> Self {
        Self {
            due: vec![Some(Duration::ZERO); count],
            failures: vec![0; count],
            cursor: 0,
        }
    }

    fn claim(&mut self, now: Duration) -> Result<usize, Duration> {
        let count = self.due.len();
        let mut wait = Duration::from_secs(300);
        for offset in 0..count {
            let i = (self.cursor + offset) % count;
            if let Some(due) = self.due[i] {
                if due <= now {
                    self.due[i] = None;
                    self.cursor = (i + 1) % count;
                    return Ok(i);
                }
                wait = wait.min(due - now);
            }
        }
        Err(wait)
    }

    fn finish(
        &mut self,
        index: usize,
        started: Duration,
        now: Duration,
        period: Duration,
        ok: bool,
        collection: &CollectionConfig,
    ) {
        let delay = if ok {
            self.failures[index] = 0;
            period
        } else {
            self.failures[index] = self.failures[index].saturating_add(1);
            let exp = self.failures[index]
                .saturating_sub(1)
                .min(collection.retry_max_attempts.saturating_sub(1))
                .min(30);
            let backoff_secs = collection
                .retry_base_seconds
                .saturating_mul(1u64 << exp)
                .min(collection.retry_max_seconds);
            Duration::from_secs(backoff_secs).max(period)
        };
        let next = started + delay;
        self.due[index] = Some(if next > now { next } else { now + delay });
    }
}

pub struct State {
    schedule: Schedule,
    pub observations: Vec<Observation>,
    pub diagnostics: Vec<Diagnostic>,
    status: Vec<(Status, Option<u64>)>,
    changed: bool,
}

impl State {
    pub fn changed(&mut self, now: Duration, stale: u64) -> bool {
        let mut changed = std::mem::take(&mut self.changed);
        for (observation, old) in self.observations.iter().zip(&mut self.status) {
            let current = observation.status(now, stale);
            changed |= *old != current;
            *old = current;
        }
        changed
    }
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    stop: Arc<AtomicBool>,
    ssh_control: Option<ssh::SshControl>,
    diagnostic_target: AtomicUsize,
}

impl Shared {
    fn work(&self, profile: &Profile, start: Instant) {
        let period = Duration::from_secs(profile.refresh_seconds);
        let timeout = Duration::from_secs(profile.timeout_seconds);
        let mut state = self.state.lock().unwrap();
        while !self.stop.load(Ordering::Relaxed) {
            let now = start.elapsed();
            let index = match state.schedule.claim(now) {
                Ok(index) => index,
                Err(wait) => {
                    state = self.wake.wait_timeout(state, wait).unwrap().0;
                    continue;
                }
            };
            drop(state);
            let host = &profile.hosts[index];
            let collect_details = index == self.diagnostic_target.load(Ordering::Relaxed)
                && host.ssh.is_none()
                && !host.mesh;
            let mut diagnostic_host;
            let host = if collect_details && !host.metrics.contains(&crate::profile::Metric::Disk) {
                diagnostic_host = host.clone();
                diagnostic_host.metrics.push(crate::profile::Metric::Disk);
                &diagnostic_host
            } else {
                host
            };
            // Mesh peers are never scheduled for SSH or local collection.
            let result = if host.mesh {
                Err(io::Error::other("mesh peers are not collection targets"))
            } else {
                match &host.ssh {
                    Some(alias) => ssh::collect_with_options(
                        host,
                        alias,
                        timeout,
                        &self.stop,
                        &profile.collection,
                        self.ssh_control.as_ref(),
                    ),
                    None => sample::local(host, timeout, &self.stop).map(|s| (s, 0)),
                }
            };
            let raw = (collect_details && result.is_ok() && !self.stop.load(Ordering::Relaxed))
                .then(|| diagnostics::read(&self.stop));
            let finished = start.elapsed();
            let ok = result.is_ok();
            let attempted_bytes = match &result {
                Ok((_, bytes)) => *bytes,
                Err(_) => 0,
            };
            state = self.state.lock().unwrap();
            let State {
                observations,
                diagnostics,
                ..
            } = &mut *state;
            let obs = &mut observations[index];
            let continuous = result.as_ref().is_ok_and(|(next, _)| obs.continues(next));
            obs.record_with_bytes(result, attempted_bytes, finished);
            if collect_details {
                diagnostics[index].record(raw, obs, finished, period, continuous);
            } else {
                diagnostics[index].interrupt(finished);
            }
            state.changed = true;
            state
                .schedule
                .finish(index, now, finished, period, ok, &profile.collection);
            self.wake.notify_one();
        }
    }
}

pub struct Pool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl Pool {
    pub fn start(
        profile: &Arc<Profile>,
        start: Instant,
        stop: Arc<AtomicBool>,
        diagnostic_target: Option<usize>,
    ) -> io::Result<Self> {
        let count = profile.hosts.len();
        let has_ssh = profile.hosts.iter().any(|h| !h.mesh && h.ssh.is_some());
        let ssh_control = if profile.collection.ssh_reuse && has_ssh {
            // Safe fallback to cold-poll if private runtime directory cannot be created.
            ssh::SshControl::new().ok()
        } else {
            None
        };
        let mut pool = Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    schedule: Schedule::new(count),
                    observations: (0..count).map(|_| Observation::default()).collect(),
                    diagnostics: (0..count).map(|_| Diagnostic::default()).collect(),
                    status: vec![(Status::Waiting, None); count],
                    changed: true,
                }),
                wake: Condvar::new(),
                stop,
                ssh_control,
                diagnostic_target: AtomicUsize::new(diagnostic_target.unwrap_or(usize::MAX)),
            }),
            workers: Vec::new(),
        };
        for _ in 0..count.min(profile.parallelism) {
            let shared = pool.shared.clone();
            let profile = profile.clone();
            pool.workers
                .push(thread::Builder::new().spawn(move || shared.work(&profile, start))?);
        }
        Ok(pool)
    }

    pub fn set_diagnostic_target(&self, target: Option<usize>) {
        self.shared
            .diagnostic_target
            .store(target.unwrap_or(usize::MAX), Ordering::Relaxed);
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.shared.state.lock().unwrap()
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // Synchronize with the predicate before waking sleeping workers,
        // including on error exits from the terminal loop.
        {
            let _guard = self.state();
            self.shared.stop.store(true, Ordering::Relaxed);
            self.shared.wake.notify_all();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        if let Some(ctrl) = &self.shared.ssh_control {
            ctrl.cleanup();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Duration = Duration::from_secs(1);

    #[test]
    fn skip_busy_hosts_and_backlogs() {
        let mut schedule = Schedule::new(4);
        let mut starts = Vec::new();
        let default_cfg = CollectionConfig::default();
        // Slot one is blocked for five periods. Slot two runs through the rest.
        assert_eq!(schedule.claim(Duration::ZERO), Ok(0));
        for t in 0..5 {
            let now = S * t;
            for _ in 0..3 {
                let index = schedule.claim(now).unwrap();
                starts.push(index);
                schedule.finish(index, now, now, S, true, &default_cfg);
            }
            assert_eq!(schedule.claim(now), Err(S));
        }
        assert_eq!(starts, [1, 2, 3].repeat(5));
        schedule.finish(0, Duration::ZERO, S * 5, S, true, &default_cfg);
        assert_eq!(schedule.due[0], Some(S * 6));

        // After a long suspension each host may be claimed once, with no replay.
        let now = S * 1000;
        for i in 0..4 {
            assert_eq!(schedule.claim(now), Ok(i));
            schedule.finish(i, now, now, S, true, &default_cfg);
        }
        assert_eq!(schedule.claim(now), Err(S));
    }

    #[test]
    fn slow_hosts_cannot_starve_later_entries() {
        let mut schedule = Schedule::new(7);
        let default_cfg = CollectionConfig::default();
        for t in 0..21 {
            let now = S * t;
            let index = schedule.claim(now).unwrap();
            assert_eq!(index, t as usize % 7);
            schedule.finish(index, now, now, S, true, &default_cfg);
        }
    }

    #[test]
    fn bounded_retry_backoff_and_recovery_without_catchup_burst() {
        let cfg = CollectionConfig {
            retry_base_seconds: 10,
            retry_max_seconds: 40,
            retry_max_attempts: 4,
            ..CollectionConfig::default()
        };
        let period = S * 5;
        let mut schedule = Schedule::new(2);

        // Initial poll at t=0 fails -> 10s backoff (next due t=10).
        assert_eq!(schedule.claim(Duration::ZERO), Ok(0));
        schedule.finish(0, Duration::ZERO, S * 2, period, false, &cfg);
        assert_eq!(schedule.due[0], Some(S * 10));

        // Host 1 succeeds at t=0 -> normal 5s period (next due t=5).
        assert_eq!(schedule.claim(Duration::ZERO), Ok(1));
        schedule.finish(1, Duration::ZERO, S * 2, period, true, &cfg);
        assert_eq!(schedule.due[1], Some(S * 5));

        // Failure #2 at t=10 -> 20s backoff (next due t=30). Keep host 1 in flight at t=10 so host 0 is next.
        assert_eq!(schedule.claim(S * 10), Ok(0));
        assert_eq!(schedule.claim(S * 10), Ok(1));
        schedule.finish(0, S * 10, S * 12, period, false, &cfg);
        assert_eq!(schedule.due[0], Some(S * 30));

        // Failure #3 at t=30 -> 40s backoff (capped at retry_max_seconds=40, next due t=70).
        // Host 1 is still in flight (overlapping poll skipped).
        assert_eq!(schedule.claim(S * 30), Ok(0));
        assert_eq!(schedule.claim(S * 30), Err(S * 300));
        schedule.finish(0, S * 30, S * 32, period, false, &cfg);
        assert_eq!(schedule.due[0], Some(S * 70));

        // Failure #4 at t=70 -> still capped at 40s (next due t=110).
        assert_eq!(schedule.claim(S * 70), Ok(0));
        schedule.finish(0, S * 70, S * 72, period, false, &cfg);
        assert_eq!(schedule.due[0], Some(S * 110));

        // Host 1 finishes at t=100, then prolonged outage until t=500 -> each host claimed once, zero burst.
        schedule.finish(1, S * 10, S * 100, period, true, &cfg);
        assert_eq!(schedule.claim(S * 500), Ok(1));
        assert_eq!(schedule.claim(S * 500), Ok(0));
        assert_eq!(schedule.claim(S * 500), Err(S * 300));
        schedule.finish(0, S * 500, S * 501, period, true, &cfg);
        assert_eq!(schedule.failures[0], 0);
        assert_eq!(schedule.due[0], Some(S * 505));
    }
}
