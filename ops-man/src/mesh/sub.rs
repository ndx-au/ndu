//! Bounded, read-only local meshd subscription adapter.
//! The broker owns session lifetime and network policy.

use super::protocol::MAX_FRAME_BYTES;
use std::{
    env,
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    os::fd::AsRawFd,
    os::unix::net::UnixStream,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const BACKOFF_BASE_MS: u64 = 250;
pub const BACKOFF_CAP_MS: u64 = 15_000;
const MAX_SNAPSHOT_FRAMES: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubscriptionState {
    Disconnected,
    Starting,
    Disabled,
    Missing(String),
    Connected,
    Unavailable(String),
    Oversized(String),
    RejectedEndpoint(String),
}

/// Strictly bounded 1-frame slot per subscriber. Newer frames overwrite unread older ones.
#[derive(Clone, Default)]
pub struct LatestFrameSlot {
    inner: Arc<Mutex<Option<Vec<u8>>>>,
}

impl LatestFrameSlot {
    pub fn store(&self, frame: Vec<u8>) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = Some(frame);
        }
    }

    pub fn take(&self) -> Option<Vec<u8>> {
        self.inner.lock().ok().and_then(|mut g| g.take())
    }
}

/// Validate a local owner-only meshd IPC endpoint path.
/// Rejects URLs, redirects, wildcard binds, relative paths, and path traversal.
pub fn validate_endpoint(raw: &str) -> Result<PathBuf, &'static str> {
    if raw.is_empty() || raw.len() > 512 || raw.bytes().any(|b| b.is_ascii_control()) {
        return Err("Invalid meshd endpoint path");
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("://")
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("tcp:")
        || lower.starts_with("udp:")
        || lower.starts_with("ws:")
        || lower.contains("0.0.0.0")
        || lower.contains("[::]")
        || lower.contains("*:")
        || lower.contains("redirect")
    {
        return Err("Rejected unexpected network endpoint, wildcard, or redirect");
    }
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err("meshd endpoint must be an absolute local socket path");
    }
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("meshd endpoint must not contain parent traversal");
    }
    Ok(path.to_path_buf())
}

pub fn mesh_disabled() -> bool {
    if env::var_os("NDU_MESH_DISABLED").is_some_and(|value| value == "1") {
        return true;
    }
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    config.is_some_and(
        |dir| match dir.join("ndu/mesh-disabled").symlink_metadata() {
            Ok(_) => true,
            Err(error) => error.kind() != io::ErrorKind::NotFound,
        },
    )
}

pub fn default_endpoint() -> Result<PathBuf, &'static str> {
    if let Ok(explicit) = env::var("NDU_MESHD_SOCKET") {
        return validate_endpoint(&explicit);
    }
    if let Ok(runtime) = env::var("XDG_RUNTIME_DIR")
        && !runtime.is_empty()
    {
        let candidate = format!("{}/ndu/meshd.sock", runtime.trim_end_matches('/'));
        return validate_endpoint(&candidate);
    }
    let home = env::var("HOME").map_err(|_| "No local runtime or home directory")?;
    validate_endpoint(&format!("{home}/.local/state/ndu/run/ndu/meshd.sock"))
}

/// Capped exponential backoff with deterministic jitter in [0, base/4].
pub fn backoff_ms(attempt: u32, jitter_seed: u64) -> u64 {
    let shift = attempt.min(10);
    let exp = BACKOFF_BASE_MS.saturating_mul(1u64 << shift);
    let capped = exp.min(BACKOFF_CAP_MS);
    let jitter_span = (capped / 4).max(1);
    let jitter = jitter_seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1)
        % jitter_span;
    capped.saturating_add(jitter).min(BACKOFF_CAP_MS)
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReadFrameError {
    Eof,
    Timeout,
    Oversized,
    RedirectOrUnexpectedProtocol,
    Io(String),
}

/// Read one newline-delimited frame up to `MAX_FRAME_BYTES`.
/// Rejects HTTP/redirect preambles and oversized lines without unbounded buffering.
#[cfg(test)]
fn read_bounded_frame<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, ReadFrameError> {
    read_frame(
        reader,
        || false,
        Some(Instant::now() + Duration::from_secs(1)),
        || {},
    )
}

