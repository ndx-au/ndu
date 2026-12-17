use super::ingress::Ingress;
use super::lan;
use super::management;
use super::network::{Network, Selection};
use super::sampler::{PROVIDERS, Sampler, Snapshot, encode_frame};
use ndx_dev_utils::mesh::decode_subscription;
use serde_json::Value;
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const FRAME_BYTES: usize = 16_384;
const MAX_CLIENTS: usize = 32;
const MAX_MANAGEMENT: usize = 4;
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);

fn runtime_path() -> io::Result<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state/ndu/run"))
        })
        .ok_or_else(|| io::Error::other("No user runtime directory"))?;
    if !runtime.is_absolute() {
        return Err(io::Error::other("XDG_RUNTIME_DIR must be absolute"));
    }
    Ok(runtime)
}

pub fn directory() -> io::Result<PathBuf> {
    let runtime = runtime_path()?;
    check_dir(&runtime)?;
    Ok(runtime.join("ndu"))
}

pub fn owner() -> libc::uid_t {
    // SAFETY: getuid-style query with no preconditions.
    unsafe { libc::geteuid() }
}

pub(super) fn check_dir(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.uid() != owner() || metadata.mode() & 0o7777 != 0o700 {
        return Err(io::Error::other(
            "runtime directories must be owned by the current user with mode 0700",
        ));
    }
    Ok(())
}

pub(super) struct Endpoint {
    pub(super) path: PathBuf,
    pub(super) identity: (u64, u64),
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if let Ok(metadata) = fs::symlink_metadata(&self.path)
            && metadata.file_type().is_socket()
            && (metadata.dev(), metadata.ino()) == self.identity
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct Instance {
    listener: UnixListener,
    control: UnixListener,
    _endpoint: Endpoint,
    _control_endpoint: Endpoint,
    _lock: File,
}

impl Instance {
    fn bind() -> io::Result<Self> {
        let directory = directory()?;
        match DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error),
        }
        check_dir(&directory)?;

        // Keep the lock inode for future runs. Removing a locked file allows a
        // competing process to acquire a different inode for the same path.
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(directory.join("meshd.lock"))?;
        let metadata = lock.metadata()?;
        if !metadata.is_file()
            || metadata.uid() != owner()
            || metadata.mode() & 0o7777 != 0o600
            || metadata.nlink() != 1
        {
            return Err(io::Error::other("unsafe meshd lock file"));
        }
        // SAFETY: lock owns a live file descriptor for the duration of flock.
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == -1 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::WouldBlock {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "meshd is already running",
                ));
            }
            return Err(error);
        }

        let (listener, endpoint) = bind_socket(directory.join("meshd.sock"))?;
        let (control, control_endpoint) = bind_socket(directory.join("meshd-control.sock"))?;
        Ok(Self {
            listener,
            control,
            _endpoint: endpoint,
            _control_endpoint: control_endpoint,
            _lock: lock,
        })
    }
}

pub(super) fn bind_socket(path: PathBuf) -> io::Result<(UnixListener, Endpoint)> {
    if let Some(metadata) = socket_metadata(&path)? {
        if !socket_is_abandoned(&path)? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "meshd socket is in use",
            ));
        }
        let current = socket_metadata(&path)?;
        if !current.is_some_and(|current| {
            (current.dev(), current.ino()) == (metadata.dev(), metadata.ino())
        }) {
            return Err(io::Error::other("meshd socket changed during recovery"));
        }
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    let metadata = fs::symlink_metadata(&path)?;
    let endpoint = Endpoint {
        path,
        identity: (metadata.dev(), metadata.ino()),
    };
    fs::set_permissions(&endpoint.path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok((listener, endpoint))
}

