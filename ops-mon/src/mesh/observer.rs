//! Read-only client for NDU Mesh v1's owner-scoped observer socket.
use super::{
    MeshAvailability, MeshPeer, SAMPLE_INTERVAL, STALE_AFTER_MISSED, SummaryFrame, Transport,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::process::CommandExt,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, FileTypeExt, MetadataExt},
            net::UnixStream,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const CAPABILITY: &str = "ops-mon.sample";
const MAX_FRAME: usize = 16_384;
const MAX_PEERS: usize = 128;
const MAX_JSON_INTEGER: u64 = (1 << 53) - 1;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);
const STREAM_TIMEOUT: Duration = SAMPLE_INTERVAL.saturating_mul(STALE_AFTER_MISSED);

#[derive(Default)]
struct Feed {
    subscribed: bool,
    frames: BTreeMap<String, Seen>,
}

struct Seen {
    frame: SummaryFrame,
    received: Instant,
    recovered: bool,
}

pub(super) struct Observer {
    feed: Arc<Mutex<Feed>>,
    worker: Option<JoinHandle<()>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn socket_path() -> Option<PathBuf> {
    let runtime = if let Some(path) = std::env::var_os("XDG_RUNTIME_DIR").filter(|p| !p.is_empty())
    {
        PathBuf::from(path)
    } else {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        if !home.is_absolute() {
            return None;
        }
        let path = home.join(".local/state/ndu/run");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&path)
            .ok()?;
        path
    };
    verify_owner_dir(&runtime).ok()?;
    Some(runtime.join("ndu/meshd.sock"))
}

fn start_broker(path: &Path) -> Option<Child> {
    let sibling = std::env::current_exe().ok()?.with_file_name("meshd");
    let runtime = path.parent()?.parent()?;
    Command::new(sibling)
        .args(["run", "--auto"])
        .env("XDG_RUNTIME_DIR", runtime)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()
}