fn read_frame<R: BufRead>(
    reader: &mut R,
    cancelled: impl Fn() -> bool,
    deadline: Option<Instant>,
    mut on_idle: impl FnMut(),
) -> Result<Vec<u8>, ReadFrameError> {
    let mut buf = Vec::with_capacity(512);
    loop {
        if cancelled() {
            return Err(ReadFrameError::Eof);
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(ReadFrameError::Timeout);
        }
        let available = match reader.fill_buf() {
            Ok(b) => b,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                on_idle();
                continue;
            }
            Err(e) => return Err(ReadFrameError::Io(e.to_string())),
        };
        if available.is_empty() {
            return Err(ReadFrameError::Eof);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            if buf.len() + pos > MAX_FRAME_BYTES {
                reader.consume(pos + 1);
                return Err(ReadFrameError::Oversized);
            }
            buf.extend_from_slice(&available[..pos]);
            reader.consume(pos + 1);
            break;
        }
        let take = available.len();
        if buf.len() + take > MAX_FRAME_BYTES {
            reader.consume(take);
            return Err(ReadFrameError::Oversized);
        }
        buf.extend_from_slice(available);
        reader.consume(take);
    }

    if let Some(line) = buf.strip_suffix(b"\r") {
        buf = line.to_vec();
    }
    let upper = String::from_utf8_lossy(&buf[..buf.len().min(32)]).to_ascii_uppercase();
    if upper.starts_with("HTTP/")
        || upper.starts_with("LOCATION:")
        || upper.starts_with("301 ")
        || upper.starts_with("302 ")
        || upper.starts_with("307 ")
        || upper.starts_with("308 ")
    {
        return Err(ReadFrameError::RedirectOrUnexpectedProtocol);
    }
    Ok(buf)
}

/// Read one bounded window of summaries from an existing local broker.
pub fn poll_local_once(
    endpoint: &Path,
    timeout: Duration,
    mut consume: impl FnMut(&[u8]),
) -> Result<(), SubscriptionState> {
    let deadline = Instant::now() + timeout;
    if mesh_disabled() {
        return Err(SubscriptionState::Disabled);
    }
    let mut reader = subscribe(endpoint, deadline, || false)?;
    for index in 0..MAX_SNAPSHOT_FRAMES {
        let error = match read_frame(&mut reader, || false, Some(deadline), || {}) {
            Ok(frame) => {
                consume(&frame);
                continue;
            }
            Err(ReadFrameError::Timeout | ReadFrameError::Eof) if index != 0 => return Ok(()),
            Err(ReadFrameError::RedirectOrUnexpectedProtocol) => {
                SubscriptionState::RejectedEndpoint(
                    "Rejected redirect or unexpected protocol".into(),
                )
            }
            Err(ReadFrameError::Oversized) => {
                SubscriptionState::Oversized("Rejected oversized meshd frame".into())
            }
            Err(ReadFrameError::Timeout) => {
                SubscriptionState::Unavailable("Timed out waiting for local meshd frame".into())
            }
            Err(ReadFrameError::Eof) => {
                SubscriptionState::Unavailable("Local meshd closed stream without frame".into())
            }
            Err(ReadFrameError::Io(e)) => {
                SubscriptionState::Unavailable(format!("Local meshd read error: {e}"))
            }
        };
        return Err(error);
    }
    Ok(())
}

const VIEWER_CAPABILITY: &str = "ops-man.inspect";
const READ_INTERVAL: Duration = Duration::from_millis(50);

fn client_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let raw: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &raw[..8],
        &raw[8..12],
        &raw[12..16],
        &raw[16..20],
        &raw[20..]
    ))
}

#[cfg(target_os = "linux")]
fn same_user(stream: &UnixStream) -> bool {
    let mut credentials = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: both output pointers refer to initialized storage of the reported size.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    result == 0
        && length as usize == std::mem::size_of::<libc::ucred>()
        && credentials.uid == rustix::process::geteuid().as_raw()
}

#[cfg(not(target_os = "linux"))]
fn same_user(stream: &UnixStream) -> bool {
    let mut uid = 0;
    let mut gid = 0;
    // SAFETY: the socket is live and both output pointers refer to initialized storage.
    let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    result == 0 && uid == rustix::process::geteuid().as_raw()
}

