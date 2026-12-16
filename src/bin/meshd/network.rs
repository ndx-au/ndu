use super::automatic::Automatic;
use super::dial::{Exchange, bind_interface};
use super::mdns::Mdns;
use super::registry::{Registry, Transport};
use super::sampler::Snapshot;
use super::tailnet::{self, Directory};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

const EXPIRE_MS: u64 = 60_000;
const MAX_READERS: usize = 16;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const INTERFACE_CHECK: Duration = Duration::from_secs(1);

#[derive(Clone, Eq, PartialEq)]
pub struct Selection {
    pub name: String,
    pub address: SocketAddrV4,
}

impl Selection {
    pub fn scope(&self) -> io::Result<Scope> {
        let wanted = *self.address.ip();
        if !unicast(wanted) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "mesh requires an explicit unicast interface address",
            ));
        }
        interfaces()?
            .into_iter()
            .find(|(name, scope, _)| *name == self.name && scope.address == wanted)
            .map(|(_, scope, _)| scope)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AddrNotAvailable,
                    "selected meshd address is not active on the named interface",
                )
            })
    }

    pub fn on_lan(name: &str, gateway: Ipv4Addr) -> Option<Self> {
        Self::matching(|candidate, scope, flags| {
            candidate == name
                && flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) as u32 == 0
                && flags & libc::IFF_MULTICAST as u32 != 0
                && scope.address != gateway
                && scope.allows(gateway)
        })
    }

    pub fn on_tailnet(address: Ipv4Addr) -> Option<Self> {
        Self::matching(|name, scope, flags| {
            let native_interface = cfg!(target_os = "linux") && name == "tailscale0"
                || cfg!(target_os = "macos") && name.starts_with("utun");
            native_interface
                && scope.address == address
                && flags & libc::IFF_POINTOPOINT as u32 != 0
        })
    }

    fn matching(eligible: impl Fn(&str, Scope, u32) -> bool) -> Option<Self> {
        let mut candidates = interfaces()
            .ok()?
            .into_iter()
            .filter(|(name, scope, flags)| eligible(name, *scope, *flags));
        let (name, scope, _) = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        Some(Self {
            name,
            address: SocketAddrV4::new(scope.address, super::discovery::PORT),
        })
    }
}

fn unicast(address: Ipv4Addr) -> bool {
    !address.is_unspecified() && !address.is_multicast() && !address.is_broadcast()
}

fn interfaces() -> io::Result<Vec<(String, Scope, u32)>> {
    let mut list = std::ptr::null_mut();
    // SAFETY: getifaddrs initializes list, which remains live until freeifaddrs.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut next = list;
    let mut result = Vec::new();
    // SAFETY: every next pointer belongs to the list until freeifaddrs below.
    unsafe {
        while let Some(item) = next.as_ref() {
            next = item.ifa_next;
            if item.ifa_addr.is_null()
                || item.ifa_netmask.is_null()
                || item.ifa_flags & libc::IFF_UP as libc::c_uint == 0
                || (*item.ifa_addr).sa_family as libc::c_int != libc::AF_INET
            {
                continue;
            }
            let address = ipv4(item.ifa_addr);
            let mask = ipv4(item.ifa_netmask);
            if unicast(address)
                && !mask.is_unspecified()
                && let Ok(name) = CStr::from_ptr(item.ifa_name).to_str()
            {
                result.push((name.to_owned(), Scope { address, mask }, item.ifa_flags));
            }
        }
        libc::freeifaddrs(list);
    }
    Ok(result)
}

unsafe fn ipv4(address: *const libc::sockaddr) -> Ipv4Addr {
    let address = address.cast::<libc::sockaddr_in>();
    // SAFETY: the caller supplies a valid IPv4 socket address from getifaddrs.
    Ipv4Addr::from(unsafe { (*address).sin_addr.s_addr }.to_ne_bytes())
}

#[derive(Clone, Copy)]
pub struct Scope {
    address: Ipv4Addr,
    mask: Ipv4Addr,
}

impl Scope {
    pub fn prefix(self) -> (Ipv4Addr, Ipv4Addr) {
        (
            Ipv4Addr::from(u32::from(self.address) & u32::from(self.mask)),
            self.mask,
        )
    }

