use std::{
    cell::Cell,
    io::{self, Write},
    os::fd::RawFd,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const OUTPUT_LIMIT: Duration = Duration::from_millis(250);
const RETRY_DELAY: Duration = Duration::from_millis(10);

/// Stdout and stdin can share the same open file description on a PTY.
pub(crate) struct NonblockingFd {
    fd: RawFd,
    original: libc::c_int,
}

impl NonblockingFd {
    pub(crate) fn start(fd: RawFd) -> io::Result<Self> {
        // SAFETY: call sites pass an open standard file descriptor.
        let original = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if original < 0
            || unsafe { libc::fcntl(fd, libc::F_SETFL, original | libc::O_NONBLOCK) } < 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, original })
    }
}

impl Drop for NonblockingFd {
    fn drop(&mut self) {
        // SAFETY: the application keeps standard file descriptors open.
        unsafe { libc::fcntl(self.fd, libc::F_SETFL, self.original) };
    }
}

fn write_fd(fd: RawFd, bytes: &[u8]) -> io::Result<usize> {
    // SAFETY: bytes contains len initialized bytes, and write only reads them.
    let count = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
    if count < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(count as usize)
    }
}

#[derive(Debug)]
pub(crate) struct ShutdownRequested;

impl std::fmt::Display for ShutdownRequested {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("terminal shutdown requested")
    }
}

impl std::error::Error for ShutdownRequested {}

pub(crate) struct TerminalOutput<'a> {
    stop: Option<&'a AtomicBool>,
    recovery: Option<&'a Cell<bool>>,
}

impl<'a> TerminalOutput<'a> {
    pub(crate) fn new(stop: &'a AtomicBool) -> Self {
        Self {
            stop: Some(stop),
            recovery: None,
        }
    }

    pub(crate) fn with_recovery(mut self, flag: &'a Cell<bool>) -> Self {
        self.recovery = Some(flag);
        self
    }

    pub(crate) fn best_effort() -> Self {
        Self {
            stop: None,
            recovery: None,
        }
    }
}

impl Write for TerminalOutput<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // Teardown must restore termios even if escape sequences cannot be sent.
        let Some(stop) = self.stop.filter(|_| !self.recovery.is_some_and(Cell::get)) else {
            let _ = write_fd(libc::STDOUT_FILENO, bytes);
            return Ok(bytes.len());
        };
        let deadline = Instant::now() + OUTPUT_LIMIT;
        loop {
            if stop.load(Ordering::Relaxed) {
                // Write::write_all automatically retries Interrupted.
                return Err(io::Error::other(ShutdownRequested));
            }
            match write_fd(libc::STDOUT_FILENO, bytes) {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "terminal output stalled",
                        ));
                    }
                    thread::sleep(left.min(RETRY_DELAY));
                }
                result => return result,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        // Writes go directly to the descriptor, without a userspace buffer.
        Ok(())
    }
}

pub(crate) fn report_error(message: &str) {
    if let Ok(_guard) = NonblockingFd::start(libc::STDERR_FILENO) {
        let _ = write_fd(libc::STDERR_FILENO, message.as_bytes());
    }
}