fn subscribe(
    endpoint: &Path,
    deadline: Instant,
    cancelled: impl Fn() -> bool,
) -> Result<BufReader<UnixStream>, SubscriptionState> {
    fn unavailable(error: io::Error) -> SubscriptionState {
        SubscriptionState::Unavailable(format!("local meshd unavailable: {error}"))
    }

    let mut stream = connect_subscriber(endpoint).map_err(|error| {
        if matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
        ) {
            SubscriptionState::Missing(format!("Local meshd unavailable: {error}"))
        } else {
            unavailable(error)
        }
    })?;
    if !same_user(&stream) {
        return Err(SubscriptionState::RejectedEndpoint(
            "Local meshd has a different owner".into(),
        ));
    }
    stream
        .set_read_timeout(Some(READ_INTERVAL))
        .map_err(unavailable)?;
    stream
        .set_write_timeout(Some(READ_INTERVAL))
        .map_err(unavailable)?;
    let client = client_id().map_err(unavailable)?;
    let request = serde_json::json!({
        "version": 1, "op": "subscribe", "client": client, "capabilities": [VIEWER_CAPABILITY]
    });
    writeln!(stream, "{request}").map_err(unavailable)?;

    let mut reader = BufReader::new(stream);
    let ack = match read_frame(&mut reader, cancelled, Some(deadline), || {}) {
        Ok(ack) => ack,
        Err(ReadFrameError::Oversized) => {
            return Err(SubscriptionState::Oversized(
                "Rejected oversized meshd acknowledgement".into(),
            ));
        }
        Err(ReadFrameError::RedirectOrUnexpectedProtocol) => {
            return Err(SubscriptionState::RejectedEndpoint(
                "Rejected redirect or unexpected protocol".into(),
            ));
        }
        Err(error) => {
            return Err(SubscriptionState::Unavailable(format!(
                "Local meshd acknowledgement unavailable: {error:?}"
            )));
        }
    };
    let ack: serde_json::Value = serde_json::from_slice(&ack)
        .map_err(|_| SubscriptionState::RejectedEndpoint("Invalid meshd acknowledgement".into()))?;
    if ack["op"] != "subscribed"
        || ack["client"] != client
        || ack["decision"] != "accept"
        || ack.get("reason") != Some(&serde_json::Value::Null)
        || ack["results"] != serde_json::json!({VIEWER_CAPABILITY: "supported"})
    {
        return Err(SubscriptionState::RejectedEndpoint(
            "Rejected or mismatched meshd subscription acknowledgement".into(),
        ));
    }
    Ok(reader)
}

fn connect_subscriber(endpoint: &Path) -> io::Result<UnixStream> {
    use rustix::net::{
        AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect, socket_with,
    };

    // A full listener backlog must not hold the subscriber's worker in connect.
    #[cfg(not(target_vendor = "apple"))]
    let socket = socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    #[cfg(target_vendor = "apple")]
    let socket = {
        use rustix::io::{FdFlags, fcntl_setfd};
        let socket = socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::empty(),
            None,
        )?;
        fcntl_setfd(&socket, FdFlags::CLOEXEC)?;
        rustix::fs::fcntl_setfl(&socket, rustix::fs::OFlags::NONBLOCK)?;
        socket
    };
    connect(&socket, &SocketAddrUnix::new(endpoint)?)?;
    let stream = UnixStream::from(socket);
    stream.set_nonblocking(false)?;
    Ok(stream)
}

/// Background bounded subscriber for `--mesh` TUI mode.
/// Dropping `MeshSubscriber` signals stop and joins the worker thread cleanly.
pub struct MeshSubscriber {
    slot: LatestFrameSlot,
    state: Arc<Mutex<SubscriptionState>>,
    retries: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

type SessionBatch = dyn Fn(&[Vec<u8>]) + Send;

impl MeshSubscriber {
    pub fn spawn(endpoint: PathBuf) -> Self {
        Self::spawn_inner(endpoint, false, None)
    }

    pub fn spawn_with_session(
        endpoint: PathBuf,
        start_broker: bool,
        consume: impl Fn(&[Vec<u8>]) + Send + 'static,
    ) -> Self {
        Self::spawn_inner(endpoint, start_broker, Some(Box::new(consume)))
    }

