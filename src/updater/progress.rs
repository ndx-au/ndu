use std::fmt::Display;
use std::io::{self, IsTerminal, Write};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Reports human-facing work to stderr and animates only on an interactive terminal.
pub struct Progress {
    enabled: bool,
    animate: bool,
}

impl Progress {
    pub fn new(quiet: bool, plain: bool) -> Self {
        Self {
            enabled: !quiet,
            animate: !quiet
                && !plain
                && std::env::var("TERM").as_deref() != Ok("dumb")
                && io::stderr().is_terminal(),
        }
    }

    pub fn step(&self, message: impl Display) {
        if self.enabled {
            let _ = writeln!(io::stderr().lock(), "{message}");
        }
    }

    /// Prints a step and keeps its indicator active until the work returns.
    pub fn activity<T>(&self, message: impl Display, work: impl FnOnce() -> T) -> T {
        self.step(message);
        let _indicator = self.animate.then(Indicator::start);
        work()
    }
}

struct Indicator(Option<(Sender<()>, JoinHandle<()>)>);

impl Indicator {
    fn start() -> Self {
        let (stop, signal) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("ndu-progress".into())
            .spawn(move || {
                let start = Instant::now();
                let mut frame = 0;
                let mut width = 0;
                while signal.recv_timeout(Duration::from_millis(125))
                    == Err(RecvTimeoutError::Timeout)
                {
                    let block = frame % 12;
                    let position = block.min(12 - block);
                    let mut bar = [b'-'; 9];
                    bar[position..position + 3].fill(b'=');
                    let line = format!(
                        "[{}] {}s",
                        std::str::from_utf8(&bar).expect("ASCII indicator"),
                        start.elapsed().as_secs()
                    );
                    width = line.len();
                    let mut stderr = io::stderr().lock();
                    let _ = write!(stderr, "\r{line}");
                    let _ = stderr.flush();
                    frame += 1;
                }
                if frame > 0 {
                    let mut stderr = io::stderr().lock();
                    let _ = write!(stderr, "\r{:width$}\r", "");
                    let _ = stderr.flush();
                }
            })
            .ok();
        Self(worker.map(|worker| (stop, worker)))
    }
}

impl Drop for Indicator {
    fn drop(&mut self) {
        if let Some((stop, worker)) = self.0.take() {
            let _ = stop.send(());
            let _ = worker.join();
        }
    }
}
