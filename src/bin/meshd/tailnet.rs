use super::dial::Exchange;
use super::network::Scope;
use super::registry::{Advertisement, Registry, Transport};
use serde::Deserialize;
use serde_json::json;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

pub struct Directory {
    endpoint: SocketAddrV4,
    local: SocketAddrV4,
    peer: String,
    instance: String,
    next: Instant,
    exchange: Option<Exchange>,
    delay: Duration,
    pub healthy: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    version: u32,
    participants: Vec<Participant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Participant {
    peer: String,
    instance: String,
    endpoint: SocketAddrV4,
    reachable: bool,
    ttl_seconds: u32,
}

impl Directory {
    pub fn new(
        endpoint: SocketAddrV4,
        local: SocketAddrV4,
        peer: String,
        instance: String,
    ) -> Self {
        Self {
            endpoint,
            local,
            peer,
            instance,
            next: Instant::now(),
            exchange: None,
            delay: Duration::from_secs(1),
            healthy: false,
        }
    }

    pub fn tick(&mut self, scope: Scope, registry: &mut Registry, now: Instant) {
        if now < self.next {
            return;
        }
        match self.poll(scope, registry, now) {
            Ok(false) => (),
            Ok(true) => {
                self.healthy = true;
                self.delay = Duration::from_secs(1);
                self.next = now + Duration::from_secs(5);
                self.exchange = None;
            }
            Err(_) => {
                self.healthy = false;
                self.next = now + self.delay;
                self.delay = (self.delay * 2).min(Duration::from_secs(30));
                self.exchange = None;
            }
        }
    }

    fn poll(&mut self, scope: Scope, registry: &mut Registry, now: Instant) -> io::Result<bool> {
        if self.exchange.is_none() {
            if !allowed(scope, *self.local.ip(), *self.endpoint.ip()) || self.endpoint.port() == 0 {
                return Err(io::Error::other("out-of-scope tailnet directory"));
            }
            let request = json!({"version": 1, "op": "participants", "advertise": {
                "peer": self.peer, "instance": self.instance, "endpoint": self.local.to_string(),
            }});
            self.exchange = Some(Exchange::start(
                *self.local.ip(),
                self.endpoint,
                format!("{request}\n").into_bytes(),
                now,
            )?);
        }
        let Some(raw) = self
            .exchange
            .as_mut()
            .expect("exchange just started")
            .advance(now, 16_384)?
        else {
            return Ok(false);
        };
        let reply: Response = serde_json::from_slice(&raw).map_err(io::Error::other)?;
        if reply.version != 1 || reply.participants.len() > 64 {
            return Err(io::Error::other(
                "unsupported or oversized tailnet directory response",
            ));
        }
        for participant in reply.participants {
            if participant.peer != self.peer
                && participant.reachable
                && allowed(scope, *self.local.ip(), *participant.endpoint.ip())
            {
                registry.update(
                    Advertisement {
                        transport: Transport::Tailnet,
                        peer: participant.peer,
                        instance: participant.instance,
                        endpoint: participant.endpoint,
                        local: *self.local.ip(),
                    },
                    Duration::from_secs(u64::from(participant.ttl_seconds.min(15))),
                    now,
                );
            }
        }
        Ok(true)
    }
}

pub fn allowed(scope: Scope, local: Ipv4Addr, remote: Ipv4Addr) -> bool {
    if local.is_loopback() {
        return remote.is_loopback() && scope.allows(remote);
    }
    fn is_tailnet(address: Ipv4Addr) -> bool {
        let bytes = address.octets();
        bytes[0] == 100 && (64..=127).contains(&bytes[1])
    }
    is_tailnet(local) && is_tailnet(remote)
}
