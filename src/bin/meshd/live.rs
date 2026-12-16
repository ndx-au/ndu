//! Bound passive producer reads independently of the broker's client loop.
use super::super::local::{check_dir, owner, same_user};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_BYTES: usize = 16_384;
const MAX_AGE_MS: u64 = 60_000;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
const CHECK_INTERVAL: Duration = Duration::from_millis(10);

type Capture = Option<(Value, Instant)>;

#[derive(Default)]
struct Captures {
    ops_mon: Capture,
    sleepi: Capture,
    cpu_warmup: Option<(u64, Instant)>,
}

#[derive(Default)]
pub(super) struct Samples {
    pub ops_mon: Option<Value>,
    pub sleepi: Option<Value>,
    pub cpu_warmup: Option<u64>,
}

#[derive(Default)]
pub(super) struct Live {
    job: Option<JoinHandle<Captures>>,
    cancel: Arc<AtomicBool>,
}

impl Live {
    pub(super) fn start(&mut self) {
        if self.job.is_some() {
            return;
        }
        let cancel = Arc::clone(&self.cancel);
        self.job = thread::Builder::new()
            .name("meshd-providers".into())
            .spawn(move || {
                let sleepi = sample_sleepi(&cancel).map(|sample| (sample, Instant::now()));
                let sample = sample_ops_mon(&cancel).unwrap_or_default();
                let now = Instant::now();
                Captures {
                    ops_mon: sample.provider.map(|provider| (provider, now)),
                    sleepi,
                    cpu_warmup: sample.cpu_warmup.map(|age| (age, now)),
                }
            })
            .ok();
    }

    pub(super) fn take(&mut self, now: Instant) -> Option<Samples> {
        if self.job.as_ref().is_some_and(|job| !job.is_finished()) {
            return None;
        }
        let captures = self
            .job
            .take()
            .and_then(|job| job.join().ok())
            .unwrap_or_default();
        let age_at = |age: u64, received: Instant| {
            let age = u128::from(age) + now.saturating_duration_since(received).as_millis();
            (age <= u128::from(MAX_AGE_MS)).then_some(age as u64)
        };
        let project = |capture: Capture| {
            let (mut sample, received) = capture?;
            sample["age_ms"] = json!(age_at(sample["age_ms"].as_u64()?, received)?);
            Some(sample)
        };
        Some(Samples {
            ops_mon: project(captures.ops_mon),
            sleepi: project(captures.sleepi),
            cpu_warmup: captures
                .cpu_warmup
                .and_then(|(age, received)| age_at(age, received)),
        })
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(job) = self.job.take() {
            let _ = job.join();
        }
    }
}

#[derive(Deserialize)]
struct OpsSample {
    version: u32,
    age_ms: u64,
    #[serde(default)]
    warming_up: bool,
    cpu_percent: Option<f64>,
    memory_available_bytes: Option<u64>,
    #[serde(default)]
    unavailable: Vec<String>,
    #[serde(default)]
    disabled: Vec<String>,
}

#[derive(Default)]
struct OpsProjection {
    provider: Option<Value>,
    cpu_warmup: Option<u64>,
}

fn project_ops_mon(bytes: &[u8]) -> Option<OpsProjection> {
    let sample = serde_json::from_slice::<OpsSample>(bytes).ok()?;
    if sample.version != 1 || sample.age_ms > MAX_AGE_MS {
        return None;
    }
    let available = |field: &str| {
        !sample
            .unavailable
            .iter()
            .chain(&sample.disabled)
            .any(|name| name == field)
    };
    let mut provider = Map::new();
    if let Some(cpu) = sample.cpu_percent.filter(|cpu| (0. ..=100.).contains(cpu))
        && !sample.warming_up
        && available("cpu_percent")
    {
        provider.insert("cpu_percent".into(), json!(cpu));
    }
    if let Some(memory) = sample
        .memory_available_bytes
        .filter(|value| *value <= MAX_SAFE_INTEGER)
        && available("memory_available_bytes")
    {
        provider.insert("memory_available_bytes".into(), json!(memory));
    }
    let provider = (!provider.is_empty()).then(|| {
        provider.insert("age_ms".into(), json!(sample.age_ms));
        Value::Object(provider)
    });
    Some(OpsProjection {
        provider,
        cpu_warmup: sample.warming_up.then_some(sample.age_ms),
    })
}

