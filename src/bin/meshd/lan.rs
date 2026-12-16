use super::network::Selection;
use sha2::{Digest, Sha256};
use std::env;
use std::fs::OpenOptions;
use std::io::Read;
use std::net::Ipv4Addr;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;

pub struct Lan {
    pub selection: Selection,
    pub key: String,
}

pub(super) fn config_dir() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
        .map(|path| path.join("ndu"))
}

pub fn disabled_reason() -> Option<&'static str> {
    if env::var_os("NDU_MESH_DISABLED").is_some_and(|value| value == "1") {
        return Some("administratively-disabled");
    }
    let path = config_dir()?.join("mesh-disabled");
    match path.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        _ => Some("user-disabled"),
    }
}

pub fn decision(key: &str) -> &'static str {
    let Some(value) = config_dir()
        .and_then(|dir| {
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(dir.join("mesh-lan.json"))
                .ok()
        })
        .and_then(|file| {
            let metadata = file.metadata().ok()?;
            // SAFETY: geteuid has no pointer arguments.
            if !metadata.is_file()
                || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.mode() & 0o7777 != 0o600
            {
                return None;
            }
            let mut raw = Vec::new();
            file.take(16_385).read_to_end(&mut raw).ok()?;
            if raw.len() > 16_384 {
                return None;
            }
            serde_json::from_slice::<serde_json::Value>(&raw).ok()
        })
    else {
        return "undecided";
    };
    match value.get(key).and_then(serde_json::Value::as_str) {
        Some("allow") => "allow",
        Some("deny") => "deny",
        _ => "undecided",
    }
}

pub fn current() -> Option<Lan> {
    let (interface, gateway, mac) = gateway()?;
    let selection = Selection::on_lan(&interface, gateway)?;
    let (network, mask) = selection.scope().ok()?.prefix();
    Some(Lan {
        selection,
        key: hex::encode(Sha256::digest(format!(
            "ndu mesh LAN v1 {mac} {gateway} {network} {mask}"
        ))),
    })
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn valid_mac(mac: &str) -> Option<String> {
    let bytes = mac
        .split(':')
        .filter(|part| (1..=2).contains(&part.len()))
        .map(|part| u8::from_str_radix(part, 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if bytes.len() != 6 || bytes[0] & 1 != 0 || bytes == [0; 6] {
        return None;
    }
    Some(hex::encode(bytes))
}

#[cfg(target_os = "linux")]
fn gateway() -> Option<(String, Ipv4Addr, String)> {
    let routes = std::fs::read_to_string("/proc/net/route").ok()?;
    let neighbors = std::fs::read_to_string("/proc/net/arp").ok()?;
    linux_gateway(&routes, &neighbors)
}

#[cfg(target_os = "linux")]
fn linux_gateway(routes: &str, neighbors: &str) -> Option<(String, Ipv4Addr, String)> {
    let mut defaults = routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() < 8
                || fields[1] != "00000000"
                || fields[7] != "00000000"
                || u32::from_str_radix(fields[3], 16).ok()? & 7 != 3
            {
                return None;
            }
            let gateway = Ipv4Addr::from(u32::from_str_radix(fields[2], 16).ok()?.to_le_bytes());
            Some((fields[6].parse::<u32>().ok()?, fields[0], gateway))
        })
        .collect::<Vec<_>>();
    defaults.sort_unstable();
    let &(metric, interface, gateway) = defaults.first()?;
    if defaults.get(1).is_some_and(|route| route.0 == metric) {
        return None;
    }
    let mac = neighbors.lines().skip(1).find_map(|line| {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() == 6
            && fields[5] == interface
            && fields[0].parse::<Ipv4Addr>().ok()? == gateway
            && fields[1] == "0x1"
            && u8::from_str_radix(fields[2].trim_start_matches("0x"), 16).ok()? & 2 != 0
        {
            return valid_mac(fields[3]);
        }
        None
    })?;
    Some((interface.into(), gateway, mac))
}

#[cfg(target_os = "macos")]
fn gateway() -> Option<(String, Ipv4Addr, String)> {
    let route = super::discovery::command("/sbin/route", &["-n", "get", "default"], 8192).ok()?;
    let route = std::str::from_utf8(&route).ok()?;
    let field = |key: &str| {
        route
            .lines()
            .find_map(|line| line.trim().strip_prefix(key).map(str::trim))
    };
    let interface = field("interface:")?;
    let gateway = field("gateway:")?.parse::<Ipv4Addr>().ok()?;
    let address = gateway.to_string();
    let arp = super::discovery::command("/usr/sbin/arp", &["-n", &address], 8192).ok()?;
    let mut entries = std::str::from_utf8(&arp).ok()?.lines().filter_map(|line| {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.get(1)?.trim_matches(['(', ')']) == address
            && fields.get(2) == Some(&"at")
            && fields.get(4) == Some(&"on")
            && fields.get(5) == Some(&interface)
        {
            return valid_mac(fields.get(3)?);
        }
        None
    });
    let mac = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    Some((interface.to_owned(), gateway, mac))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn gateway() -> Option<(String, Ipv4Addr, String)> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn gateway_requires_unique_route_and_resolved_link_layer_neighbor() {
        let routes = "header\neth0 00000000 0101A8C0 0003 0 0 20 00000000\n";
        let arp = "header\n192.168.1.1 0x1 0x2 02:00:ab:00:cd:73 * eth0\n";
        assert_eq!(linux_gateway(routes, arp).unwrap().2, "0200ab00cd73");
        assert!(linux_gateway(routes, &arp.replace("0x2", "0x0")).is_none());
        assert!(linux_gateway(routes, &arp.replace("eth0", "eth1")).is_none());
        assert!(
            linux_gateway(&format!("{routes}{}", routes.lines().nth(1).unwrap()), arp).is_none()
        );
    }
}
