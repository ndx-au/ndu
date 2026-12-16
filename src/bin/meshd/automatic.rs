use super::dial::Exchange;
use super::discovery::{PORT, scoped_id, seed};
use super::lan::{self, Lan};
use super::network::{Link, Selection};
use super::registry::{Advertisement, Registry, Transport, summary};
use super::tailnet::Status;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

struct Refresh<T> {
    next: Instant,
    delay: Duration,
    worker: Option<Receiver<T>>,
}

impl<T: Send + 'static> Refresh<T> {
    fn new() -> Self {
        Self {
            next: Instant::now(),
            delay: Duration::from_secs(1),
            worker: None,
        }
    }

    fn poll(&mut self, now: Instant, work: fn() -> T) -> Option<T> {
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(value) => {
                    self.worker = None;
                    return Some(value);
                }
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.next = now + Duration::from_secs(5);
                }
            }
        }
        if now >= self.next {
            let (sender, receiver) = mpsc::sync_channel(1);
            if std::thread::Builder::new()
                .spawn(move || {
                    let _ = sender.send(work());
                })
                .is_ok()
            {
                self.worker = Some(receiver);
            } else {
                self.next = now + Duration::from_secs(5);
            }
        }
        None
    }

    fn schedule(&mut self, now: Instant, healthy: bool, interval: Duration) {
        self.next = now + if healthy { interval } else { self.delay };
        self.delay = if healthy {
            Duration::from_secs(1)
        } else {
            (self.delay * 2).min(Duration::from_secs(30))
        };
    }
}

pub struct Automatic {
    only: Option<Transport>,
    seed: Option<String>,
    session: String,
    generation: u64,
    lan_refresh: Refresh<Option<Lan>>,
    lan: Option<Lan>,
    lan_reason: &'static str,
    tailnet_refresh: Refresh<Result<Status, &'static str>>,
    tailnet: Option<Status>,
    tailnet_reason: &'static str,
    candidates: BTreeMap<Ipv4Addr, Candidate>,
    disabled: bool,
    next_bind: BTreeMap<Transport, Instant>,
}

impl Automatic {
    pub fn new(session: &str, only: Option<Transport>) -> Self {
        Self {
            only,
            seed: seed().ok(),
            session: session.to_owned(),
            generation: 0,
            lan_refresh: Refresh::new(),
            lan: None,
            lan_reason: "lan-identifying",
            tailnet_refresh: Refresh::new(),
            tailnet: None,
            tailnet_reason: "tailnet-identifying",
            candidates: BTreeMap::new(),
            disabled: false,
            next_bind: BTreeMap::new(),
        }
    }