fn socket_metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.file_type().is_socket()
                && metadata.uid() == owner()
                && metadata.mode() & 0o7777 == 0o600 =>
        {
            Ok(Some(metadata))
        }
        Ok(_) => Err(io::Error::other("unsafe meshd socket path")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn socket_is_abandoned(path: &Path) -> io::Result<bool> {
    // SAFETY: zero is a valid initial state for sockaddr_un.
    let mut address: libc::sockaddr_un = unsafe { mem::zeroed() };
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() >= address.sun_path.len() || bytes.contains(&0) {
        return Err(io::Error::other("meshd socket path is too long or invalid"));
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (target, byte) in address.sun_path.iter_mut().zip(bytes) {
        *target = *byte as libc::c_char;
    }
    let size = (mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1) as libc::socklen_t;
    #[cfg(target_os = "macos")]
    {
        address.sun_len = size as u8;
    }
    // SAFETY: socket returns a new descriptor or -1. OwnedFd closes it once.
    let raw = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: the descriptor is live; fcntl is only changing its flags.
    if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the initialized address has at least size bytes and is alive over connect.
    let result = unsafe {
        libc::connect(
            socket.as_raw_fd(),
            (&address as *const libc::sockaddr_un).cast(),
            size,
        )
    };
    if result == 0 {
        return Ok(false);
    }
    let error = io::Error::last_os_error();
    match error.kind() {
        io::ErrorKind::ConnectionRefused => Ok(true),
        io::ErrorKind::WouldBlock => Ok(false),
        _ if error.raw_os_error() == Some(libc::EINPROGRESS) => Ok(false),
        _ => Err(error),
    }
}

pub fn same_user(stream: &UnixStream) -> bool {
    has_peer_owner(stream, owner())
}

#[cfg(target_os = "linux")]
fn has_peer_owner(stream: &UnixStream, expected: libc::uid_t) -> bool {
    // SAFETY: getsockopt writes at most the provided size into initialized storage.
    let mut credentials: libc::ucred = unsafe { mem::zeroed() };
    let mut length = mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    result == 0 && length as usize == mem::size_of::<libc::ucred>() && credentials.uid == expected
}

#[cfg(target_os = "macos")]
fn has_peer_owner(stream: &UnixStream, expected: libc::uid_t) -> bool {
    let mut uid = 0;
    let mut gid = 0;
    // SAFETY: the stream is live and both output pointers are valid.
    let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    result == 0 && uid == expected
}

const EPHEMERAL_GRACE: Duration = Duration::from_millis(500);
const SUBSCRIBER_GRACE: Duration = Duration::from_secs(10);
const POLICY_INTERVAL: Duration = Duration::from_millis(250);
static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn shutdown(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

pub struct Options {
    pub fixtures: Option<PathBuf>,
    pub resource_cop_ingress: Option<PathBuf>,
    pub interval: Duration,
    pub persistent: bool,
    pub auto: bool,
    pub only: Option<super::registry::Transport>,
    pub network: Vec<Selection>,
    pub lan: bool,
    pub tailnet: Option<(Option<String>, std::net::SocketAddrV4)>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            fixtures: None,
            resource_cop_ingress: None,
            interval: Duration::from_secs(5),
            persistent: false,
            auto: false,
            only: None,
            network: Vec::new(),
            lan: false,
            tailnet: None,
        }
    }
}

struct Subscription {
    bands: bool,
    id: String,
    scope: [bool; PROVIDERS.len()],
    sequence: Option<u64>,
    remote: BTreeMap<String, (String, u64)>,
}

struct Output {
    bytes: Vec<u8>,
    sent: usize,
    deadline: Instant,
    remote: Option<(String, String)>,
}

struct Client {
    stream: BufReader<UnixStream>,
    input: Vec<u8>,
    output: Option<Output>,
    opening_deadline: Instant,
    subscription: Option<Subscription>,
    close_after_output: bool,
    read_closed: bool,
    management: Option<bool>,
    stop_after_output: bool,
}

impl Client {
    fn new(stream: UnixStream, management: Option<bool>) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream: BufReader::with_capacity(4096, stream),
            input: Vec::new(),
            output: None,
            opening_deadline: Instant::now() + CLIENT_TIMEOUT,
            subscription: None,
            close_after_output: false,
            read_closed: false,
            management,
            stop_after_output: false,
        })
    }

    fn respond(&mut self, bytes: Vec<u8>, now: Instant) {
        self.output = Some(Output {
            bytes,
            sent: 0,
            deadline: now + CLIENT_TIMEOUT,
            remote: None,
        });
    }

    fn read(
        &mut self,
        now: Instant,
        network: Option<&Network>,
        sampler: &Sampler,
    ) -> io::Result<()> {
        let chunk = match self.stream.fill_buf() {
            Ok(chunk) => chunk,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) => return Err(error),
        };
        let eof = chunk.is_empty();
        let delimiter = chunk.iter().position(|byte| *byte == b'\n');
        let count = delimiter.unwrap_or(chunk.len());
        self.input.extend_from_slice(&chunk[..count]);
        self.stream
            .consume(count + usize::from(delimiter.is_some()));
        let limit = if self.management.is_some() {
            16
        } else {
            FRAME_BYTES
        };
        if self.input.len() > limit {
            self.close_after_output = true;
            self.subscription = None;
            self.respond(b"reason=unbounded\n".to_vec(), now);
        } else if delimiter.is_some() || (eof && !self.input.is_empty()) {
            let request = mem::take(&mut self.input);
            if let Some(persistent) = self.management {
                self.management_request(&request, now, persistent, network, sampler);
            } else {
                self.request(&request, now);
            }
        }
        self.read_closed = eof;
        Ok(())
    }

    fn management_request(
        &mut self,
        request: &[u8],
        now: Instant,
        persistent: bool,
        network: Option<&Network>,
        sampler: &Sampler,
    ) {
        self.close_after_output = true;
        let result = match request {
            b"status" | b"peers" => {
                let operation = if request == b"status" {
                    "status"
                } else {
                    "peers"
                };
                let mut result = management::report(operation, "running", persistent);
                result["local"] = sampler.status(now);
                if let Some(network) = network {
                    use serde_json::json;
                    result["interfaces"] = json!(network.interfaces());
                    result["state"] = json!(if network.available() {
                        "running"
                    } else {
                        "degraded"
                    });
                    result["listen"] = json!(network.address().map(|address| address.to_string()));
                    result["listeners"] = json!(network.listeners());
                    result["scopes"] = json!(network.automatic_scopes());
                    if operation == "peers" {
                        result["peers"] = network.peers();
                    }
                }
                result
            }
            b"stop" => {
                self.stop_after_output = true;
                serde_json::json!({"state": "stopping"})
            }
            _ => serde_json::json!({"error": "malformed"}),
        };
        self.respond(format!("{result}\n").into_bytes(), now);
    }

    fn request(&mut self, request: &[u8], now: Instant) {
        let response = match decode_subscription(request) {
            Ok(response) => response,
            Err(error) => {
                self.close_after_output = true;
                self.subscription = None;
                self.respond(format!("{error}\n").into_bytes(), now);
                return;
            }
        };
        let result: serde_json::Value =
            serde_json::from_str(&response).expect("validated response");
        let id = result["client"].as_str().expect("validated client");
        if let Some(subscription) = &self.subscription
            && subscription.id != id
        {
            self.close_after_output = true;
            self.subscription = None;
            self.respond(b"reason=malformed\n".to_vec(), now);
            return;
        }
        match result["op"].as_str() {
            Some("subscribed") => {
                let allowed = &result["results"];
                let all = allowed["ops-man.inspect"] == "supported";
                let scope = [
                    "ops-mon.sample",
                    "resource-cop.pressure",
                    "sleepi.aggregate",
                ]
                .map(|key| all || allowed[key] == "supported");
                self.subscription = Some(Subscription {
                    bands: all,
                    id: id.into(),
                    scope,
                    sequence: None,
                    remote: BTreeMap::new(),
                });
            }
            Some("unsubscribed") => {
                self.subscription = None;
                self.close_after_output = true;
            }
            _ if self.subscription.is_none() => self.close_after_output = true,
            _ => (),
        }
        self.respond(response.into_bytes(), now);
    }

    fn write(&mut self, now: Instant) -> io::Result<bool> {
        if let Some(output) = &mut self.output {
            if now >= output.deadline {
                return Ok(false);
            }
            match self.stream.get_mut().write(&output.bytes[output.sent..]) {
                Ok(0) => return Ok(false),
                Ok(count) => output.sent += count,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
                Err(error) => return Err(error),
            }
            if output.sent == output.bytes.len() {
                self.output = None;
                if self.stop_after_output {
                    STOP.store(true, Ordering::Relaxed);
                }
            }
        }
        Ok(true)
    }

    fn step(
        &mut self,
        now: Instant,
        network: Option<&Network>,
        remote: &[Value],
        sampler: &Sampler,
    ) -> io::Result<bool> {
        if self.subscription.is_none() && now >= self.opening_deadline && self.output.is_none() {
            return Ok(false);
        }
        if let Some((peer, session)) = self
            .output
            .as_ref()
            .and_then(|output| output.remote.as_ref())
            && !remote
                .iter()
                .any(|frame| frame["peer"] == peer.as_str() && frame["session"] == session.as_str())
        {
            return Ok(false);
        }
        if self.output.is_none() && !self.close_after_output && !self.read_closed {
            self.read(now, network, sampler)?;
        }
        Ok(self.write(now)?
            && (self.output.is_some() || !(self.close_after_output || self.read_closed)))
    }

    fn publish(&mut self, snapshot: &Snapshot, now: Instant) -> io::Result<bool> {
        if self.output.is_some() || self.close_after_output || self.read_closed {
            return Ok(true);
        }
        let Some(subscription) = &mut self.subscription else {
            return Ok(true);
        };
        if subscription.sequence == Some(snapshot.sequence())
            || !output_drained(self.stream.get_ref())?
        {
            return Ok(true);
        }
        let mut bytes = snapshot.encode(&subscription.scope);
        if !subscription.bands {
            super::sampler::legacy_pressure(&mut bytes);
        }
        subscription.sequence = Some(snapshot.sequence());
        self.respond(bytes, now);
        if !self.write(now)? {
            return Ok(false);
        }
        // Nothing entered the socket. Retain no old frame to queue behind newer data.
        if self.output.as_ref().is_some_and(|output| output.sent == 0) {
            self.output = None;
            self.subscription.as_mut().expect("subscribed").sequence = None;
        }
        Ok(true)
    }

    fn publish_remote(&mut self, frames: &[Value], now: Instant) -> io::Result<bool> {
        let Some(subscription) = &mut self.subscription else {
            return Ok(true);
        };
        subscription
            .remote
            .retain(|peer, _| frames.iter().any(|frame| frame["peer"] == peer.as_str()));
        // The first summary on a subscription identifies its local publisher.
        if subscription.sequence.is_none()
            || self.output.is_some()
            || self.close_after_output
            || self.read_closed
        {
            return Ok(true);
        }
        let next = frames.iter().find_map(|frame| {
            let peer = frame["peer"].as_str()?;
            let session = frame["session"].as_str()?;
            let seq = frame["seq"].as_u64()?;
            let already_sent = subscription
                .remote
                .get(peer)
                .is_some_and(|(old_session, old_seq)| old_session == session && *old_seq >= seq);
            (!already_sent).then_some((frame, peer, session, seq))
        });
        let Some((frame, peer, session, seq)) = next else {
            return Ok(true);
        };
        if !output_drained(self.stream.get_ref())? {
            return Ok(true);
        }
        let mut bytes = encode_frame(frame, &subscription.scope);
        if !subscription.bands {
            super::sampler::legacy_pressure(&mut bytes);
        }
        self.respond(bytes, now);
        self.output.as_mut().expect("response").remote = Some((peer.into(), session.into()));
        if !self.write(now)? {
            return Ok(false);
        }
        if self.output.as_ref().is_some_and(|output| output.sent == 0) {
            self.output = None;
        } else {
            self.subscription
                .as_mut()
                .expect("subscribed")
                .remote
                .insert(peer.into(), (session.into(), seq));
        }
        Ok(true)
    }
}