    pub fn allows(self, address: Ipv4Addr) -> bool {
        let mask = u32::from(self.mask);
        let network = u32::from(self.address) & mask;
        let candidate = u32::from(address);
        !address.is_unspecified()
            && !address.is_multicast()
            && !address.is_broadcast()
            && (candidate & mask) == network
            && (self.address.is_loopback()
                || mask.count_ones() >= 31
                || candidate != (network | !mask))
    }
}

pub struct Network {
    links: Vec<Link>,
    registry: Registry,
    probes: BTreeMap<String, Probe>,
    automatic: Option<Automatic>,
}

impl Network {
    pub fn open(
        selections: Vec<Selection>,
        lan: bool,
        tailnet: Option<(Option<String>, SocketAddrV4)>,
        identity: (&str, &str),
    ) -> io::Result<Self> {
        let tailnet_scope = tailnet.as_ref().and_then(|(name, _)| name.as_deref());
        if tailnet.is_some()
            && (selections.len() != 1 && tailnet_scope.is_none()
                || tailnet_scope
                    .is_some_and(|name| !selections.iter().any(|link| link.name == name)))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "select a configured interface for the tailnet directory",
            ));
        }
        let mut links = Vec::with_capacity(selections.len());
        for selection in selections {
            let endpoint = tailnet.as_ref().and_then(|(_, address)| {
                (tailnet_scope.is_none_or(|name| name == selection.name)).then_some(*address)
            });
            links.push(Link::open(selection, lan, endpoint, identity, None)?);
        }
        Ok(Self {
            links,
            registry: Registry::default(),
            probes: BTreeMap::new(),
            automatic: None,
        })
    }

    pub fn automatic(identity: (&str, &str), only: Option<Transport>) -> Self {
        Self {
            links: Vec::new(),
            registry: Registry::default(),
            probes: BTreeMap::new(),
            automatic: Some(Automatic::new(identity.1, only)),
        }
    }

    pub fn automatic_scopes(&self) -> Vec<Value> {
        self.automatic
            .as_ref()
            .map_or_else(Vec::new, |auto| auto.scopes(&self.links))
    }

    pub fn remote_frames(&self) -> Vec<Value> {
        let now = Instant::now();
        self.registry
            .routes()
            .filter_map(|route| {
                if self.links.iter().any(|link| link.identity.0 == route.peer) {
                    return None;
                }
                self.probes.get(&route.peer)?.frame(now)
            })
            .collect()
    }

    pub fn interfaces(&self) -> Vec<&str> {
        self.links.iter().map(Link::interface).collect()
    }

    pub fn address(&self) -> Option<SocketAddrV4> {
        self.links.first().map(Link::address)
    }

    pub fn listeners(&self) -> Vec<serde_json::Value> {
        self.links
            .iter()
            .map(|link| {
                serde_json::json!({
                    "interface": link.interface(), "address": link.address().to_string(),
                    "listening": link.listener.is_some(),
                })
            })
            .collect()
    }

    pub fn available(&self) -> bool {
        self.links.iter().all(Link::available)
    }

    pub fn peers(&self) -> Value {
        let mut report = self.registry.report();
        let now = Instant::now();
        if let Some(peers) = report.as_array_mut() {
            for peer in peers {
                let probe = peer["peer"].as_str().and_then(|id| self.probes.get(id));
                if self.automatic.is_none() {
                    if let Some(probe) = probe {
                        peer["telemetry"] = json!(probe.state);
                    }
                    continue;
                }
                peer["scope"] = peer["transport"].clone();
                peer["discovery"] = json!(match (peer["transport"].as_str(), probe) {
                    (None, _)
                    | (
                        _,
                        Some(Probe {
                            state: "rejected", ..
                        }),
                    ) => "rejected",
                    (Some("tailnet"), _)
                    | (
                        _,
                        Some(Probe {
                            cursor: Some(_), ..
                        }),
                    ) => "validated",
                    _ => "candidate",
                });
                peer["telemetry"] = telemetry(probe.and_then(|route| route.frame(now)).as_ref());
            }
        }
        report
    }

    pub fn has_viewer(&self) -> bool {
        self.links
            .iter()
            .any(|link| link.readers.iter().any(Reader::active))
    }

    pub fn has_subscriber(&self) -> bool {
        self.links.iter().any(|link| {
            link.readers
                .iter()
                .any(|reader| reader.subscribed && reader.active())
        })
    }

    pub fn update(&mut self, now: Instant) {
        self.registry.expire(now);
        if let Some(auto) = &mut self.automatic {
            auto.update(&mut self.links, &mut self.registry, now);
        }
        for link in &mut self.links {
            link.update(now, &mut self.registry);
            link.discovery(now, &mut self.registry);
        }
        self.poll_routes(now);
    }

    pub fn publish(&mut self, snapshot: Option<&Snapshot>) {
        for link in &mut self.links {
            link.publish(snapshot, &self.registry);
        }
    }

    fn poll_routes(&mut self, now: Instant) {
        self.probes.retain(|id, probe| {
            self.registry.selected(id).is_some_and(|route| {
                route.endpoint == probe.endpoint
                    && route.local == probe.local
                    && route.instance == probe.instance
            })
        });
        for advertisement in self.registry.routes().take(MAX_READERS) {
            let endpoint = advertisement.endpoint;
            let probe = self
                .probes
                .entry(advertisement.peer.clone())
                .or_insert_with(|| Probe {
                    bands: self.automatic.is_some(),
                    endpoint,
                    local: advertisement.local,
                    instance: advertisement.instance.clone(),
                    next: now,
                    delay: Duration::from_secs(1),
                    exchange: None,
                    state: "candidate",
                    latest: None,
                    cursor: None,
                });
            if now < probe.next {
                continue;
            }
            if probe.exchange.is_none() {
                let interface = self
                    .links
                    .iter()
                    .find(|link| link.automatic.is_some() && *link.address().ip() == probe.local)
                    .map(Link::interface);
                let request = if probe.bands { b"nxt2\n" } else { b"next\n" };
                match Exchange::start_on(probe.local, endpoint, request.to_vec(), now, interface) {
                    Ok(exchange) => probe.exchange = Some(exchange),
                    Err(_) => {
                        probe.complete(now, "unavailable");
                        continue;
                    }
                }
            }
            match probe.exchange.as_mut().unwrap().advance(now, 16_384) {
                Ok(None) => continue,
                Ok(Some(raw)) => {
                    if probe.bands && raw == b"reason=malformed" {
                        // A v1 broker rejects the extension. Retry once with its original
                        // vocabulary and remember the downgrade for this route instance.
                        probe.bands = false;
                        probe.exchange = None;
                        probe.next = now;
                        continue;
                    }
                    if let Some(frame) =
                        self.registry
                            .validate(&advertisement.peer, endpoint, &raw, probe.bands)
                        && (self.automatic.is_none() || frame["session"] == advertisement.instance)
                    {
                        probe.accept(frame, now);
                        probe.complete(now, "validated");
                    } else {
                        probe.latest = None;
                        probe.complete(now, "rejected");
                    }
                }
                Err(_) => probe.complete(now, "unavailable"),
            }
        }
    }
}