    pub fn update(&mut self, links: &mut Vec<Link>, registry: &mut Registry, now: Instant) {
        if let Some(reason) = lan::disabled_reason() {
            self.disabled = true;
            links.clear();
            *registry = Registry::default();
            self.tailnet = None;
            self.lan = None;
            self.candidates.clear();
            self.next_bind.clear();
            self.tailnet_reason = reason;
            self.lan_reason = reason;
            return;
        }
        if self.disabled {
            self.disabled = false;
            self.lan_refresh = Refresh::new();
            self.tailnet_refresh = Refresh::new();
        }
        if self.seed.is_none() {
            self.lan_reason = "mesh-identity-unavailable";
            self.tailnet_reason = "mesh-identity-unavailable";
            return;
        }
        if self.only != Some(Transport::Tailnet)
            && let Some(lan) = self.lan_refresh.poll(now, lan::current)
        {
            self.lan = lan;
            self.lan_refresh.schedule(now, true, Duration::from_secs(1));
        }
        if self.only == Some(Transport::Lan) {
            self.tailnet_reason = "excluded-by-mode";
        } else if let Some(status) = self.tailnet_refresh.poll(now, Status::read) {
            self.tailnet_refresh
                .schedule(now, status.is_ok(), Duration::from_secs(5));
            self.tailnet = match status {
                Ok(status) => {
                    self.tailnet_reason = "tailnet-eligible";
                    Some(status)
                }
                Err(reason) => {
                    self.tailnet_reason = reason;
                    None
                }
            };
        }

        let lan_target = self.lan.as_ref().and_then(|lan| {
            self.lan_reason = match lan::decision(&lan.key) {
                "allow" => return Some((lan.key.clone(), lan.selection.clone())),
                "deny" => "lan-denied",
                _ => "lan-consent-required",
            };
            None
        });
        if self.only == Some(Transport::Tailnet) {
            self.lan_reason = "excluded-by-mode";
        } else if self.lan.is_none() {
            self.lan_reason = "lan-unidentified";
        }
        if let Some((key, selection)) = lan_target {
            let lan = self.configure(links, registry, Transport::Lan, &key, &selection, now);
            self.lan_reason = if lan.is_some() {
                "lan-approved"
            } else {
                "lan-listener-unavailable"
            };
        } else {
            remove_link(links, registry, Transport::Lan);
        }

        if let Some((key, selection, peers)) = self.tailnet.as_ref().map(|status| {
            (
                status.scope.clone(),
                status.selection.clone(),
                status.peers.clone(),
            )
        }) {
            if let Some(link) =
                self.configure(links, registry, Transport::Tailnet, &key, &selection, now)
            {
                self.tailnet_reason = "tailnet-eligible";
                link.eligible.clone_from(&peers);
                let own = link.identity.0.clone();
                self.poll_candidates(registry, &selection, &peers, &own, now);
            } else {
                self.tailnet_reason = "tailnet-listener-unavailable";
                self.candidates.clear();
            }
        } else {
            remove_link(links, registry, Transport::Tailnet);
            self.candidates.clear();
        }
    }

