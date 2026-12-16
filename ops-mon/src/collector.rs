//! Shared bounds and cancellation for SSH and local filesystem collectors.
use std::{
    io::{self, Read},
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const LIMIT: usize = 256 * 1024;

struct Collector {
    child: Child,
    reaped: bool,
}

impl Drop for Collector {
    fn drop(&mut self) {
        // Only signal the private group while its leader is still ours. A
        // reaped PID could have been reused by an unrelated process.
        if !self.reaped {
            // SAFETY: process_group(0) made this child the group leader.
            unsafe {
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
            let _ = self.child.wait();
        }
    }
}

pub fn run(command: &mut Command, timeout: Duration, stop: &AtomicBool) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let mut collector = Collector {
        reaped: false,
        child: command
            .process_group(0)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?,
    };
    let mut pipe = collector.child.stdout.take().unwrap();
    let mut fd = libc::pollfd {
        fd: pipe.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let mut reply = Vec::new();
    let mut buf = [0; 8192];
    let mut eof = false;
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        if eof {
            if let Some(status) = collector.child.try_wait()? {
                collector.reaped = true;
                return if status.success() {
                    Ok(reply)
                } else {
                    Err(io::Error::other("collector failed"))
                };
            }
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        // SAFETY: fd describes one live pipe, with no other readers. Poll
        // before each read so that partial replies cannot block cancellation.
        match unsafe { libc::poll(&mut fd, 1, 20) } {
            -1 => return Err(io::Error::last_os_error()),
            0 => continue,
            _ => {}
        }
        let n = pipe.read(&mut buf)?;
        if reply.len() + n > LIMIT {
            return Err(io::Error::other("collector reply exceeds 256 KiB"));
        }
        eof = n == 0;
        reply.extend_from_slice(&buf[..n]);
    }
    Err(io::ErrorKind::TimedOut.into())
}
