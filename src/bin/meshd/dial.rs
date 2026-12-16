use std::io::{self, BufRead, BufReader, Write};
use std::mem;
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::{Duration, Instant};

pub struct Exchange {
    socket: BufReader<TcpStream>,
    request: Vec<u8>,
    sent: usize,
    response: Vec<u8>,
    deadline: Instant,
}

impl Exchange {
    pub fn start(
        source: Ipv4Addr,
        endpoint: SocketAddrV4,
        request: Vec<u8>,
        now: Instant,
    ) -> io::Result<Self> {
        Self::start_on(source, endpoint, request, now, None)
    }

    pub fn start_on(
        source: Ipv4Addr,
        endpoint: SocketAddrV4,
        request: Vec<u8>,
        now: Instant,
        interface: Option<&str>,
    ) -> io::Result<Self> {
        // SAFETY: socket creates a descriptor without accessing caller storage.
        let raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let socket = TcpStream::from(fd);
        socket.set_nonblocking(true)?;
        // SAFETY: the socket is live and fcntl only changes its descriptor flags.
        if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
        if let Some(interface) = interface {
            bind_interface(socket.as_raw_fd(), interface)?;
        }
        let local = address(SocketAddrV4::new(source, 0));
        let remote = address(endpoint);
        let size = mem::size_of_val(&remote) as libc::socklen_t;
        // SAFETY: both initialized IPv4 socket addresses live across bind/connect.
        if unsafe {
            libc::bind(
                socket.as_raw_fd(),
                (&local as *const libc::sockaddr_in).cast(),
                size,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
        if unsafe {
            libc::connect(
                socket.as_raw_fd(),
                (&remote as *const libc::sockaddr_in).cast(),
                size,
            )
        } < 0
        {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::EINPROGRESS)
                && error.kind() != io::ErrorKind::WouldBlock
            {
                return Err(error);
            }
        }
        Ok(Self {
            socket: BufReader::with_capacity(4096, socket),
            request,
            sent: 0,
            response: Vec::new(),
            deadline: now + Duration::from_secs(1),
        })
    }

    pub fn advance(&mut self, now: Instant, limit: usize) -> io::Result<Option<Vec<u8>>> {
        if now >= self.deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mesh peer reply timed out",
            ));
        }
        if let Some(error) = self.socket.get_ref().take_error()? {
            return Err(error);
        }
        if self.socket.get_ref().peer_addr().is_err() {
            return Ok(None);
        }
        if self.sent < self.request.len() {
            match self.socket.get_mut().write(&self.request[self.sent..]) {
                Ok(0) => return Err(io::Error::new(io::ErrorKind::WriteZero, "mesh peer closed")),
                Ok(count) => self.sent += count,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(error) => return Err(error),
            }
        }
        if self.sent < self.request.len() {
            return Ok(None);
        }
        let input = match self.socket.fill_buf() {
            Ok([]) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "mesh peer sent no complete frame",
                ));
            }
            Ok(input) => input,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(error) => return Err(error),
        };
        let delimiter = input.iter().position(|byte| *byte == b'\n');
        let count = delimiter.unwrap_or(input.len());
        if self.response.len() + count > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "mesh peer response exceeded limit",
            ));
        }
        self.response.extend_from_slice(&input[..count]);
        self.socket
            .consume(count + usize::from(delimiter.is_some()));
        Ok(delimiter.map(|_| mem::take(&mut self.response)))
    }
}

pub fn bind_interface(fd: RawFd, name: &str) -> io::Result<()> {
    let name = std::ffi::CString::new(name)?;
    // SAFETY: the argument points to a live NUL-terminated interface name.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    if index == 0 {
        return Err(io::Error::last_os_error());
    }
    #[cfg(target_os = "linux")]
    let (level, option) = (libc::SOL_SOCKET, libc::SO_BINDTOIFINDEX);
    #[cfg(target_os = "macos")]
    let (level, option) = (libc::IPPROTO_IP, libc::IP_BOUND_IF);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let (level, option) = return Err(io::Error::other("interface binding is unavailable"));
    // SAFETY: fd is live and index lives for the whole system call.
    if unsafe {
        libc::setsockopt(
            fd,
            level,
            option,
            (&index as *const libc::c_uint).cast(),
            mem::size_of_val(&index) as libc::socklen_t,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn address(value: SocketAddrV4) -> libc::sockaddr_in {
    // SAFETY: all sockaddr_in fields accept zero initialization.
    let mut address: libc::sockaddr_in = unsafe { mem::zeroed() };
    address.sin_family = libc::AF_INET as libc::sa_family_t;
    address.sin_port = value.port().to_be();
    address.sin_addr.s_addr = u32::from_ne_bytes(value.ip().octets());
    #[cfg(target_os = "macos")]
    {
        address.sin_len = mem::size_of_val(&address) as u8;
    }
    address
}
