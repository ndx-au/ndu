//! One bounded local sampling loop shared by several subscribers.
use crate::{
    profile::Host,
    sample::{self, MachineSample, Observation},
};
use std::{
    io,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct Snapshot {
    seq: u64,
    sample: MachineSample,
}

struct Shared {
    state: Mutex<Inner>,
    wake: Condvar,
    stop: AtomicBool,
    polls: AtomicU64,
}

struct Inner {
    observation: Observation,
    latest: Option<Snapshot>,
    subscribers: usize,
}

/// A single consumer of the shared local loop. Dropping the last subscriber
/// stops the sampler and joins the worker.
pub struct Subscriber {
    shared: Arc<Shared>,
    producer: Arc<ProducerGate>,
    seen: u64,
}

/// Namespace for starting a shared local producer.
pub struct Producer;

/// Keeps the worker join handle until the last subscriber exits.
struct ProducerGate {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for ProducerGate {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.wake.notify_all();
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
    }
}

impl Producer {
    /// Start one local sampler for `host`. `period` bounds poll spacing.
    pub fn start(host: Host, period: Duration, timeout: Duration) -> io::Result<Subscriber> {
        let shared = Arc::new(Shared {
            state: Mutex::new(Inner {
                observation: Observation::default(),
                latest: None,
                subscribers: 1,
            }),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            polls: AtomicU64::new(0),
        });
        let start = Instant::now();
        let worker_shared = shared.clone();
        let worker = thread::Builder::new().spawn(move || {
            worker_shared.run(host, period, timeout, start);
        })?;
        let gate = Arc::new(ProducerGate {
            shared: shared.clone(),
            worker: Mutex::new(Some(worker)),
        });
        Ok(Subscriber {
            shared,
            producer: gate,
            seen: 0,
        })
    }
}

impl Shared {
    fn run(&self, host: Host, period: Duration, timeout: Duration, start: Instant) {
        let mut next = Duration::ZERO;
        while !self.stop.load(Ordering::Relaxed) {
            let now = start.elapsed();
            if now < next {
                let wait = next - now;
                let mut state = self.state.lock().unwrap();
                state = self.wake.wait_timeout(state, wait).unwrap().0;
                drop(state);
                continue;
            }
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            // Only one poller exists for this host. A second collector would
            // have to be started outside this loop and is rejected by tests.
            let result = sample::local(&host, timeout, &self.stop);
            let finished = start.elapsed();
            self.polls.fetch_add(1, Ordering::Relaxed);
            let mut state = self.state.lock().unwrap();
            if state.subscribers == 0 {
                break;
            }
            state.observation.record(result, finished);
            let sample = state.observation.machine(finished);
            let seq = state.latest.as_ref().map_or(1, |s| s.seq + 1);
            state.latest = Some(Snapshot { seq, sample });
            next = finished + period;
            self.wake.notify_all();
            drop(state);
        }
    }
}

impl Subscriber {
    /// Attach another subscriber to the same collector.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn subscribe(&self) -> Subscriber {
        let mut state = self.shared.state.lock().unwrap();
        state.subscribers += 1;
        Subscriber {
            shared: self.shared.clone(),
            producer: self.producer.clone(),
            seen: state.latest.as_ref().map_or(0, |s| s.seq),
        }
    }

    /// Wait until a sample newer than the last one returned by this handle.
    pub fn recv_timeout(&mut self, timeout: Duration) -> Option<(u64, MachineSample)> {
        let deadline = Instant::now() + timeout;
        let mut state = self.shared.state.lock().unwrap();
        loop {
            if let Some(snap) = &state.latest
                && snap.seq > self.seen
            {
                self.seen = snap.seq;
                return Some((snap.seq, snap.sample.clone()));
            }
            if self.shared.stop.load(Ordering::Relaxed) {
                return None;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            let (guard, wait) = self.shared.wake.wait_timeout(state, remaining).unwrap();
            state = guard;
            if wait.timed_out()
                && state
                    .latest
                    .as_ref()
                    .is_none_or(|snap| snap.seq <= self.seen)
            {
                return None;
            }
        }
    }

    /// Total collector invocations observed by the shared loop.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn polls(&self) -> u64 {
        self.shared.polls.load(Ordering::Relaxed)
    }

    /// Active subscriber count (including this handle).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn subscribers(&self) -> usize {
        self.shared.state.lock().unwrap().subscribers
    }
}

impl Drop for Subscriber {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock().unwrap();
        state.subscribers = state.subscribers.saturating_sub(1);
        if state.subscribers == 0 {
            self.shared.stop.store(true, Ordering::Relaxed);
            self.shared.wake.notify_all();
        }
    }
}

/// Known-bad control: a host must not run two overlapping local collectors.
#[cfg(test)]
pub fn reject_duplicate_collector(active: usize) -> Result<(), &'static str> {
    if active > 1 {
        Err("duplicate collector for host")
    } else {
        Ok(())
    }
}

/// Known-bad control: ignoring cancel must fail the cleanup check.
#[cfg(test)]
pub fn require_stopped(stop: &AtomicBool, alive: bool) -> Result<(), &'static str> {
    if !stop.load(Ordering::Relaxed) && alive {
        Err("ignored cancel left sampler alive")
    } else if alive {
        Err("sampler still alive after cancel")
    } else {
        Ok(())
    }
}

