use super::network::Scope;
use super::registry::{Advertisement, Registry, Transport, valid_id};
use std::io;
use std::mem;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

const SERVICE: &str = "_ndu-mesh._tcp.local";
const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const PORT: u16 = 5353;
const TTL: u32 = 15;
const REFRESH: Duration = Duration::from_secs(5);
const MAX_PACKET: usize = 1232;

pub struct Mdns {
    socket: UdpSocket,
    address: SocketAddrV4,
    peer: String,
    instance: String,
    next: Instant,
    next_response: Instant,
    goodbye: bool,
}

impl Mdns {
    pub fn open(
        address: SocketAddrV4,
        peer: String,
        instance: String,
        interface: Option<&str>,
    ) -> io::Result<Self> {
        let socket = scoped_multicast(*address.ip(), interface)?;
        let component = Self {
            socket,
            address,
            peer,
            instance,
            next: Instant::now(),
            next_response: Instant::now(),
            goodbye: interface.is_none(),
        };
        component.socket.send_to(&query(), (GROUP, PORT))?;
        Ok(component)
    }

    pub fn tick(&mut self, scope: Scope, registry: &mut Registry, now: Instant) -> io::Result<()> {
        let mut again = false;
        let mut bytes = [0; MAX_PACKET + 1];
        for _ in 0..16 {
            match self.socket.recv_from(&mut bytes) {
                Ok((count, SocketAddr::V4(remote)))
                    if count <= MAX_PACKET && scope.allows(*remote.ip()) =>
                {
                    let packet = &bytes[..count];
                    if let Some((mut advertisement, ttl)) = decode(packet) {
                        if advertisement.peer != self.peer
                            && advertisement.endpoint.ip() == remote.ip()
                        {
                            advertisement.local = *self.address.ip();
                            registry.update(
                                advertisement,
                                Duration::from_secs(u64::from(ttl)),
                                now,
                            );
                        }
                    } else if packet == query() {
                        again = true;
                    }
                }
                Ok(_) => (),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        // Coalesce requests and bound responses to avoid amplification under load.
        if now >= self.next || (again && now >= self.next_response) {
            self.announce(TTL)?;
            self.next = now + REFRESH;
            self.next_response = now + Duration::from_secs(1);
        }
        Ok(())
    }

    fn announce(&self, ttl: u32) -> io::Result<()> {
        self.socket.send_to(
            &response(self.address, &self.peer, &self.instance, ttl),
            (GROUP, PORT),
        )?;
        Ok(())
    }
}

impl Drop for Mdns {
    fn drop(&mut self) {
        if self.goodbye {
            let _ = self.announce(0);
        }
        let _ = self.socket.leave_multicast_v4(&GROUP, self.address.ip());
    }
}

fn set_option<T>(fd: &OwnedFd, level: libc::c_int, name: libc::c_int, value: &T) -> io::Result<()> {
    // SAFETY: fd and value are live and the kernel receives exactly the initialized type's size.
    let result = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            level,
            name,
            (value as *const T).cast(),
            mem::size_of::<T>() as libc::socklen_t,
        )
    };
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn scoped_multicast(interface: Ipv4Addr, name: Option<&str>) -> io::Result<UdpSocket> {
    // SAFETY: socket has no pointer arguments. Transfer ownership of a successful descriptor immediately.
    let raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: fcntl changes only the descriptor flags on our live socket.
    if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    if let Some(name) = name {
        super::dial::bind_interface(socket.as_raw_fd(), name)?;
    }
    set_option(&socket, libc::SOL_SOCKET, libc::SO_REUSEADDR, &1_i32)?;
    #[cfg(target_os = "macos")]
    set_option(&socket, libc::SOL_SOCKET, libc::SO_REUSEPORT, &1_i32)?;
    #[cfg(target_os = "linux")]
    set_option(&socket, libc::IPPROTO_IP, libc::IP_MULTICAST_ALL, &0_i32)?;
    set_option(
        &socket,
        libc::IPPROTO_IP,
        libc::IP_MULTICAST_IF,
        &libc::in_addr {
            s_addr: u32::from_ne_bytes(interface.octets()),
        },
    )?;
    // SAFETY: zero-initialized sockaddr_in fields are valid and set before bind.
    let mut group: libc::sockaddr_in = unsafe { mem::zeroed() };
    group.sin_family = libc::AF_INET as libc::sa_family_t;
    group.sin_port = PORT.to_be();
    group.sin_addr.s_addr = u32::from_ne_bytes(GROUP.octets());
    let size = mem::size_of_val(&group) as libc::socklen_t;
    #[cfg(target_os = "macos")]
    {
        group.sin_len = size as u8;
    }
    // SAFETY: group contains an initialized IPv4 socket address with size bytes.
    if unsafe {
        libc::bind(
            socket.as_raw_fd(),
            (&group as *const libc::sockaddr_in).cast(),
            size,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    let socket = UdpSocket::from(socket);
    socket.set_nonblocking(true)?;
    socket.join_multicast_v4(&GROUP, &interface)?;
    socket.set_multicast_ttl_v4(255)?;
    socket.set_multicast_loop_v4(true)?;
    Ok(socket)
}

fn name(text: &str, bytes: &mut Vec<u8>) {
    for label in text.split('.') {
        bytes.push(label.len() as u8);
        bytes.extend_from_slice(label.as_bytes());
    }
    bytes.push(0);
}

fn record(packet: &mut Vec<u8>, owner: &str, kind: u16, class: u16, ttl: u32, data: &[u8]) {
    name(owner, packet);
    packet.extend_from_slice(&kind.to_be_bytes());
    packet.extend_from_slice(&class.to_be_bytes());
    packet.extend_from_slice(&ttl.to_be_bytes());
    packet.extend_from_slice(&(data.len() as u16).to_be_bytes());
    packet.extend_from_slice(data);
}

fn query() -> Vec<u8> {
    let mut query = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    name(SERVICE, &mut query);
    query.extend_from_slice(&[0, 12, 0, 1]);
    query
}

fn response(address: SocketAddrV4, peer: &str, instance: &str, ttl: u32) -> Vec<u8> {
    let owner = format!("{peer}.{SERVICE}");
    let target = format!("{peer}.local");
    let mut answer = vec![0, 0, 0x84, 0, 0, 0, 0, 4, 0, 0, 0, 0];
    let mut ptr = Vec::new();
    name(&owner, &mut ptr);
    record(&mut answer, SERVICE, 12, 1, ttl, &ptr);
    let mut srv = vec![0; 4];
    srv.extend_from_slice(&address.port().to_be_bytes());
    name(&target, &mut srv);
    record(&mut answer, &owner, 33, 0x8001, ttl, &srv);
    let mut txt = vec![3, b'v', b'=', b'1'];
    let key = format!("instance={instance}");
    txt.push(key.len() as u8);
    txt.extend_from_slice(key.as_bytes());
    record(&mut answer, &owner, 16, 0x8001, ttl, &txt);
    record(&mut answer, &target, 1, 0x8001, ttl, &address.ip().octets());
    answer
}

fn read_name(packet: &[u8], offset: &mut usize) -> Option<String> {
    let mut current = *offset;
    let mut finish = None;
    let mut labels = Vec::new();
    let mut total = 0;
    for _ in 0..32 {
        let lead = *packet.get(current)?;
        current += 1;
        if lead == 0 {
            *offset = finish.unwrap_or(current);
            return Some(labels.join("."));
        }
        if lead & 0xc0 == 0xc0 {
            let ptr = (usize::from(lead & 0x3f) << 8) | usize::from(*packet.get(current)?);
            if ptr >= current - 1 {
                return None;
            }
            finish.get_or_insert(current + 1);
            current = ptr;
            continue;
        }
        if lead > 63 {
            return None;
        }
        let end = current + usize::from(lead);
        let label = packet.get(current..end)?;
        if !label
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return None;
        }
        total += usize::from(lead) + 1;
        if total > 253 {
            return None;
        }
        labels.push(std::str::from_utf8(label).ok()?.to_ascii_lowercase());
        current = end;
    }
    None
}

struct Record {
    owner: String,
    kind: u16,
    class: u16,
    ttl: u32,
    start: usize,
    end: usize,
}

fn u16_at(packet: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(packet.get(at..at + 2)?.try_into().ok()?))
}

fn decode(packet: &[u8]) -> Option<(Advertisement, u32)> {
    if packet.len() > MAX_PACKET || u16_at(packet, 0)? != 0 || u16_at(packet, 2)? & 0xf80f != 0x8000
    {
        return None;
    }
    let question_count = u16_at(packet, 4)?;
    let count = u32::from(u16_at(packet, 6)?)
        + u32::from(u16_at(packet, 8)?)
        + u32::from(u16_at(packet, 10)?);
    if question_count > 4 || count > 16 {
        return None;
    }
    let mut offset = 12;
    for _ in 0..question_count {
        read_name(packet, &mut offset)?;
        offset += 4;
    }
    let mut records = Vec::new();
    for _ in 0..count {
        let owner = read_name(packet, &mut offset)?;
        let kind = u16_at(packet, offset)?;
        let class = u16_at(packet, offset + 2)? & 0x7fff;
        let ttl = u32::from_be_bytes(packet.get(offset + 4..offset + 8)?.try_into().ok()?);
        let length = usize::from(u16_at(packet, offset + 8)?);
        let start = offset + 10;
        let end = start + length;
        packet.get(start..end)?;
        records.push(Record {
            owner,
            kind,
            class,
            ttl,
            start,
            end,
        });
        offset = end;
    }
    fn one<'a>(records: &'a [Record], owner: &str, kind: u16) -> Option<&'a Record> {
        let mut matches = records
            .iter()
            .filter(|record| record.owner == owner && record.kind == kind && record.class == 1);
        let result = matches.next()?;
        matches.next().is_none().then_some(result)
    }
    let ptr = one(&records, SERVICE, 12)?;
    let mut pos = ptr.start;
    let owner = read_name(packet, &mut pos)?;
    if pos != ptr.end {
        return None;
    }
    let peer = owner.strip_suffix(&format!(".{SERVICE}"))?;
    if !valid_id(peer) {
        return None;
    }
    let srv = one(&records, &owner, 33)?;
    let mut pos = srv.start + 6;
    if pos >= srv.end || u16_at(packet, srv.start)? != 0 || u16_at(packet, srv.start + 2)? != 0 {
        return None;
    }
    let port = u16_at(packet, srv.start + 4)?;
    let target = read_name(packet, &mut pos)?;
    if pos != srv.end || target != format!("{peer}.local") || port == 0 {
        return None;
    }
    let txt = one(&records, &owner, 16)?;
    let data = packet.get(txt.start..txt.end)?;
    if data.len() != 50 || data[..5] != [3, b'v', b'=', b'1', 45] {
        return None;
    }
    let instance = std::str::from_utf8(&data[5..])
        .ok()?
        .strip_prefix("instance=")?;
    if !valid_id(instance) {
        return None;
    }
    let source = one(&records, &target, 1)?;
    let ipv4: [u8; 4] = packet.get(source.start..source.end)?.try_into().ok()?;
    let ttl = [ptr.ttl, srv.ttl, txt.ttl, source.ttl, TTL]
        .into_iter()
        .min()?;
    Some((
        Advertisement {
            transport: Transport::Lan,
            peer: peer.into(),
            instance: instance.into(),
            endpoint: SocketAddrV4::new(Ipv4Addr::from(ipv4), port),
            local: Ipv4Addr::UNSPECIFIED,
        },
        ttl,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEER: &str = "7c2a9cb6-8b39-4e58-a69e-b2cb3648d799";
    const INSTANCE: &str = "e40a491c-ade4-4410-b2c6-244dd561e208";

    #[test]
    fn dns_sd_records_round_trip_and_withdraw() {
        let endpoint = "127.0.0.1:34444".parse().unwrap();
        for ttl in [0, TTL] {
            let packet = response(endpoint, PEER, INSTANCE, ttl);
            let (advertisement, parsed_ttl) = decode(&packet).unwrap();
            assert_eq!(advertisement.endpoint, endpoint);
            assert_eq!(advertisement.peer, PEER);
            assert_eq!(advertisement.instance, INSTANCE);
            assert_eq!(parsed_ttl, ttl);
            for short in 0..packet.len() {
                assert!(decode(&packet[..short]).is_none());
            }
        }
    }
}