impl Observer {
    pub(super) fn start(path: PathBuf) -> io::Result<Self> {
        let feed = Arc::new(Mutex::new(Feed::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let client = client_id()?;
        let worker_feed = feed.clone();
        let worker_stop = stop.clone();
        let worker = thread::Builder::new()
            .name("mesh-observer".into())
            .spawn(move || {
                let mut retry = Duration::from_millis(250);
                let mut broker = None::<Child>;
                let mut next_launch = Instant::now();
                while !worker_stop.load(Ordering::Relaxed)
                    && super::enabled(
                        false,
                        None,
                        std::env::var_os("NDU_MESH_DISABLED").as_deref(),
                        super::config_root().as_deref(),
                    )
                {
                    if let Some(child) = &mut broker
                        && !matches!(child.try_wait(), Ok(None))
                    {
                        broker = None;
                    }
                    let began = Instant::now();
                    let outcome = subscribe(&path, &client, &worker_stop, &worker_feed);
                    if matches!(outcome, Err(error) if matches!(error.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused))
                        && broker.is_none()
                        && Instant::now() >= next_launch
                        && !worker_stop.load(Ordering::Relaxed)
                        && super::enabled(
                            false,
                            None,
                            std::env::var_os("NDU_MESH_DISABLED").as_deref(),
                            super::config_root().as_deref(),
                        )
                    {
                        broker = start_broker(&path);
                        next_launch = Instant::now() + Duration::from_secs(5);
                    }
                    worker_feed.lock().unwrap().subscribed = false;
                    if began.elapsed() >= SAMPLE_INTERVAL {
                        retry = Duration::from_millis(250);
                    }
                    thread::park_timeout(retry);
                    retry = (retry * 2).min(Duration::from_secs(2));
                }
            })?;
        Ok(Self {
            feed,
            worker: Some(worker),
            stop,
        })
    }

    pub(super) fn snapshot(&self) -> (MeshAvailability, Vec<MeshPeer>) {
        let mut feed = self.feed.lock().unwrap();
        let expiry = SAMPLE_INTERVAL * super::EXPIRE_AFTER_MISSED;
        feed.frames
            .retain(|_, seen| seen.received.elapsed() < expiry);
        let peers = feed
            .frames
            .values()
            .map(
                |Seen {
                     frame,
                     received,
                     recovered,
                 }| MeshPeer {
                    installation_id: frame.peer.clone(),
                    label: format!("mesh {}", &frame.peer[..8]),
                    transport: Transport::Local,
                    preferred: true,
                    conflict: false,
                    spoofed: false,
                    summary: Some(frame.clone()),
                    last_frame_age: Duration::from_secs(received.elapsed().as_secs()),
                    recovered: *recovered,
                },
            )
            .collect();
        let status = if feed.subscribed {
            MeshAvailability::Active {
                scenario: "live meshd".into(),
            }
        } else {
            MeshAvailability::Unavailable {
                reason: "meshd observer disconnected".into(),
            }
        };
        (status, peers)
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn client_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    bytes[6] = (bytes[6] & 15) | 0x40;
    bytes[8] = (bytes[8] & 63) | 0x80;
    let hex = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn canonical_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}

fn verify_owner_dir(path: &Path) -> io::Result<()> {
    let info = fs::symlink_metadata(path)?;
    // SAFETY: geteuid has no preconditions.
    if !path.is_absolute()
        || !info.is_dir()
        || info.uid() != unsafe { libc::geteuid() }
        || info.mode() & 0o7777 != 0o700
    {
        return Err(invalid());
    }
    Ok(())
}

fn verify_owner_path(path: &Path) -> io::Result<()> {
    let directory = path.parent().ok_or_else(invalid)?;
    let runtime = directory.parent().ok_or_else(invalid)?;
    verify_owner_dir(runtime)?;
    verify_owner_dir(directory)?;
    // SAFETY: geteuid has no preconditions.
    let owner = unsafe { libc::geteuid() };
    let info = fs::symlink_metadata(path)?;
    if !info.file_type().is_socket() || info.uid() != owner || info.mode() & 0o7777 != 0o600 {
        return Err(invalid());
    }
    Ok(())
}

fn connect(path: &Path) -> io::Result<UnixStream> {
    verify_owner_path(path)?;
    // SAFETY: zero initializes the address and its trailing path terminator.
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    let path = path.as_os_str().as_bytes();
    if path.len() >= address.sun_path.len() || path.contains(&0) {
        return Err(invalid());
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (dest, &byte) in address.sun_path.iter_mut().zip(path) {
        *dest = byte as libc::c_char;
    }
    let len =
        (std::mem::offset_of!(libc::sockaddr_un, sun_path) + path.len() + 1) as libc::socklen_t;
    #[cfg(target_os = "macos")]
    {
        address.sun_len = len as u8;
    }
    // SAFETY: socket returns a newly owned descriptor or -1.
    #[cfg(target_os = "linux")]
    let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
    #[cfg(not(target_os = "linux"))]
    let kind = libc::SOCK_STREAM;
    let socket = unsafe { libc::socket(libc::AF_UNIX, kind, 0) };
    if socket < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: socket was created above and has no other owner.
    let descriptor = unsafe { OwnedFd::from_raw_fd(socket) };
    // SAFETY: descriptor is live throughout the calls.
    #[cfg(not(target_os = "linux"))]
    if unsafe { libc::fcntl(socket, libc::F_SETFD, libc::FD_CLOEXEC) } == -1
        || unsafe { libc::fcntl(socket, libc::F_SETFL, libc::O_NONBLOCK) } == -1
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: initialized Unix address is live and has len bytes available.
    if unsafe { libc::connect(socket, (&address as *const libc::sockaddr_un).cast(), len) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(UnixStream::from(descriptor))
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid mesh observer data")
}

fn wait(fd: RawFd, events: libc::c_short, stop: &AtomicBool, until: Instant) -> io::Result<()> {
    while !stop.load(Ordering::Relaxed) {
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut pollfd = libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        // SAFETY: pollfd points to one live descriptor record.
        let ready =
            unsafe { libc::poll(&mut pollfd, 1, remaining.as_millis().clamp(1, 50) as i32) };
        if ready > 0 {
            return Ok(());
        }
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
    Err(io::ErrorKind::Interrupted.into())
}

fn read_line(
    stream: &mut BufReader<UnixStream>,
    stop: &AtomicBool,
    until: Instant,
) -> io::Result<Vec<u8>> {
    let fd = stream.get_ref().as_raw_fd();
    let mut line = Vec::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if Instant::now() >= until {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let bytes = match stream.fill_buf() {
            Ok([]) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                wait(fd, libc::POLLIN, stop, until)?;
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let end = bytes.iter().position(|&b| b == b'\n');
        let count = end.map_or(bytes.len(), |i| i + 1);
        if line.len() + count > MAX_FRAME {
            return Err(invalid());
        }
        line.extend_from_slice(&bytes[..count]);
        stream.consume(count);
        if end.is_some() {
            return Ok(line);
        }
    }
}

fn accept_ack(line: &[u8], client: &str) -> io::Result<()> {
    let ack: Value = serde_json::from_slice(line).map_err(|_| invalid())?;
    if ack["client"] != client
        || ack["op"] != "subscribed"
        || ack["decision"] != "accept"
        || ack.get("reason") != Some(&Value::Null)
        || !ack["results"].as_object().is_some_and(|results| {
            results.len() == 1
                && results
                    .get(CAPABILITY)
                    .is_some_and(|value| value == "supported")
        })
    {
        return Err(invalid());
    }
    Ok(())
}

fn parse_frame(line: &[u8]) -> io::Result<SummaryFrame> {
    let raw: Value = serde_json::from_slice(line).map_err(|_| invalid())?;
    if !raw.as_object().is_some_and(|obj| obj.len() == 5) || !raw["providers"].is_object() {
        return Err(invalid());
    }
    let frame: SummaryFrame = serde_json::from_value(raw).map_err(|_| invalid())?;
    if frame.version != 1
        || !canonical_id(&frame.peer)
        || !canonical_id(&frame.session)
        || frame.seq > MAX_JSON_INTEGER
        || frame.providers.len() > 1
    {
        return Err(invalid());
    }
    if let Some((key, provider)) = frame.providers.first_key_value() {
        let provider = provider.as_object().ok_or_else(invalid)?;
        if key != "ops-mon"
            || !provider
                .get("age_ms")
                .and_then(Value::as_u64)
                .is_some_and(|v| v <= 86_400_000)
            || provider.iter().any(|(key, value)| match key.as_str() {
                "age_ms" => false,
                "cpu_percent" => !value.as_f64().is_some_and(|v| (0.0..=100.0).contains(&v)),
                "memory_available_bytes" => !value.as_u64().is_some_and(|v| v <= MAX_JSON_INTEGER),
                _ => true,
            })
        {
            return Err(invalid());
        }
    }
    Ok(frame)
}

fn subscribe(path: &Path, client: &str, stop: &AtomicBool, feed: &Mutex<Feed>) -> io::Result<()> {
    let mut stream = connect(path)?;
    let message = format!(
        "{}\n",
        json!({
            "version": 1, "op": "subscribe", "client": client, "capabilities": [CAPABILITY],
        })
    );
    let until = Instant::now() + HANDSHAKE_TIMEOUT;
    let mut remaining = message.as_bytes();
    while !remaining.is_empty() {
        wait(stream.as_raw_fd(), libc::POLLOUT, stop, until)?;
        match stream.write(remaining) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => remaining = &remaining[count..],
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }
    let mut stream = BufReader::new(stream);
    accept_ack(&read_line(&mut stream, stop, until)?, client)?;
    feed.lock().unwrap().subscribed = true;
    let connected_at = Instant::now();
    // The daemon emits its own identity frame first on each local subscription.
    // Use the current stream's identity so restarting the broker cannot duplicate local.
    let mut local_peer = None;
    loop {
        let frame = parse_frame(&read_line(
            &mut stream,
            stop,
            Instant::now() + STREAM_TIMEOUT,
        )?)?;
        let mut feed = feed.lock().unwrap();
        if local_peer.is_none() {
            feed.frames.remove(&frame.peer);
            local_peer = Some(frame.peer.clone());
        }
        if local_peer.as_deref() == Some(&frame.peer) {
            continue;
        }
        let recovered = if let Some(old) = feed.frames.get(&frame.peer) {
            if old.frame.session == frame.session && old.frame.seq >= frame.seq {
                continue;
            }
            old.received < connected_at
                || old.received.elapsed().saturating_add(Duration::from_millis(
                    old.frame.ops_mon().age_ms.unwrap_or(0),
                )) >= STREAM_TIMEOUT
                || !old.frame.ops_mon().present
        } else {
            if feed.frames.len() >= MAX_PEERS {
                continue;
            }
            false
        };
        feed.frames.insert(
            frame.peer.clone(),
            Seen {
                frame,
                received: Instant::now(),
                recovered,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "12345678-9abc-4def-8123-123456789abc";

    fn ack() -> String {
        format!(
            "{}\n",
            json!({
                "client": ID, "op": "subscribed", "decision": "accept", "reason": null,
                "results": { CAPABILITY: "supported" },
            })
        )
    }

    fn frame() -> String {
        format!(
            "{}\n",
            json!({
                "version": 1, "peer": ID, "session": ID, "seq": 2,
                "providers": { "ops-mon": { "age_ms": 2499, "cpu_percent": 72.5 } },
            })
        )
    }

    #[test]
    fn fragmented_ack_and_coalesced_summary() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        let worker = thread::spawn(move || {
            let ack = ack();
            let (first, rest) = ack.split_at(15);
            server.write_all(first.as_bytes()).unwrap();
            thread::sleep(Duration::from_millis(10));
            server
                .write_all(format!("{rest}{}", frame()).as_bytes())
                .unwrap();
        });
        let mut reader = BufReader::new(client);
        let stop = AtomicBool::new(false);
        let deadline = Instant::now() + Duration::from_secs(1);
        accept_ack(&read_line(&mut reader, &stop, deadline).unwrap(), ID).unwrap();
        let frame = parse_frame(&read_line(&mut reader, &stop, deadline).unwrap()).unwrap();
        assert_eq!(frame.ops_mon().age_ms, Some(2499));
        assert_eq!(frame.ops_mon().cpu_percent, Some(72.5));
        assert_eq!(frame.ops_mon().memory_available_bytes, None);
        assert_eq!(
            read_line(&mut reader, &stop, deadline).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof,
        );
        worker.join().unwrap();
    }

    #[test]
    fn rejects_mismatched_or_refused_ack_and_invalid_summary() {
        assert!(accept_ack(ack().as_bytes(), "wrong client").is_err());
        assert!(accept_ack(ack().replace("supported", "unsupported").as_bytes(), ID).is_err());
        assert!(accept_ack(frame().as_bytes(), ID).is_err());
        assert!(parse_frame(frame().replace("72.5", "101.0").as_bytes()).is_err());
        assert!(parse_frame(frame().replace("2499", "null").as_bytes()).is_err());
        assert!(parse_frame(frame().replace("age_ms", "private").as_bytes()).is_err());
    }

    #[test]
    fn bounds_data_and_wait_time() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        let mut reader = BufReader::new(client);
        let stop = AtomicBool::new(false);
        let deadline = Instant::now() + Duration::from_millis(40);
        assert_eq!(
            read_line(&mut reader, &stop, deadline).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        let writer = thread::spawn(move || server.write_all(&vec![b'x'; MAX_FRAME + 1]).unwrap());
        let deadline = Instant::now() + Duration::from_secs(1);
        assert_eq!(
            read_line(&mut reader, &stop, deadline).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        writer.join().unwrap();
    }
}