pub(super) struct Link {
    pub(super) selection: Selection,
    scope: Scope,
    listener: Option<TcpListener>,
    readers: Vec<Reader>,
    pub(super) next_check: Instant,
    lan: Option<(String, String)>,
    mdns: Option<Mdns>,
    tailnet_endpoint: Option<SocketAddrV4>,
    tailnet: Option<Directory>,
    pub(super) identity: (String, String),
    pub(super) automatic: Option<Transport>,
    pub(super) scope_key: String,
    pub(super) eligible: Vec<Ipv4Addr>,
}

impl Link {
    pub fn open(
        mut selection: Selection,
        lan: bool,
        tailnet_endpoint: Option<SocketAddrV4>,
        identity: (&str, &str),
        automatic: Option<Transport>,
    ) -> io::Result<Self> {
        let scope = selection.scope()?;
        let listener = bind(
            selection.address,
            automatic.map(|_| selection.name.as_str()),
        )?;
        if let SocketAddr::V4(address) = listener.local_addr()? {
            selection.address = address;
        }
        Ok(Self {
            selection,
            scope,
            listener: Some(listener),
            readers: Vec::new(),
            next_check: Instant::now(),
            lan: lan.then(|| (identity.0.into(), identity.1.into())),
            mdns: None,
            tailnet_endpoint,
            tailnet: None,
            identity: (identity.0.into(), identity.1.into()),
            automatic,
            scope_key: String::new(),
            eligible: Vec::new(),
        })
    }

