use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const PORT: u16 = 43111;

pub fn command(program: &str, args: &[&str], limit: usize) -> io::Result<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        let mut output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("missing stdout"))?;
        // SAFETY: set nonblocking on a live descriptor owned by this call.
        if unsafe { libc::fcntl(output.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut bytes = Vec::new();
        let mut buffer = [0; 8192];
        let mut eof = false;
        while Instant::now() < deadline {
            if !eof {
                match output.read(&mut buffer) {
                    Ok(0) => eof = true,
                    Ok(count) if bytes.len() + count <= limit => {
                        bytes.extend_from_slice(&buffer[..count]);
                        continue;
                    }
                    Ok(_) => return Err(io::Error::other("discovery output exceeded limit")),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
                    Err(error) => return Err(error),
                }
            }
            if eof && let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(bytes)
                } else {
                    Err(io::Error::other("discovery command failed"))
                };
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "discovery command timed out",
        ))
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

pub fn scoped_id(seed: &str, domain: &str, scope: &str) -> String {
    use sha2::{Digest, Sha256};
    let bytes = Sha256::digest(format!("ndu mesh v1 {domain} {seed} {scope}"));
    let hex = hex::encode(&bytes[..16]);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub fn seed() -> io::Result<String> {
    use std::io::Write;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let dir = super::lan::config_dir()
        .ok_or_else(|| io::Error::other("mesh config directory unavailable"))?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("mesh-peer");
    let read = || {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)?;
        let meta = file.metadata()?;
        // SAFETY: geteuid has no pointer arguments.
        if !meta.is_file()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o777 != 0o600
        {
            return Err(io::Error::other("mesh peer seed must be private"));
        }
        let mut seed = String::new();
        file.take(65).read_to_string(&mut seed)?;
        if seed.len() != 64 || hex::decode(&seed).is_err() {
            return Err(io::Error::other("invalid mesh peer seed"));
        }
        Ok(seed)
    };
    match read() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        result => return result,
    }
    let mut bytes = [0; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let seed = hex::encode(bytes);
    match std::fs::OpenOptions::new()
        .write(true)
        .mode(0o600)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => {
            file.write_all(seed.as_bytes())?;
            Ok(seed)
        }
        Err(error) => Err(error),
    }
}