    fn configure<'a>(
        &mut self,
        links: &'a mut Vec<Link>,
        registry: &mut Registry,
        transport: Transport,
        key: &str,
        selection: &Selection,
        now: Instant,
    ) -> Option<&'a mut Link> {
        let previous = links
            .iter()
            .position(|link| link.automatic == Some(transport));
        if let Some(index) = previous {
            if links[index].scope_key == key
                && &links[index].selection == selection
                && selection.scope().is_ok()
            {
                return links.get_mut(index);
            }
            remove_link(links, registry, transport);
        }
        if transport == Transport::Tailnet {
            self.candidates.clear();
        }
        if self
            .next_bind
            .get(&transport)
            .is_some_and(|deadline| now < *deadline)
        {
            return None;
        }
        self.next_bind
            .insert(transport, now + Duration::from_secs(1));
        let seed = self.seed.as_ref()?;
        self.generation = self.generation.wrapping_add(1);
        let peer = scoped_id(seed, transport.name(), key);
        let session = scoped_id(&self.session, &self.generation.to_string(), key);
        let mut link = Link::open(
            selection.clone(),
            transport == Transport::Lan,
            None,
            (&peer, &session),
            Some(transport),
        )
        .ok()?;
        link.automatic = Some(transport);
        link.scope_key = key.to_owned();
        link.next_check = now;
        links.push(link);
        links.last_mut()
    }

    fn poll_candidates(
        &mut self,
        registry: &mut Registry,
        selection: &Selection,
        peers: &[Ipv4Addr],
        own: &str,
        now: Instant,
    ) {
        let local = *selection.address.ip();
        self.candidates.retain(|address, _| {
            let eligible = peers.binary_search(address).is_ok();
            if !eligible {
                registry.withdraw_route(Transport::Tailnet, local, *address);
            }
            eligible
        });
        for &address in peers {
            self.candidates
                .entry(address)
                .or_insert_with(|| Candidate::new(now));
        }
        let mut capacity = 16usize.saturating_sub(
            self.candidates
                .values()
                .filter(|candidate| candidate.exchange.is_some())
                .count(),
        );
        for (&address, candidate) in &mut self.candidates {
            if now < candidate.next {
                continue;
            }
            let endpoint = SocketAddrV4::new(address, PORT);
            if candidate.exchange.is_none() {
                if capacity == 0 {
                    continue;
                }
                let opened = Exchange::start_on(
                    local,
                    endpoint,
                    b"identity\n".to_vec(),
                    now,
                    Some(&selection.name),
                );
                match opened {
                    Ok(exchange) => {
                        candidate.exchange = Some(exchange);
                        capacity -= 1;
                    }
                    Err(_) => {
                        candidate.complete(false, address, now);
                        registry.withdraw_route(Transport::Tailnet, local, address);
                        continue;
                    }
                }
            }
            let result = candidate.exchange.as_mut().unwrap().advance(now, 16_384);
            let response = match result {
                Ok(None) => continue,
                Ok(Some(raw)) => summary(&raw).filter(|frame| {
                    frame["peer"] != own
                        && frame["seq"] == 0
                        && frame["providers"]
                            .as_object()
                            .is_some_and(serde_json::Map::is_empty)
                }),
                Err(_) => None,
            };
            let identity = response
                .as_ref()
                .and_then(|frame| Some((frame["peer"].as_str()?, frame["session"].as_str()?)));
            if let Some((peer, instance)) = identity {
                if candidate
                    .identity
                    .as_ref()
                    .is_some_and(|prior| prior.0 != peer || prior.1 != instance)
                {
                    registry.withdraw_route(Transport::Tailnet, local, address);
                }
                registry.update(
                    Advertisement {
                        transport: Transport::Tailnet,
                        peer: peer.into(),
                        instance: instance.into(),
                        endpoint,
                        local,
                    },
                    Duration::from_secs(15),
                    now,
                );
                candidate.identity = Some((peer.into(), instance.into()));
            } else {
                registry.withdraw_route(Transport::Tailnet, local, address);
                candidate.identity = None;
            }
            candidate.complete(identity.is_some(), address, now);
        }
    }

    pub fn scopes(&self, links: &[Link]) -> Vec<Value> {
        let listening = |transport| {
            if links
                .iter()
                .any(|link| link.automatic == Some(transport) && link.available())
            {
                "active"
            } else {
                "inactive"
            }
        };
        vec![
            json!({"kind":"tailnet", "listening":listening(Transport::Tailnet), "reason":self.tailnet_reason,
                "routes": {
                    "candidate": self.candidates.values().filter(|candidate| candidate.state == "candidate").count(),
                    "validated": self.candidates.values().filter(|candidate| candidate.state == "validated").count(),
                    "rejected": self.candidates.values().filter(|candidate| candidate.state == "rejected").count(),
                }
            }),
            json!({"kind":"lan", "listening":listening(Transport::Lan), "reason":self.lan_reason, "scope":self.lan.as_ref().map(|lan| &lan.key)}),
        ]
    }
}

fn remove_link(links: &mut Vec<Link>, registry: &mut Registry, transport: Transport) {
    links.retain(|link| {
        if link.automatic != Some(transport) {
            return true;
        }
        registry.withdraw(transport, *link.address().ip());
        false
    });
}

struct Candidate {
    identity: Option<(String, String)>,
    exchange: Option<Exchange>,
    next: Instant,
    delay: Duration,
    state: &'static str,
}

impl Candidate {
    fn new(now: Instant) -> Self {
        Self {
            identity: None,
            exchange: None,
            next: now,
            delay: Duration::from_secs(1),
            state: "candidate",
        }
    }

    fn complete(&mut self, validated: bool, address: Ipv4Addr, now: Instant) {
        self.state = if validated { "validated" } else { "rejected" };
        self.exchange = None;
        let jitter = Duration::from_millis(u64::from(address.octets()[3]) * 2);
        self.next =
            now + if validated {
                Duration::from_secs(5)
            } else {
                self.delay
            } + jitter;
        self.delay = if validated {
            Duration::from_secs(1)
        } else {
            (self.delay * 2).min(Duration::from_secs(30))
        };
    }
}