    pub fn interface(&self) -> &str {
        &self.selection.name
    }

    pub fn address(&self) -> SocketAddrV4 {
        self.selection.address
    }

    pub fn available(&self) -> bool {
        self.listener.is_some()
            && (self.lan.is_none() || self.mdns.is_some())
            && (self.tailnet_endpoint.is_none()
                || self
                    .tailnet
                    .as_ref()
                    .is_some_and(|directory| directory.healthy))
    }

    fn update(&mut self, now: Instant, registry: &mut Registry) {
        if self.automatic == Some(Transport::Tailnet) {
            self.readers
                .retain(|reader| self.eligible.binary_search(&reader.remote).is_ok());
        }
        if now >= self.next_check {
            self.next_check = now + INTERFACE_CHECK;
            match self.selection.scope() {
                Ok(scope) => {
                    self.scope = scope;
                    let local = *self.selection.address.ip();
                    let tailnet = self.tailnet_endpoint.is_some();
                    self.readers.retain(|reader| {
                        if self.automatic == Some(Transport::Tailnet) {
                            self.eligible.binary_search(&reader.remote).is_ok()
                        } else {
                            scope.allows(reader.remote)
                                || (tailnet && tailnet::allowed(scope, local, reader.remote))
                        }
                    });
                    if self.listener.is_none() {
                        self.listener = bind(
                            self.selection.address,
                            self.automatic.map(|_| self.selection.name.as_str()),
                        )
                        .ok();
                    }
                    if self.listener.is_some() {
                        if let (None, Some((peer, instance))) = (&self.mdns, &self.lan) {
                            self.mdns = Mdns::open(
                                self.selection.address,
                                peer.clone(),
                                instance.clone(),
                                self.automatic.map(|_| self.selection.name.as_str()),
                            )
                            .ok();
                        }
                        if let (None, Some(endpoint)) = (&self.tailnet, self.tailnet_endpoint) {
                            self.tailnet = Some(Directory::new(
                                endpoint,
                                self.selection.address,
                                self.identity.0.clone(),
                                self.identity.1.clone(),
                            ));
                        }
                    }
                }
                Err(_) => {
                    self.listener = None;
                    self.readers.clear();
                    self.mdns = None;
                    registry.withdraw(Transport::Lan, *self.selection.address.ip());
                    self.tailnet = None;
                    registry.withdraw(Transport::Tailnet, *self.selection.address.ip());
                }
            }
        }
        if let Some(listener) = &self.listener {
            for _ in self.readers.len()..MAX_READERS {
                let Ok((stream, SocketAddr::V4(remote))) = listener.accept() else {
                    break;
                };
                let allowed = if self.automatic == Some(Transport::Tailnet) {
                    self.eligible.binary_search(remote.ip()).is_ok()
                } else {
                    self.scope.allows(*remote.ip())
                        || (self.tailnet_endpoint.is_some()
                            && tailnet::allowed(
                                self.scope,
                                *self.selection.address.ip(),
                                *remote.ip(),
                            ))
                };
                if allowed && let Ok(reader) = Reader::new(stream, *remote.ip(), now) {
                    self.readers.push(reader);
                }
            }
        }
        let identity = self.automatic.map(|_| &self.identity);
        self.readers
            .retain_mut(|reader| reader.receive(now, identity).unwrap_or(false));
    }

    fn discovery(&mut self, now: Instant, registry: &mut Registry) {
        if let Some(mdns) = self.mdns.as_mut()
            && mdns.tick(self.scope, registry, now).is_err()
        {
            self.mdns = None;
            registry.withdraw(Transport::Lan, *self.selection.address.ip());
        }
        if let Some(directory) = self.tailnet.as_mut() {
            directory.tick(self.scope, registry, now);
        }
    }

