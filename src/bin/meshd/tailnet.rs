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
    is_tailnet(local) && is_tailnet(remote)
}

pub struct Status {
    pub selection: super::network::Selection,
    pub scope: String,
    pub peers: Vec<Ipv4Addr>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CliStatus {
    backend_state: String,
    #[serde(rename = "TUN")]
    tun: bool,
    #[serde(rename = "TailscaleIPs")]
    addresses: Vec<Ipv4AddrOrV6>,
    #[serde(rename = "Self")]
    local: Node,
    current_tailnet: Tailnet,
    peer: Option<std::collections::BTreeMap<String, Node>>,
}

type Ipv4AddrOrV6 = std::net::IpAddr;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Tailnet {
    name: String,
    #[serde(rename = "MagicDNSSuffix")]
    magic_dns_suffix: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Node {
    #[serde(rename = "TailscaleIPs")]
    addresses: Option<Vec<Ipv4AddrOrV6>>,
    online: bool,
    in_network_map: bool,
    #[serde(default)]
    expired: bool,
    #[serde(default)]
    sharee_node: bool,
    #[serde(default, rename = "AltSharerUserID")]
    alt_sharer_user_id: u64,
}

impl Status {
    pub fn read() -> Result<Self, &'static str> {
        use sha2::{Digest, Sha256};
        let args = &["status", "--json"];
        let limit = 2 * 1024 * 1024;
        let output = super::discovery::command("tailscale", args, limit);
        #[cfg(target_os = "macos")]
        let output = match output {
            Err(error) if error.kind() == io::ErrorKind::NotFound => super::discovery::command(
                "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
                args,
                limit,
            ),
            other => other,
        };
        let data = output.map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                "tailscale-not-installed"
            } else {
                "tailscale-status-unavailable"
            }
        })?;
        let (name, local, peers) = parse_cli(&data)?;
        let selection =
            super::network::Selection::on_tailnet(local).ok_or("tailnet-interface-unavailable")?;
        Ok(Self {
            selection,
            scope: hex::encode(Sha256::digest(name)),
            peers,
        })
    }
}

fn parse_cli(raw: &[u8]) -> Result<(String, Ipv4Addr, Vec<Ipv4Addr>), &'static str> {
    let value: CliStatus = serde_json::from_slice(raw).map_err(|_| "tailscale-invalid-status")?;
    if value.backend_state != "Running"
        || !value.tun
        || !value.local.in_network_map
        || value.local.expired
        || value.current_tailnet.name.is_empty()
        || value.current_tailnet.magic_dns_suffix.is_empty()
    {
        return Err("tailnet-unavailable");
    }
    let mut locals = value.addresses.iter().filter_map(tailnet_ipv4);
    let local = locals
        .next()
        .filter(|address| {
            value
                .local
                .addresses
                .as_ref()
                .is_some_and(|addresses| addresses.contains(&(*address).into()))
        })
        .ok_or("tailnet-invalid-local-address")?;
    if locals.next().is_some() {
        return Err("tailnet-invalid-local-address");
    }
    let mut addresses = std::collections::BTreeMap::new();
    for peer in value.peer.into_iter().flat_map(|nodes| nodes.into_values()) {
        // Count ownership before filtering online status so duplicate addresses never qualify.
        for address in peer.addresses.iter().flatten().filter_map(tailnet_ipv4) {
            if address != local {
                addresses
                    .entry(address)
                    .and_modify(|eligible| *eligible = false)
                    .or_insert(
                        peer.online
                            && peer.in_network_map
                            && !peer.expired
                            && !peer.sharee_node
                            && peer.alt_sharer_user_id == 0,
                    );
            }
        }
    }
    let peers = addresses
        .into_iter()
        .filter_map(|(ip, eligible)| eligible.then_some(ip))
        .take(64)
        .collect();
    Ok((value.current_tailnet.magic_dns_suffix, local, peers))
}

fn tailnet_ipv4(address: &Ipv4AddrOrV6) -> Option<Ipv4Addr> {
    match *address {
        Ipv4AddrOrV6::V4(address) if is_tailnet(address) => Some(address),
        _ => None,
    }
}

fn is_tailnet(address: Ipv4Addr) -> bool {
    let bytes = address.octets();
    bytes[0] == 100 && (64..=127).contains(&bytes[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_online_unique_map_addresses_become_candidates() {
        let node = |ips: &[&str], online, in_map| {
            json!({
                "TailscaleIPs": ips, "Online": online, "InNetworkMap": in_map
            })
        };
        let mut status = json!({
            "BackendState": "Running", "TUN": true,
            "CurrentTailnet": {"Name": "test", "MagicDNSSuffix":"test.ts.net"},
            "TailscaleIPs": ["100.64.0.1", "fd7a:115c:a1e0::1"],
            "Self": node(&["100.64.0.1"], true, true),
            "Peer": {
                "online": node(&["100.64.2.1", "10.1.2.3", "192.0.2.1"], true, true),
                "offline": node(&["100.64.1.1"], false, true),
                "unknown": node(&["100.64.1.2"], true, false),
                "dupe1": node(&["100.64.1.3"], true, true),
                "dupe2": node(&["100.64.1.3"], false, true)
            }
        });
        assert_eq!(
            parse_cli(status.to_string().as_bytes()).unwrap().2,
            [Ipv4Addr::new(100, 64, 2, 1)]
        );
        status["TailscaleIPs"] = json!(["100.64.0.5"]);
        assert!(parse_cli(status.to_string().as_bytes()).is_err());
    }
}