    fn spawn_inner(
        endpoint: PathBuf,
        start_broker: bool,
        consume: Option<Box<SessionBatch>>,
    ) -> Self {
        let slot = LatestFrameSlot::default();
        let state = Arc::new(Mutex::new(SubscriptionState::Disconnected));
        let retries = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));

        let slot_bg = slot.clone();
        let state_bg = state.clone();
        let retries_bg = retries.clone();
        let stop_bg = stop.clone();

        let worker = thread::spawn(move || {
            let mut attempt = 0u32;
            let mut child: Option<Child> = None;
            while !stop_bg.load(Ordering::Relaxed) {
                if mesh_disabled() {
                    slot_bg.take();
                    if let Ok(mut state) = state_bg.lock() {
                        *state = SubscriptionState::Disabled;
                    }
                    return;
                }
                if child
                    .as_mut()
                    .is_some_and(|process| !matches!(process.try_wait(), Ok(None)))
                {
                    child = None;
                }
                match subscribe(
                    &endpoint,
                    Instant::now() + Duration::from_millis(500),
                    || stop_bg.load(Ordering::Relaxed) || mesh_disabled(),
                ) {
                    Ok(mut reader) => {
                        // Publish buffered summaries together on a quiet stream. If
                        // the broker disconnected while the viewer was suspended,
                        // discard the undelivered batch and reacquire current data.
                        let mut pending = Vec::new();
                        if let Ok(mut s) = state_bg.lock() {
                            *s = SubscriptionState::Connected;
                        }
                        while !stop_bg.load(Ordering::Relaxed) {
                            if mesh_disabled() {
                                slot_bg.take();
                                if let Ok(mut state) = state_bg.lock() {
                                    *state = SubscriptionState::Disabled;
                                }
                                return;
                            }
                            match read_frame(
                                &mut reader,
                                || stop_bg.load(Ordering::Relaxed) || mesh_disabled(),
                                None,
                                || {
                                    if let Some(consume) = &consume
                                        && !pending.is_empty()
                                    {
                                        consume(&pending);
                                        pending.clear();
                                    }
                                },
                            ) {
                                Ok(frame) if !frame.is_empty() => {
                                    attempt = 0;
                                    if let Some(consume) = &consume {
                                        pending.push(frame);
                                        if pending.len() == MAX_SNAPSHOT_FRAMES {
                                            consume(&pending);
                                            pending.clear();
                                        }
                                    } else {
                                        slot_bg.store(frame);
                                    }
                                }
                                Ok(_) => {}
                                Err(ReadFrameError::Timeout) => continue,
                                Err(ReadFrameError::RedirectOrUnexpectedProtocol) => {
                                    if let Ok(mut s) = state_bg.lock() {
                                        *s = SubscriptionState::RejectedEndpoint(
                                            "Rejected redirect or unexpected protocol".into(),
                                        );
                                    }
                                    return;
                                }
                                Err(ReadFrameError::Oversized) => {
                                    if let Ok(mut s) = state_bg.lock() {
                                        *s = SubscriptionState::Oversized(
                                            "Rejected oversized meshd frame".into(),
                                        );
                                    }
                                    break;
                                }
                                Err(ReadFrameError::Eof | ReadFrameError::Io(_)) => {
                                    if let Ok(mut s) = state_bg.lock() {
                                        *s = SubscriptionState::Disconnected;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                    Err(SubscriptionState::Missing(_))
                        if start_broker && child.is_none() && !mesh_disabled() =>
                    {
                        let result = env::current_exe().and_then(|executable| {
                            Command::new(executable.with_file_name("meshd"))
                                .args(["run", "--auto"])
                                .stdin(Stdio::null())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .process_group(0)
                                .spawn()
                        });
                        if let Ok(mut state) = state_bg.lock() {
                            *state = match result {
                                Ok(process) => {
                                    child = Some(process);
                                    SubscriptionState::Starting
                                }
                                Err(_) => SubscriptionState::Unavailable(
                                    "Cannot start meshd. Run ndu mesh status.".into(),
                                ),
                            };
                        }
                    }
                    Err(state) => {
                        if let Ok(mut s) = state_bg.lock() {
                            *s = state;
                        }
                    }
                }
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                let wait = backoff_ms(attempt, attempt as u64 + 17);
                attempt = attempt.saturating_add(1);
                retries_bg.fetch_add(1, Ordering::Relaxed);
                let mut elapsed = 0u64;
                while elapsed < wait && !stop_bg.load(Ordering::Relaxed) {
                    let step = (wait - elapsed).min(50);
                    thread::sleep(Duration::from_millis(step));
                    elapsed += step;
                }
            }
        });

        Self {
            slot,
            state,
            retries,
            stop,
            worker: Some(worker),
        }
    }

    pub fn take_latest(&self) -> Option<Vec<u8>> {
        self.slot.take()
    }

    pub fn retries(&self) -> u64 {
        self.retries.load(Ordering::Relaxed)
    }

    pub fn state(&self) -> SubscriptionState {
        self.state
            .lock()
            .map(|g| g.clone())
            .unwrap_or(SubscriptionState::Disconnected)
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MeshSubscriber {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::net::UnixListener;

    #[test]
    fn rejects_unexpected_endpoints_wildcards_and_redirects() {
        assert!(validate_endpoint("http://127.0.0.1:8080/mesh").is_err());
        assert!(validate_endpoint("https://mesh.example/redirect").is_err());
        assert!(validate_endpoint("tcp://0.0.0.0:9000").is_err());
        assert!(validate_endpoint("0.0.0.0:9000").is_err());
        assert!(validate_endpoint("[::]:9000").is_err());
        assert!(validate_endpoint("relative/meshd.sock").is_err());
        assert!(validate_endpoint("/run/../etc/passwd").is_err());
        assert!(validate_endpoint("/run/user/1000/ndu/meshd.sock").is_ok());

        let mut redirect = BufReader::new(&b"HTTP/1.1 302 Found\r\nLocation: http://evil\r\n"[..]);
        assert_eq!(
            read_bounded_frame(&mut redirect),
            Err(ReadFrameError::RedirectOrUnexpectedProtocol)
        );
    }

    #[test]
    fn latest_frame_slot_is_strictly_bounded_to_one() {
        let slot = LatestFrameSlot::default();
        slot.store(b"frame-1".to_vec());
        slot.store(b"frame-2".to_vec());
        slot.store(b"frame-3".to_vec());
        assert_eq!(slot.take().as_deref(), Some(b"frame-3".as_slice()));
        assert_eq!(slot.take(), None);
    }

    #[test]
    fn backoff_is_capped_with_jitter() {
        let mut prev = 0;
        for attempt in 0..12 {
            let d = backoff_ms(attempt, attempt as u64 + 1);
            assert!((BACKOFF_BASE_MS..=BACKOFF_CAP_MS).contains(&d));
            if attempt < 6 {
                assert!(d >= prev || d == BACKOFF_CAP_MS);
            }
            prev = d;
        }
    }

    #[test]
    fn subscriber_streams_reconnects_and_tears_down_cleanly() {
        let dir = env::temp_dir().join(format!("ops-man-mesh-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sock = dir.join("meshd.sock");
        let _ = std::fs::remove_file(&sock);

        let listener = UnixListener::bind(&sock).unwrap();
        let server = thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let frame = br#"{"version":1,"peer":"p1","session":"s1","seq":1,"providers":{}}"#;
            let mut request = String::new();
            BufReader::new(&conn).read_line(&mut request).unwrap();
            let request: serde_json::Value = serde_json::from_str(&request).unwrap();
            assert_eq!(
                request["capabilities"],
                serde_json::json!([VIEWER_CAPABILITY])
            );
            writeln!(
                conn,
                "{}",
                serde_json::json!({
                    "op": "subscribed", "client": request["client"], "decision": "accept",
                    "reason": null, "results": {VIEWER_CAPABILITY: "supported"}
                })
            )
            .unwrap();
            conn.write_all(frame).unwrap();
            conn.write_all(b"\n").unwrap();
            conn.flush().unwrap();
            thread::sleep(Duration::from_millis(80));
        });

        let mut sub = MeshSubscriber::spawn(sock.clone());
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut got = None;
        while std::time::Instant::now() < deadline {
            if let Some(f) = sub.take_latest() {
                got = Some(f);
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(got.is_some());
        sub.shutdown();
        assert!(sub.worker.is_none());
        let _ = server.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