    pub fn publish(&mut self, snapshot: Option<&Snapshot>, registry: &Registry) {
        let frame = match (self.automatic, snapshot) {
            (Some(_), Some(snapshot)) => {
                let mut value = serde_json::from_slice::<Value>(&snapshot.encode(&[true; 3]))
                    .expect("validated snapshot");
                value["peer"] = json!(self.identity.0);
                value["session"] = json!(self.identity.1);
                Some(format!("{value}\n").into_bytes())
            }
            _ => None,
        };
        self.readers.retain_mut(|reader| {
            let permitted = self.automatic.is_none_or(|transport| {
                registry.routes().any(|route| {
                    route.transport == transport
                        && route.local == *self.selection.address.ip()
                        && *route.endpoint.ip() == reader.remote
                })
            });
            (permitted || reader.last.is_none())
                && reader
                    .publish(snapshot.filter(|_| permitted), frame.as_deref())
                    .unwrap_or(false)
        });
    }
}

struct Probe {
    bands: bool,
    endpoint: SocketAddrV4,
    local: Ipv4Addr,
    instance: String,
    next: Instant,
    delay: Duration,
    exchange: Option<Exchange>,
    state: &'static str,
    latest: Option<(Value, Instant)>,
    cursor: Option<(String, u64)>,
}

impl Probe {
    fn accept(&mut self, frame: Value, now: Instant) -> bool {
        let session = frame["session"].as_str().expect("validated frame session");
        let sequence = frame["seq"].as_u64().expect("validated frame sequence");
        if self
            .cursor
            .as_ref()
            .is_some_and(|(previous, seen)| previous == session && sequence <= *seen)
        {
            return false;
        }
        self.cursor = Some((session.to_owned(), sequence));
        self.latest = Some((frame, now));
        true
    }

    fn frame(&self, now: Instant) -> Option<Value> {
        let (value, received) = self.latest.as_ref()?;
        let elapsed = now.saturating_duration_since(*received).as_millis() as u64;
        if elapsed >= EXPIRE_MS {
            return None;
        }
        let mut value = value.clone();
        let providers = value["providers"].as_object_mut()?;
        providers.retain(|_, provider| {
            let age = provider["age_ms"].as_u64().unwrap_or(EXPIRE_MS) + elapsed;
            provider["age_ms"] = json!(age);
            age < EXPIRE_MS
        });
        Some(value)
    }

    fn complete(&mut self, now: Instant, state: &'static str) {
        self.state = state;
        self.exchange = None;
        let jitter = Duration::from_millis(u64::from(self.endpoint.ip().octets()[3]) * 2);
        self.next =
            now + if state == "validated" {
                Duration::from_secs(5)
            } else {
                self.delay
            } + jitter;
        self.delay = if state == "validated" {
            Duration::from_secs(1)
        } else {
            (self.delay * 2).min(Duration::from_secs(30))
        };
    }
}

fn telemetry(frame: Option<&Value>) -> Value {
    let Some(frame) = frame else {
        return json!({"state":"unavailable","reason":"no-usable-measurements"});
    };
    let youngest = frame["providers"]
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::values)
        .filter(|provider| provider.as_object().is_some_and(|fields| fields.len() > 1))
        .filter_map(|provider| provider["age_ms"].as_u64())
        .min();
    match youngest {
        Some(age) if age <= 15_000 => json!({"state":"reporting","age_ms":age}),
        Some(age) => json!({"state":"stale","age_ms":age}),
        None => json!({"state":"unavailable","reason":"empty-provider"}),
    }
}

fn bind(address: SocketAddrV4, interface: Option<&str>) -> io::Result<TcpListener> {
    let listener = if let Some(interface) = interface {
        // SAFETY: socket creates a descriptor without accessing caller storage.
        let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: transfer the newly created descriptor into an owning wrapper.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        bind_interface(fd.as_raw_fd(), interface)?;
        let raw = super::dial::address(address);
        // SAFETY: the descriptor and IPv4 address live through the system calls.
        let result = unsafe {
            libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) < 0
                || libc::bind(
                    fd.as_raw_fd(),
                    (&raw as *const libc::sockaddr_in).cast(),
                    std::mem::size_of_val(&raw) as libc::socklen_t,
                ) < 0
                || libc::listen(fd.as_raw_fd(), MAX_READERS as libc::c_int) < 0
        };
        if result {
            return Err(io::Error::last_os_error());
        }
        TcpListener::from(fd)
    } else {
        TcpListener::bind(address)?
    };
    listener.set_nonblocking(true)?;
    Ok(listener)
}

