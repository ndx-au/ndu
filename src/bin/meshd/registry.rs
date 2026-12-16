use ndx_dev_utils::mesh::decode_summary;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

const MAX_ADVERTISEMENTS: usize = 64;
const MAX_TTL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Transport {
    Tailnet,
    Lan,
}

impl Transport {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tailnet => "tailnet",
            Self::Lan => "lan",
        }
    }
}

#[derive(Clone)]
pub struct Advertisement {
    pub transport: Transport,
    pub peer: String,
    pub instance: String,
    pub endpoint: SocketAddrV4,
    pub local: Ipv4Addr,
}

struct Route {
    advertisements: Vec<(Advertisement, Instant)>,
}

#[derive(Default)]
pub struct Registry {
    peers: BTreeMap<String, Route>,
}

impl Registry {
    pub fn update(&mut self, advertisement: Advertisement, ttl: Duration, now: Instant) {
        self.expire(now);
        if !valid_id(&advertisement.peer)
            || !valid_id(&advertisement.instance)
            || advertisement.endpoint.port() == 0
        {
            return;
        }
        let count: usize = self
            .peers
            .values()
            .map(|route| route.advertisements.len())
            .sum();
        let Some(route) = self.peers.get_mut(&advertisement.peer) else {
            if ttl.is_zero() || count >= MAX_ADVERTISEMENTS {
                return;
            }
            self.peers.insert(
                advertisement.peer.clone(),
                Route {
                    advertisements: vec![(advertisement, now + ttl.min(MAX_TTL))],
                },
            );
            return;
        };
        let identity = |current: &Advertisement| {
            current.transport == advertisement.transport
                && current.endpoint == advertisement.endpoint
                && current.instance == advertisement.instance
                && current.local == advertisement.local
        };
        if ttl.is_zero() {
            route
                .advertisements
                .retain(|(current, _)| !identity(current));
            self.peers
                .retain(|_, route| !route.advertisements.is_empty());
        } else if let Some((_, expires)) = route
            .advertisements
            .iter_mut()
            .find(|(current, _)| identity(current))
        {
            *expires = now + ttl.min(MAX_TTL);
        } else if count < MAX_ADVERTISEMENTS {
            route
                .advertisements
                .push((advertisement, now + ttl.min(MAX_TTL)));
        }
    }

    pub fn withdraw(&mut self, transport: Transport, local: Ipv4Addr) {
        self.peers.retain(|_, route| {
            route
                .advertisements
                .retain(|(item, _)| item.transport != transport || item.local != local);
            !route.advertisements.is_empty()
        });
    }

    pub fn expire(&mut self, now: Instant) {
        self.peers.retain(|_, route| {
            route.advertisements.retain(|(_, expires)| *expires > now);
            !route.advertisements.is_empty()
        });
    }

    pub fn selected(&self, peer: &str) -> Option<&Advertisement> {
        let route = self.peers.get(peer)?;
        if conflict(route) {
            return None;
        }
        route
            .advertisements
            .iter()
            .map(|(route, _)| route)
            .min_by_key(|route| (route.transport, route.endpoint, route.local))
    }

    pub fn routes(&self) -> impl Iterator<Item = &Advertisement> {
        self.peers.keys().filter_map(|peer| self.selected(peer))
    }

    pub fn validate(
        &self,
        peer: &str,
        actual: SocketAddrV4,
        raw: &[u8],
        bands: bool,
    ) -> Option<Value> {
        let route = self.selected(peer)?;
        if route.endpoint != actual {
            return None;
        }
        let frame = if bands {
            ndx_dev_utils::mesh::valid_pressure_v2_summary(raw).then_some(())?;
            serde_json::from_slice(raw).ok()?
        } else {
            summary(raw)?
        };
        (frame["peer"] == peer).then_some(frame)
    }

    pub fn withdraw_route(&mut self, transport: Transport, local: Ipv4Addr, remote: Ipv4Addr) {
        self.peers.retain(|_, route| {
            route.advertisements.retain(|(item, _)| {
                item.transport != transport || item.local != local || *item.endpoint.ip() != remote
            });
            !route.advertisements.is_empty()
        });
    }

    pub fn report(&self) -> Value {
        Value::Array(self.peers.iter().map(|(peer, route)| {
            if conflict(route) {
                json!({"peer": peer, "state": "conflict", "transport": null})
            } else {
                let advertisement = self.selected(peer).expect("peer with no routes was removed");
                json!({"peer": peer, "state": "advertised", "transport": advertisement.transport.name()})
            }
        }).collect())
    }
}

pub fn summary(raw: &[u8]) -> Option<Value> {
    decode_summary(raw).ok()?;
    serde_json::from_slice(raw).ok()
}

fn conflict(route: &Route) -> bool {
    let mut instances = BTreeSet::new();
    for (advertisement, _) in &route.advertisements {
        instances.insert(&advertisement.instance);
    }
    instances.len() > 1
}

pub fn valid_id(text: &str) -> bool {
    text.len() == 36
        && text.as_bytes().iter().enumerate().all(|(position, byte)| {
            if matches!(position, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "7c2a9cb6-8b39-4e58-a69e-b2cb3648d799";
    const B: &str = "e40a491c-ade4-4410-b2c6-244dd561e208";

    #[test]
    fn overlapping_routes_fail_over_without_replacing_conflicts() {
        let now = Instant::now();
        let ttl = Duration::from_secs(5);
        let mut registry = Registry::default();
        let lan = Advertisement {
            transport: Transport::Lan,
            peer: A.into(),
            instance: B.into(),
            endpoint: "127.0.0.1:12345".parse().unwrap(),
            local: Ipv4Addr::LOCALHOST,
        };
        let tailnet = Advertisement {
            transport: Transport::Tailnet,
            endpoint: "127.0.0.1:12346".parse().unwrap(),
            ..lan.clone()
        };
        registry.update(lan.clone(), ttl, now);
        registry.update(tailnet.clone(), ttl, now);
        assert_eq!(registry.report().as_array().unwrap().len(), 1);
        assert_eq!(registry.selected(A).unwrap().transport, Transport::Tailnet);
        let valid = include_bytes!("../../../protocol/examples/summary.json");
        assert!(registry.validate(A, lan.endpoint, valid, false).is_none());
        assert!(
            registry
                .validate(A, tailnet.endpoint, valid, false)
                .is_some()
        );
        assert!(
            registry
                .validate(A, tailnet.endpoint, b"{\"version\":2}", false)
                .is_none()
        );
        let conflicting = Advertisement {
            instance: A.into(),
            ..lan.clone()
        };
        registry.update(conflicting.clone(), ttl, now);
        assert!(registry.selected(A).is_none());
        assert_eq!(registry.report()[0]["state"], "conflict");
        registry.update(conflicting, Duration::ZERO, now);
        registry.withdraw(Transport::Tailnet, Ipv4Addr::LOCALHOST);
        assert_eq!(registry.selected(A).unwrap().transport, Transport::Lan);
        registry.expire(now + ttl - Duration::from_millis(1));
        assert!(registry.selected(A).is_some());
        registry.expire(now + ttl);
        assert!(registry.selected(A).is_none());
    }
}