#[cfg(target_os = "linux")]
fn output_drained(stream: &UnixStream) -> io::Result<bool> {
    let mut queued: libc::c_int = 0;
    // SAFETY: TIOCOUTQ writes one int to the supplied pointer.
    let result = unsafe { libc::ioctl(stream.as_raw_fd(), libc::TIOCOUTQ, &mut queued) };
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(queued == 0)
    }
}

#[cfg(target_os = "macos")]
fn output_drained(stream: &UnixStream) -> io::Result<bool> {
    // Darwin transfers local stream data directly to the receive queue.
    // SO_NWRITE stays zero even while the peer has unread data. EVFILT_WRITE
    // reports available space, which recovers only as the peer drains it.
    let mut capacity: libc::c_int = 0;
    let mut length = mem::size_of_val(&capacity) as libc::socklen_t;
    // SAFETY: the option writes one int to the supplied live buffer.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_SNDBUF,
            (&mut capacity as *mut libc::c_int).cast(),
            &mut length,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: kqueue returns a fresh descriptor on success.
    let fd = unsafe { libc::kqueue() };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: take sole ownership and close on every return path.
    let queue = unsafe { OwnedFd::from_raw_fd(fd) };
    let change = libc::kevent64_s {
        ident: stream.as_raw_fd() as u64,
        filter: libc::EVFILT_WRITE,
        flags: libc::EV_ADD,
        fflags: 0,
        data: 0,
        udata: 0,
        ext: [0; 2],
    };
    let mut event = change;
    let timeout = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: both arrays contain one event and the timeout never blocks.
    let count = unsafe {
        libc::kevent64(
            queue.as_raw_fd(),
            &change,
            1,
            &mut event,
            1,
            0,
            &timeout,
        )
    };
    if count < 0 {
        return Err(io::Error::last_os_error());
    }
    if count == 0 {
        return Ok(false);
    }
    if event.flags & libc::EV_ERROR != 0 {
        return Err(io::Error::from_raw_os_error(event.data as i32));
    }
    Ok(event.data == i64::from(capacity))
}

