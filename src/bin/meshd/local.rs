use ndx_dev_utils::mesh::decode_subscription;
use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FRAME_BYTES: usize = 16_384;
const MAX_CLIENTS: usize = 32;
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);

pub fn directory() -> io::Result<PathBuf> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is missing"))?;
    if !runtime.is_absolute() {
        return Err(io::Error::other("XDG_RUNTIME_DIR must be absolute"));
    }
    check_dir(&runtime)?;
    Ok(runtime.join("ndu"))
}

fn owner() -> libc::uid_t {
    // SAFETY: getuid-style query with no preconditions.
    unsafe { libc::geteuid() }
}

fn check_dir(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.uid() != owner() || metadata.mode() & 0o7777 != 0o700 {
        return Err(io::Error::other(
            "runtime directories must be owned by the current user with mode 0700",
        ));
    }
    Ok(())
}

struct Endpoint {
    path: PathBuf,
    identity: (u64, u64),
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        if let Ok(metadata) = fs::symlink_metadata(&self.path) {
            if metadata.file_type().is_socket() && (metadata.dev(), metadata.ino()) == self.identity
            {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

struct Instance {
    listener: UnixListener,
    _endpoint: Endpoint,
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

        let path = directory.join("meshd.sock");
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
        Ok(Self {
            listener,
            _endpoint: endpoint,
            _lock: lock,
        })
    }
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

#[cfg(target_os = "linux")]
fn same_user(stream: &UnixStream) -> bool {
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
    result == 0 && length as usize == mem::size_of::<libc::ucred>() && credentials.uid == owner()
}

#[cfg(target_os = "macos")]
fn same_user(stream: &UnixStream) -> bool {
    let mut uid = 0;
    let mut gid = 0;
    // SAFETY: the stream is live and both output pointers are valid.
    let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    result == 0 && uid == owner()
}

struct Client {
    stream: UnixStream,
    input: Vec<u8>,
    response: Vec<u8>,
    sent: usize,
    deadline: Instant,
}

impl Client {
    fn new(stream: UnixStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            input: Vec::new(),
            response: Vec::new(),
            sent: 0,
            deadline: Instant::now() + CLIENT_TIMEOUT,
        })
    }

    fn read(&mut self) -> io::Result<()> {
        let mut chunk = [0; 4096];
        let count = match self.stream.read(&mut chunk) {
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) => return Err(error),
        };
        let frame = &chunk[..count];
        let delimiter = frame.iter().position(|byte| *byte == b'\n');
        self.input
            .extend_from_slice(&frame[..delimiter.unwrap_or(count)]);
        if self.input.len() > FRAME_BYTES {
            self.response = b"reason=unbounded\n".to_vec();
        } else if delimiter.is_some() || count == 0 {
            self.response = match decode_subscription(&self.input) {
                Ok(response) => response.into_bytes(),
                Err(error) => format!("{error}\n").into_bytes(),
            };
        }
        Ok(())
    }

    fn step(&mut self) -> io::Result<bool> {
        if Instant::now() >= self.deadline {
            return Ok(false);
        }
        if self.response.is_empty() {
            self.read()?;
        }
        if !self.response.is_empty() {
            match self.stream.write(&self.response[self.sent..]) {
                Ok(0) => return Ok(false),
                Ok(count) => self.sent += count,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
                Err(error) => return Err(error),
            }
        }
        Ok(self.response.is_empty() || self.sent < self.response.len())
    }
}

pub fn serve() -> io::Result<()> {
    let instance = Instance::bind()?;
    let mut clients: Vec<Client> = Vec::new();
    loop {
        let mut fds = Vec::with_capacity(clients.len() + 1);
        fds.push(libc::pollfd {
            fd: instance.listener.as_raw_fd(),
            events: if clients.len() < MAX_CLIENTS {
                libc::POLLIN
            } else {
                0
            },
            revents: 0,
        });
        fds.extend(clients.iter().map(|client| libc::pollfd {
            fd: client.stream.as_raw_fd(),
            events: if client.response.is_empty() {
                libc::POLLIN
            } else {
                libc::POLLOUT
            },
            revents: 0,
        }));
        // SAFETY: fds lives throughout poll and contains nfds initialized entries.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 100) };
        if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return Err(io::Error::last_os_error());
        }
        clients.retain_mut(|client| client.step().unwrap_or(false));
        while clients.len() < MAX_CLIENTS {
            match instance.listener.accept() {
                Ok((stream, _)) if same_user(&stream) => clients.push(Client::new(stream)?),
                Ok(_) => (),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
    }
}