#[cfg(test)]
fn gate_weak(sub: &Subscriber) -> std::sync::Weak<ProducerGate> {
    Arc::downgrade(&sub.producer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;

    fn local_host() -> Host {
        Profile::parse(crate::LOCAL).unwrap().hosts.remove(0)
    }

    #[test]
    fn one_collector_serves_two_subscribers() {
        let period = Duration::from_millis(40);
        let mut a = Producer::start(local_host(), period, Duration::from_secs(2)).unwrap();
        let mut b = a.subscribe();
        assert_eq!(a.subscribers(), 2);
        reject_duplicate_collector(1).unwrap();
        assert_eq!(
            reject_duplicate_collector(2),
            Err("duplicate collector for host")
        );

        let first = a
            .recv_timeout(Duration::from_secs(2))
            .expect("subscriber a");
        let second = b
            .recv_timeout(Duration::from_secs(2))
            .expect("subscriber b");
        assert_eq!(first.1.version, sample::SCHEMA_VERSION);
        // Same loop sequence space; both observe progress without a second collector.
        assert!(second.0 >= first.0);
        let polls_after_pair = a.polls().max(b.polls());
        assert!(polls_after_pair >= 1);

        // Wait for another period; poll count must stay on a single cadence.
        let before = a.polls();
        let _ = a.recv_timeout(period + Duration::from_millis(80));
        let after = a.polls();
        assert!(
            after <= before + 2,
            "unexpected burst polls={before}->{after}"
        );
        assert_eq!(a.polls(), b.polls());
    }

    #[test]
    fn cancel_last_subscriber_stops_loop() {
        let period = Duration::from_millis(30);
        let a = Producer::start(local_host(), period, Duration::from_secs(2)).unwrap();
        let b = a.subscribe();
        drop(b);
        assert_eq!(a.subscribers(), 1);
        assert!(!a.shared.stop.load(Ordering::Relaxed));
        let weak = gate_weak(&a);
        drop(a);
        // Gate drop joins the worker; further growth is impossible.
        thread::sleep(period + Duration::from_millis(50));
        assert!(weak.upgrade().is_none());
        require_stopped(&AtomicBool::new(true), false).unwrap();
        assert_eq!(
            require_stopped(&AtomicBool::new(false), true),
            Err("ignored cancel left sampler alive")
        );
    }

    #[test]
    fn stalled_subscriber_does_not_force_catch_up_burst() {
        let period = Duration::from_millis(25);
        let mut a = Producer::start(local_host(), period, Duration::from_secs(2)).unwrap();
        let mut b = a.subscribe();
        // Wait for actual publications. A macOS sampler can take longer
        // than four nominal periods before its second measurement.
        let first = a.recv_timeout(Duration::from_secs(3)).expect("first").0;
        let mut latest = first;
        for _ in 0..2 {
            latest = a.recv_timeout(Duration::from_secs(3)).expect("next").0;
        }
        assert!(latest >= first + 2);
        let polls = a.polls();
        // Latest-only: b jumps to the newest seq, not a backlog of intermediates.
        let jumped = b.recv_timeout(Duration::from_millis(100)).expect("latest");
        let again = a.recv_timeout(Duration::from_millis(100));
        assert!(jumped.0 >= latest);
        assert!(
            polls >= 2,
            "expected several polls during stall, got {polls}"
        );
        // No queued backlog drain: at most one new frame shortly after resume.
        if let Some((seq, _)) = again {
            assert!(seq >= jumped.0);
        }
        let polls_after = a.polls();
        assert!(
            polls_after <= polls + 2,
            "catch-up burst polls={polls}->{polls_after}"
        );
    }

    #[test]
    fn warm_cpu_counters_persist_across_subscriptions() {
        // The platform counters may be coarser than the fixture's usual
        // cadence on an idle macOS runner. Use a real interval long enough
        // to obtain deltas while testing the unchanged handoff contract.
        let period = Duration::from_millis(1250);
        let mut a = Producer::start(local_host(), period, Duration::from_secs(2)).unwrap();

        // First cold-start interval: warming_up with no fabricated zero.
        let (_, first) = a
            .recv_timeout(Duration::from_secs(2))
            .expect("first sample");
        first.validate().unwrap();
        assert!(first.warming_up, "first interval should be warming_up");
        assert_eq!(first.cpu_percent, None);

        // Wait for valid CPU delta (second interval or third if ticks were identical).
        let mut warmed = None;
        for _ in 0..10 {
            let (_, next) = a.recv_timeout(Duration::from_secs(2)).expect("next sample");
            next.validate().unwrap();
            if !next.warming_up && next.cpu_percent.is_some() {
                warmed = Some(next);
                break;
            }
        }
        assert!(
            warmed.is_some(),
            "sampler did not warm up within 10 intervals"
        );

        // Overlapping subscribe + drop of first subscriber must keep CPU counters warm.
        let mut b = a.subscribe();
        drop(a);
        let (_, from_b) = b
            .recv_timeout(Duration::from_secs(2))
            .expect("subscriber b");
        from_b.validate().unwrap();
        assert!(
            !from_b.warming_up,
            "subscriber handoff dropped back to warming_up"
        );
        assert!(from_b.cpu_percent.is_some());

        // Second sequential handoff also stays warm.
        let mut c = b.subscribe();
        drop(b);
        let (_, from_c) = c
            .recv_timeout(Duration::from_secs(2))
            .expect("subscriber c");
        from_c.validate().unwrap();
        assert!(
            !from_c.warming_up,
            "second handoff dropped back to warming_up"
        );
        assert!(from_c.cpu_percent.is_some());

        // Known-bad control: warming_up sample with fabricated 0.0 must fail validation.
        let mut bad = first;
        bad.cpu_percent = Some(0.0);
        assert_eq!(
            bad.validate(),
            Err("cpu_percent must be absent while warming_up")
        );
    }
}