fn sample_ops_mon(cancel: &AtomicBool) -> Option<OpsProjection> {
    let executable = env::current_exe().ok()?.with_file_name("ops-mon");
    let executable = if executable.is_file() {
        executable
    } else {
        PathBuf::from(env::var_os("HOME")?).join(".local/bin/ops-mon")
    };
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut child = Command::new(executable)
        .arg("--sample")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take().expect("configured child stdout");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    let mut eof = false;
    let result = (|| {
        nonblocking(stdout.as_raw_fd()).ok()?;
        while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
            if !eof {
                match stdout.read(&mut chunk) {
                    Ok(0) => eof = true,
                    Ok(count) => {
                        bytes.extend_from_slice(&chunk[..count]);
                        if bytes.len() > MAX_BYTES {
                            return None;
                        }
                        continue;
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(_) => return None,
                }
            }
            if eof && let Some(status) = child.try_wait().ok()? {
                return status.success().then(|| project_ops_mon(&bytes)).flatten();
            }
            thread::sleep(CHECK_INTERVAL);
        }
        None
    })();
    // A running or unreaped child can remain after timeout, overflow or cancellation.
    if !child.try_wait().is_ok_and(|status| status.is_some()) {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SleepiResponse {
    ok: bool,
    document: SleepiDocument,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SleepiDocument {
    version: u32,
    providers: SleepiProviders,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SleepiProviders {
    sleepi: Option<SleepiSample>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SleepiSample {
    age_ms: u64,
    awake: u64,
    asleep: u64,
}

fn project_sleepi(bytes: &[u8]) -> Option<Value> {
    let response = serde_json::from_slice::<SleepiResponse>(bytes).ok()?;
    let sample = response.document.providers.sleepi?;
    (response.ok
        && response.document.version == 1
        && sample.age_ms <= MAX_AGE_MS
        && sample.awake <= 1_000_000
        && sample.asleep <= 1_000_000)
        .then(|| json!({"age_ms": sample.age_ms, "awake": sample.awake, "asleep": sample.asleep}))
}

fn sample_sleepi(cancel: &AtomicBool) -> Option<Value> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    if !runtime.is_absolute() || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let directory = runtime.join(format!("sleepi-{}", owner()));
    check_dir(&directory).ok()?;
    let path = directory.join("mesh-summary.sock");
    let metadata = fs::symlink_metadata(&path).ok()?;
    // Sleepi relies on its private containing directory and the caller's umask.
    if !metadata.file_type().is_socket() || metadata.uid() != owner() {
        return None;
    }
    let mut stream = connect(&path).ok()?;
    if !same_user(&stream) {
        return None;
    }
    stream.write_all(b"{\"op\":\"summary\"}\n").ok()?;
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    while !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(count) => {
                let bytes_read = &chunk[..count];
                let newline = bytes_read.iter().position(|byte| *byte == b'\n');
                bytes.extend_from_slice(&bytes_read[..newline.unwrap_or(count)]);
                if bytes.len() >= MAX_BYTES {
                    return None;
                }
                if newline.is_some() {
                    return project_sleepi(&bytes);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(CHECK_INTERVAL);
            }
            Err(_) => return None,
        }
    }
    None
}

fn nonblocking(fd: libc::c_int) -> io::Result<()> {
    // SAFETY: callers supply live descriptors owned by the current thread.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn connect(path: &Path) -> io::Result<UnixStream> {
    // SAFETY: a zeroed address can be initialized as a filesystem Unix address.
    let mut address: libc::sockaddr_un = unsafe { mem::zeroed() };
    let path = path.as_os_str().as_bytes();
    if path.len() >= address.sun_path.len() || path.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid Sleepi socket path",
        ));
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (target, byte) in address.sun_path.iter_mut().zip(path) {
        *target = *byte as libc::c_char;
    }
    let size = (mem::offset_of!(libc::sockaddr_un, sun_path) + path.len() + 1) as libc::socklen_t;
    #[cfg(target_os = "macos")]
    {
        address.sun_len = size as u8;
    }
    // SAFETY: socket returns a newly owned descriptor or -1.
    let raw = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor is valid and exclusively owned.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    if unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    nonblocking(raw)?;
    // SAFETY: address is initialized and lives through the call.
    if unsafe { libc::connect(raw, (&address as *const libc::sockaddr_un).cast(), size) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ops_mon_projects_only_available_versioned_fields() {
        let raw = br#"{"version":1,"age_ms":14,"cpu_percent":0,"memory_available_bytes":0,"memory_total_bytes":100,"host":"private"}"#;
        assert_eq!(
            project_ops_mon(raw).unwrap().provider,
            Some(json!({"age_ms":14,"cpu_percent":0.0,"memory_available_bytes":0}))
        );
        let raw = br#"{"version":1,"age_ms":14,"cpu_percent":0,"warming_up":true,"memory_available_bytes":0,"unavailable":["memory_available_bytes"]}"#;
        let projected = project_ops_mon(raw).unwrap();
        assert_eq!(projected.provider, None);
        assert_eq!(projected.cpu_warmup, Some(14));
        let raw = br#"{"version":1,"age_ms":14,"cpu_percent":0,"cpu_percent":1}"#;
        assert!(project_ops_mon(raw).is_none());
    }

    #[test]
    fn sleepi_preserves_zero_and_rejects_private_or_unversioned_records() {
        let raw = br#"{"ok":true,"document":{"version":1,"providers":{"sleepi":{"age_ms":0,"awake":0,"asleep":1}}}}"#;
        assert_eq!(
            project_sleepi(raw),
            Some(json!({"age_ms":0,"awake":0,"asleep":1}))
        );
        for bad in [
            br#"{"ok":true,"document":{"version":1,"providers":{}}}"#.as_slice(),
            br#"{"ok":true,"document":{"version":2,"providers":{"sleepi":{"age_ms":0,"awake":0,"asleep":1}}}}"#,
            br#"{"ok":true,"document":{"version":1,"providers":{"sleepi":{"age_ms":0,"awake":0,"asleep":1,"service":"private"}}}}"#,
        ] {
            assert_eq!(project_sleepi(bad), None);
        }
    }
}
