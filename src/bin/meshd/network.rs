use super::dial::Exchange;
use super::mdns::Mdns;
use super::registry::{Registry, Transport};
use super::sampler::Snapshot;
use super::tailnet::{self, Directory};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::time::{Duration, Instant};

const MAX_READERS: usize = 16;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const INTERFACE_CHECK: Duration = Duration::from_secs(1);

pub struct Selection {
    pub name: String,
    pub address: SocketAddrV4,
}

impl Selection {
    pub fn scope(&self) -> io::Result<Scope> {
        let wanted = *self.address.ip();
        if wanted.is_unspecified() || wanted.is_multicast() || wanted.is_broadcast() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "mesh requires an explicit unicast interface address",
            ));
        }
        let mut list = std::ptr::null_mut();
        // SAFETY: getifaddrs initializes list. Hold the returned list until all entries have been read.
        if unsafe { libc::getifaddrs(&mut list) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let mut next = list;
        let mut result = None;
        // SAFETY: every next pointer belongs to the list until freeifaddrs below.
        unsafe {
            while let Some(item) = next.as_ref() {
                next = item.ifa_next;
                if item.ifa_addr.is_null()
                    || item.ifa_netmask.is_null()
                    || item.ifa_flags & libc::IFF_UP as libc::c_uint == 0
                    || (*item.ifa_addr).sa_family as libc::c_int != libc::AF_INET
                    || CStr::from_ptr(item.ifa_name).to_bytes() != self.name.as_bytes()
                {
                    continue;
                }
                let address = ipv4(item.ifa_addr);
                let mask = ipv4(item.ifa_netmask);
                if address == wanted && !mask.is_unspecified() {
                    result = Some(Scope { address, mask });
                    break;
                }
            }
            libc::freeifaddrs(list);
        }
        result.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                "selected meshd address is not active on the named interface",
            )
        })
    }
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
            links.push(Link::open(selection, lan, endpoint, identity)?);
        }
        Ok(Self {
            links,
            registry: Registry::default(),
            probes: BTreeMap::new(),
        })
    }

    pub fn interfaces(&self) -> Vec<&str> {
        self.links.iter().map(Link::interface).collect()
    }

    pub fn address(&self) -> SocketAddrV4 {
        self.links[0].address()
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

    pub fn peers(&self) -> serde_json::Value {
        let mut report = self.registry.report();
        if let Some(peers) = report.as_array_mut() {
            for peer in peers {
                if let Some(probe) = peer["peer"].as_str().and_then(|id| self.probes.get(id)) {
                    peer["telemetry"] = serde_json::json!(probe.state);
                }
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
        for link in &mut self.links {
            link.update(now, &mut self.registry);
            link.discovery(now, &mut self.registry);
        }
        self.poll_routes(now);
    }

    pub fn publish(&mut self, snapshot: Option<&Snapshot>) {
        for link in &mut self.links {
            link.publish(snapshot);
        }
    }

    fn poll_routes(&mut self, now: Instant) {
        self.probes.retain(|id, probe| {
            self.registry
                .selected(id)
                .is_some_and(|route| route.endpoint == probe.endpoint && route.local == probe.local)
        });
        for advertisement in self.registry.routes().take(MAX_READERS) {
            let endpoint = advertisement.endpoint;
            let probe = self
                .probes
                .entry(advertisement.peer.clone())
                .or_insert(Probe {
                    endpoint,
                    local: advertisement.local,
                    next: now,
                    exchange: None,
                    state: "unverified",
                });
            if now < probe.next {
                continue;
            }
            if probe.exchange.is_none() {
                match Exchange::start(probe.local, endpoint, b"next\n".to_vec(), now) {
                    Ok(exchange) => probe.exchange = Some(exchange),
                    Err(_) => {
                        probe.state = "unavailable";
                        probe.next = now + Duration::from_secs(5);
                        continue;
                    }
                }
            }
            match probe
                .exchange
                .as_mut()
                .expect("probe just started")
                .advance(now, 16_384)
            {
                Ok(None) => continue,
                Ok(Some(raw)) => {
                    probe.state = if self.registry.validate(&advertisement.peer, endpoint, &raw) {
                        "validated"
                    } else {
                        "rejected"
                    };
                }
                Err(_) => probe.state = "unavailable",
            }
            probe.exchange = None;
            probe.next = now + Duration::from_secs(5);
        }
    }
}

struct Link {
    selection: Selection,
    scope: Scope,
    listener: Option<TcpListener>,
    readers: Vec<Reader>,
    next_check: Instant,
    lan: Option<(String, String)>,
    mdns: Option<Mdns>,
    tailnet_endpoint: Option<SocketAddrV4>,
    tailnet: Option<Directory>,
    identity: (String, String),
}

impl Link {
    pub fn open(
        mut selection: Selection,
        lan: bool,
        tailnet_endpoint: Option<SocketAddrV4>,
        identity: (&str, &str),
    ) -> io::Result<Self> {
        let scope = selection.scope()?;
        let listener = bind(selection.address)?;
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
        if now >= self.next_check {
            self.next_check = now + INTERFACE_CHECK;
            match self.selection.scope() {
                Ok(scope) => {
                    self.scope = scope;
                    let local = *self.selection.address.ip();
                    let tailnet = self.tailnet_endpoint.is_some();
                    self.readers.retain(|reader| {
                        scope.allows(reader.remote)
                            || (tailnet && tailnet::allowed(scope, local, reader.remote))
                    });
                    if self.listener.is_none() {
                        self.listener = bind(self.selection.address).ok();
                    }
                    if self.listener.is_some() {
                        if let (None, Some((peer, instance))) = (&self.mdns, &self.lan) {
                            self.mdns =
                                Mdns::open(self.selection.address, peer.clone(), instance.clone())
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
                if (self.scope.allows(*remote.ip())
                    || (self.tailnet_endpoint.is_some()
                        && tailnet::allowed(
                            self.scope,
                            *self.selection.address.ip(),
                            *remote.ip(),
                        )))
                    && let Ok(reader) = Reader::new(stream, *remote.ip(), now)
                {
                    self.readers.push(reader);
                }
            }
        }
        self.readers
            .retain_mut(|reader| reader.receive(now).unwrap_or(false));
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

    pub fn publish(&mut self, snapshot: Option<&Snapshot>) {
        self.readers
            .retain_mut(|reader| reader.publish(snapshot).unwrap_or(false));
    }
}

struct Probe {
    endpoint: SocketAddrV4,
    local: Ipv4Addr,
    next: Instant,
    exchange: Option<Exchange>,
    state: &'static str,
}

fn bind(address: SocketAddrV4) -> io::Result<TcpListener> {
    let listener = TcpListener::bind(address)?;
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
            subscribed: false,
            closing: false,
            deadline: now + REQUEST_TIMEOUT,
        })
    }

    fn active(&self) -> bool {
        !self.closing && (self.next || self.last.is_some())
    }

    fn receive(&mut self, now: Instant) -> io::Result<bool> {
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
                    if end.is_some() && self.input == b"next\n" {
                        self.next = true;
                        // A second request distinguishes a viewer from a discovery probe.
                        self.subscribed |= self.last.is_some();
                        self.input.clear();
                        self.deadline = now + REQUEST_TIMEOUT;
                    } else if end.is_some() || self.input.len() >= 5 {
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

    fn publish(&mut self, snapshot: Option<&Snapshot>) -> io::Result<bool> {
        if let Some(snapshot) =
            snapshot.filter(|snapshot| self.next && self.last != Some(snapshot.sequence()))
        {
            self.output = snapshot.encode(&[true; 3]);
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