struct Reader {
    socket: BufReader<TcpStream>,
    remote: Ipv4Addr,
    input: Vec<u8>,
    output: Vec<u8>,
    sent: usize,
    last: Option<u64>,
    next: bool,
    bands: bool,
    subscribed: bool,
    closing: bool,
    deadline: Instant,
}

impl Reader {
    fn new(socket: TcpStream, remote: Ipv4Addr, now: Instant) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        socket.set_nodelay(true)?;
        Ok(Self {
            socket: BufReader::with_capacity(64, socket),
            remote,
            input: Vec::new(),
            output: Vec::new(),
            sent: 0,
            last: None,
            next: false,
            bands: false,
            subscribed: false,
            closing: false,
            deadline: now + REQUEST_TIMEOUT,
        })
    }

    fn active(&self) -> bool {
        !self.closing && (self.next || self.last.is_some())
    }

    fn receive(&mut self, now: Instant, identity: Option<&(String, String)>) -> io::Result<bool> {
        if now >= self.deadline {
            return Ok(false);
        }
        if self.output.is_empty() && !self.next {
            match self.socket.fill_buf() {
                Ok([]) => return Ok(false),
                Ok(input) => {
                    let end = input.iter().position(|byte| *byte == b'\n');
                    let count = end.map_or(input.len(), |index| index + 1);
                    self.input.extend_from_slice(&input[..count]);
                    self.socket.consume(count);
                    if end.is_some() && (self.input == b"next\n" || self.input == b"nxt2\n") {
                        self.bands = self.input == b"nxt2\n";
                        self.next = true;
                        // A second request distinguishes a viewer from a discovery probe.
                        self.subscribed |= self.last.is_some();
                        self.input.clear();
                        self.deadline = now + REQUEST_TIMEOUT;
                    } else if let Some((peer, session)) = identity
                        && end.is_some()
                        && self.input == b"identity\n"
                    {
                        let frame = json!({"version":1,"peer":peer,"session":session,"seq":0,"providers":{}});
                        self.output = format!("{frame}\n").into_bytes();
                        self.closing = true;
                    } else if end.is_some()
                        || self.input.len() >= if identity.is_some() { 9 } else { 5 }
                    {
                        self.output = b"reason=malformed\n".to_vec();
                        self.closing = true;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }

    fn publish(&mut self, snapshot: Option<&Snapshot>, scoped: Option<&[u8]>) -> io::Result<bool> {
        if let Some(snapshot) =
            snapshot.filter(|snapshot| self.next && self.last != Some(snapshot.sequence()))
        {
            self.output = scoped.map_or_else(|| snapshot.encode(&[true; 3]), <[u8]>::to_vec);
            if !self.bands {
                super::sampler::legacy_pressure(&mut self.output);
            }
            self.last = Some(snapshot.sequence());
            self.next = false;
        }
        if !self.output.is_empty() {
            match self.socket.get_mut().write(&self.output[self.sent..]) {
                Ok(0) => return Ok(false),
                Ok(count) => self.sent += count,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
                Err(error) => return Err(error),
            }
            if self.sent == self.output.len() {
                self.output.clear();
                self.sent = 0;
                if self.closing {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_does_not_stop_a_real_zero_from_aging_or_expiring() {
        let now = Instant::now();
        let mut probe = Probe {
            bands: false,
            endpoint: "127.0.0.1:43111".parse().unwrap(),
            local: Ipv4Addr::LOCALHOST,
            instance: "e40a491c-ade4-4410-b2c6-244dd561e208".to_owned(),
            next: now,
            delay: Duration::from_secs(1),
            exchange: None,
            state: "candidate",
            latest: None,
            cursor: None,
        };
        let frame = json!({
            "session": probe.instance,
            "seq": 1,
            "providers": {"ops-mon": {"age_ms": 1, "cpu_percent": 0}}
        });
        assert!(probe.accept(frame.clone(), now));
        assert!(!probe.accept(frame, now + Duration::from_secs(15)));
        let aged = probe.frame(now + Duration::from_secs(15)).unwrap();
        assert_eq!(aged["providers"]["ops-mon"]["cpu_percent"], 0);
        assert_eq!(telemetry(Some(&aged))["state"], "stale");
        assert!(probe.frame(now + Duration::from_secs(60)).is_none());
    }
}