pub fn serve(options: Options) -> io::Result<()> {
    // SAFETY: before opening any endpoints, install signal handlers whose only
    // action is a lock-free store. The main loop performs ordinary cleanup.
    unsafe {
        let mut action: libc::sigaction = mem::zeroed();
        action.sa_sigaction = shutdown as *const () as usize;
        libc::sigemptyset(&mut action.sa_mask);
        if libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut()) < 0
            || libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut()) < 0
        {
            return Err(io::Error::last_os_error());
        }
        libc::umask(0o077);
    }
    if env::var_os("XDG_RUNTIME_DIR").is_none_or(|value| value.is_empty()) {
        if !options.auto {
            return Err(io::Error::other("XDG_RUNTIME_DIR is missing"));
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(runtime_path()?)?;
    }
    let instance = Instance::bind()?;
    let live = options.fixtures.is_none();
    let default_ingress = options.resource_cop_ingress.is_none() && live;
    let runtime = directory()?.parent().expect("runtime parent").to_path_buf();
    let mut ingress = if let Some(path) = options.resource_cop_ingress {
        if let Some(fixtures) = &options.fixtures {
            match fs::symlink_metadata(fixtures.join("resource-cop.json")) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Resource Cop fixture and live ingress cannot be combined",
                    ));
                }
            }
        }
        Some(Ingress::bind(path)?)
    } else {
        None
    };
    let mut next_ingress = Instant::now();
    let mut clients: Vec<Client> = Vec::new();
    let mut sampler = Sampler::new(options.fixtures, options.interval)?;
    let mut network = if options.auto {
        Some(Network::automatic(sampler.identity(), options.only))
    } else if options.network.is_empty() {
        None
    } else {
        Some(Network::open(
            options.network,
            options.lan,
            options.tailnet,
            sampler.identity(),
        )?)
    };
    let mut ephemeral_deadline = None;
    let startup_deadline =
        (options.auto && !options.persistent).then(|| Instant::now() + SUBSCRIBER_GRACE);
    let mut next_policy_check = Instant::now();
    while !STOP.load(Ordering::Relaxed) {
        let mut fds = Vec::with_capacity(clients.len() + 3);
        let management_count = clients
            .iter()
            .filter(|client| client.management.is_some())
            .count();
        for (listener, used, limit) in [
            (
                &instance.listener,
                clients.len() - management_count,
                MAX_CLIENTS,
            ),
            (&instance.control, management_count, MAX_MANAGEMENT),
        ] {
            fds.push(libc::pollfd {
                fd: listener.as_raw_fd(),
                events: if used < limit { libc::POLLIN } else { 0 },
                revents: 0,
            });
        }
        fds.extend(clients.iter().map(|client| libc::pollfd {
            fd: client.stream.get_ref().as_raw_fd(),
            events: if client.output.is_some() {
                libc::POLLOUT
            } else {
                libc::POLLIN
            },
            revents: 0,
        }));
        if let Some(ingress) = &ingress {
            fds.push(ingress.poll_fd());
        }
        // SAFETY: fds lives throughout poll and contains nfds initialized entries.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 20) };
        if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Err(io::Error::last_os_error());
        }
        let now = Instant::now();
        if options.auto && now >= next_policy_check {
            if lan::disabled_reason().is_some() {
                break;
            }
            next_policy_check = now + POLICY_INTERVAL;
        }
        if default_ingress && ingress.is_none() && now >= next_ingress {
            ingress = Ingress::bind_default(&runtime).ok();
            next_ingress = now + Duration::from_secs(5);
        }
        if let Some(ingress) = &mut ingress {
            ingress.step(now);
        }
        if let Some(network) = network.as_mut() {
            network.update(now);
        }
        let mut remote = network
            .as_ref()
            .filter(|_| live && clients.iter().any(|client| client.subscription.is_some()))
            .map_or_else(Vec::new, Network::remote_frames);
        remote.retain(|frame| frame["peer"] != sampler.identity().0);
        clients.retain_mut(|client| {
            client
                .step(now, network.as_ref(), &remote, &sampler)
                .unwrap_or(false)
        });
        for (listener, role, limit) in [
            (&instance.control, Some(options.persistent), MAX_MANAGEMENT),
            (&instance.listener, None, MAX_CLIENTS),
        ] {
            let mut available = limit
                - clients
                    .iter()
                    .filter(|client| client.management.is_some() == role.is_some())
                    .count();
            while available > 0 {
                match listener.accept() {
                    Ok((stream, _)) if same_user(&stream) => {
                        clients.push(Client::new(stream, role)?);
                        available -= 1;
                    }
                    Ok(_) => (),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(error),
                }
            }
        }
        let local_viewers = clients.iter().any(|client| client.subscription.is_some());
        let network_viewers = network.as_ref().is_some_and(Network::has_viewer);
        let serving_ephemeral = local_viewers
            || network.as_ref().is_some_and(Network::has_subscriber)
            || (ephemeral_deadline.is_some() && network_viewers);
        if !options.persistent && serving_ephemeral {
            ephemeral_deadline = Some(now + EPHEMERAL_GRACE);
        }
        if local_viewers || network_viewers {
            sampler.tick(now, ingress.as_ref());
            if let Some(snapshot) = &sampler.latest {
                clients.retain_mut(|client| client.publish(snapshot, now).unwrap_or(false));
            }
            clients.retain_mut(|client| client.publish_remote(&remote, now).unwrap_or(false));
        } else {
            sampler.deactivate();
        }
        if ephemeral_deadline
            .or(startup_deadline)
            .is_some_and(|deadline| deadline <= now)
        {
            break;
        }
        if let Some(network) = network.as_mut() {
            network.publish(sampler.latest.as_ref());
        }
    }
    Ok(())
}

#[cfg(test)]
mod owner_tests {
    use super::*;

    #[test]
    fn partial_reads_do_not_release_another_sample() {
        use std::io::Read;

        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        assert!(output_drained(&writer).unwrap());
        writer.write_all(b"ab").unwrap();
        assert!(!output_drained(&writer).unwrap());
        reader.read_exact(&mut [0]).unwrap();
        assert!(!output_drained(&writer).unwrap());
        reader.read_exact(&mut [0]).unwrap();
        assert!(output_drained(&writer).unwrap());
    }

    #[test]
    fn p11_native_peer_credentials_require_the_expected_owner() {
        let (stream, _peer) = UnixStream::pair().unwrap();
        assert!(same_user(&stream));
        assert!(!has_peer_owner(&stream, owner().wrapping_add(1)));
    }

    #[test]
    fn remote_frames_use_subscription_scope_and_per_peer_sequence() {
        let now = Instant::now();
        let (stream, peer) = UnixStream::pair().unwrap();
        peer.set_nonblocking(true).unwrap();
        let mut peer = BufReader::new(peer);
        let mut client = Client::new(stream, None).unwrap();
        client.subscription = Some(Subscription {
            bands: false,
            id: "test".into(),
            scope: [true, false, false],
            sequence: None,
            remote: BTreeMap::new(),
        });
        let frame = serde_json::json!({
            "version":1, "peer":"remote", "session":"one", "seq":1,
            "providers":{
                "ops-mon":{"age_ms":0,"cpu_percent":0},
                "sleepi":{"age_ms":0,"awake":1,"asleep":0}
            },
        });
        assert!(
            client
                .publish_remote(std::slice::from_ref(&frame), now)
                .unwrap()
        );
        assert_eq!(
            peer.read_line(&mut String::new()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        client.subscription.as_mut().unwrap().sequence = Some(0);
        assert!(
            client
                .publish_remote(std::slice::from_ref(&frame), now)
                .unwrap()
        );
        let mut line = String::new();
        peer.read_line(&mut line).unwrap();
        let sent: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            sent["providers"],
            serde_json::json!({"ops-mon":{"age_ms":0,"cpu_percent":0}})
        );
        assert!(
            client
                .publish_remote(std::slice::from_ref(&frame), now)
                .unwrap()
        );
        assert_eq!(
            peer.read_line(&mut line).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        let mut other = frame;
        other["peer"] = serde_json::json!("peer-two");
        assert!(client.publish_remote(&[other], now).unwrap());
        assert!(peer.read_line(&mut String::new()).is_ok());
    }
}
