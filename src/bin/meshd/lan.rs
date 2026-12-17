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
    identify().ok()
}

pub fn identify() -> Result<Lan, &'static str> {
    let (interface, gateway, mac) = gateway()?;
    let selection =
        Selection::on_lan(&interface, gateway).ok_or("lan-interface-unavailable-or-ambiguous")?;
    let (network, mask) = selection
        .scope()
        .map_err(|_| "lan-interface-changed")?
        .prefix();
    Ok(Lan {
        selection,
        key: hex::encode(Sha256::digest(format!(
            "ndu mesh LAN v1 {mac} {gateway} {network} {mask}"
        ))),
    })
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn valid_mac(mac: &str) -> Option<String> {
    if mac
        .split(':')
        .any(|s| !(1..=2).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    let bytes = mac
        .split(':')
        .map(|part| u8::from_str_radix(part, 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if bytes.len() != 6 || bytes[0] & 1 != 0 || bytes == [0; 6] {
        return None;
    }
    Some(hex::encode(bytes))
}

#[cfg(target_os = "linux")]
fn gateway() -> Result<(String, Ipv4Addr, String), &'static str> {
    let routes = std::fs::read_to_string("/proc/net/route").map_err(|_| "lan-route-unavailable")?;
    let neighbors =
        std::fs::read_to_string("/proc/net/arp").map_err(|_| "lan-neighbor-unavailable")?;
    linux_gateway(&routes, &neighbors).ok_or("lan-unidentified")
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
fn gateway() -> Result<(String, Ipv4Addr, String), &'static str> {
    use super::discovery::command;
    let route = command("/sbin/route", &["-n", "get", "default"], 8192)
        .map_err(|_| "lan-route-command-failed")?;
    let (interface, gateway) =
        mac_route(std::str::from_utf8(&route).map_err(|_| "lan-route-encoding")?)?;
    match native_neighbor(interface, gateway) {
        Ok(mac) => return Ok((interface.to_owned(), gateway, mac)),
        Err("lan-neighbor-sysctl-unavailable") => (),
        Err(reason) => return Err(reason),
    }
    let address = gateway.to_string();
    let lookup = |args: &[&str]| {
        let arp =
            command("/usr/sbin/arp", args, 16384).map_err(|_| "lan-neighbor-command-failed")?;
        mac_neighbor(
            std::str::from_utf8(&arp).map_err(|_| "lan-neighbor-encoding")?,
            interface,
            gateway,
        )
    };
    // Scope the lookup to the active link when the default lookup misses it.
    let mac = match lookup(&["-n", &address]) {
        Err("lan-neighbor-missing" | "lan-neighbor-command-failed") => {
            lookup(&["-n", "-a", "-i", interface])?
        }
        other => other?,
    };
    Ok((interface.to_owned(), gateway, mac))
}

#[cfg(target_os = "macos")]
fn native_neighbor(interface: &str, gateway: Ipv4Addr) -> Result<String, &'static str> {
    let name = std::ffi::CString::new(interface).map_err(|_| "lan-interface-invalid")?;
    // SAFETY: name is a live, NUL-terminated interface name.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    let index = u16::try_from(index)
        .ok()
        .filter(|i| *i != 0)
        .ok_or("lan-interface-invalid")?;
    let mut mib = [
        libc::CTL_NET,
        libc::PF_ROUTE,
        0,
        libc::AF_INET,
        libc::NET_RT_FLAGS,
        libc::RTF_LLINFO,
    ];
    // A growing table fails the bounded read and falls back to the system utility.
    let mut data = vec![0u8; 256 * 1024];
    let mut len = data.len();
    // SAFETY: mib and data are live for this synchronous call, len bounds the
    // output buffer, and the null newp/zero newlen request a read only.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            6,
            data.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || len > data.len() {
        return Err("lan-neighbor-sysctl-unavailable");
    }
    parse_neighbors(
        &data[..len],
        std::mem::size_of::<libc::rt_msghdr>(),
        index,
        gateway,
    )
}

// Darwin rt_msghdr v5 followed by the destination and link-layer sockaddrs.
// Decode native-endian fields from bytes because rows need not be aligned.
#[cfg(any(test, target_os = "macos"))]
fn parse_neighbors(
    mut rows: &[u8],
    header: usize,
    index: u16,
    gateway: Ipv4Addr,
) -> Result<String, &'static str> {
    const INVALID: &str = "lan-neighbor-malformed";
    let mut found = None;
    let mut missing = "lan-neighbor-empty";
    while !rows.is_empty() {
        if header < 16 || rows.len() < header {
            return Err(INVALID);
        }
        let len = u16::from_ne_bytes([rows[0], rows[1]]) as usize;
        if len < header || len > rows.len() {
            return Err(INVALID);
        }
        let (row, rest) = rows.split_at(len);
        rows = rest;
        if row[2] != 5 {
            return Err("lan-neighbor-version");
        }
        missing = "lan-gateway-not-in-table";
        let flags = u32::from_ne_bytes(row[8..12].try_into().map_err(|_| INVALID)?);
        let addrs = u32::from_ne_bytes(row[12..16].try_into().map_err(|_| INVALID)?);
        if flags & 0x400 == 0 || addrs & 3 != 3 {
            continue;
        }
        let dst = &row[header..];
        if dst.len() < 8 || dst[0] < 8 {
            return Err(INVALID);
        }
        if dst[1] != 2 || dst[4..8] != gateway.octets() {
            continue;
        }
        if u16::from_ne_bytes([row[4], row[5]]) != index {
            continue;
        }
        let link = dst
            .get(usize::from(dst[0]).next_multiple_of(4)..)
            .ok_or(INVALID)?;
        if link.len() < 8 || link[1] != 18 || u16::from_ne_bytes([link[2], link[3]]) != index {
            return Err("lan-neighbor-interface-mismatch");
        }
        if link[6] != 6 {
            return Err("lan-neighbor-unresolved");
        }
        let start = 8 + usize::from(link[5]);
        let link = link.get(..usize::from(link[0])).ok_or(INVALID)?;
        let mac = link.get(start..start + 6).ok_or(INVALID)?;
        if mac[0] & 1 != 0 || mac == [0; 6] {
            return Err("lan-neighbor-unresolved");
        }
        if found.replace(hex::encode(mac)).is_some() {
            return Err("lan-neighbor-ambiguous");
        }
    }
    found.ok_or(missing)
}

#[test]
fn darwin_gateway_checks_interface_version_and_record_bounds() {
    let gateway = Ipv4Addr::new(192, 0, 2, 1);
    let mut row = vec![0u8; 144];
    row[..2].copy_from_slice(&144u16.to_ne_bytes());
    row[2] = 5;
    row[4..6].copy_from_slice(&7u16.to_ne_bytes());
    row[8..12].copy_from_slice(&0x400u32.to_ne_bytes());
    row[12..16].copy_from_slice(&3u32.to_ne_bytes());
    row[92..100].copy_from_slice(&[16, 2, 0, 0, 192, 0, 2, 1]);
    row[108..116].copy_from_slice(&[20, 18, 7, 0, 6, 0, 6, 0]);
    row[110..112].copy_from_slice(&7u16.to_ne_bytes());
    row[116..122].copy_from_slice(&[2, 0, 0, 0, 0, 42]);
    let parse = |bytes: &[u8]| parse_neighbors(bytes, 92, 7, gateway);
    assert_eq!(parse(&row).unwrap(), "02000000002a");
    for end in 0..row.len() {
        assert!(parse(&row[..end]).is_err());
    }
    assert_eq!(parse(&row.repeat(2)), Err("lan-neighbor-ambiguous"));
    assert!(parse_neighbors(&row, 92, 8, gateway).is_err());
    row[2] = 6;
    assert_eq!(parse(&row), Err("lan-neighbor-version"));
    row[2] = 5;
    row[113] = 255;
    assert!(parse(&row).is_err());
}

#[cfg(any(test, target_os = "macos"))]
fn mac_route(route: &str) -> Result<(&str, Ipv4Addr), &'static str> {
    let field = |key: &str| {
        let mut fields = route
            .lines()
            .filter_map(|line| line.trim().strip_prefix(key).map(str::trim));
        let value = fields.next()?;
        (!value.is_empty() && fields.next().is_none()).then_some(value)
    };
    let interface = field("interface:").ok_or("lan-route-interface-missing")?;
    let gateway = field("gateway:")
        .and_then(|ip| ip.parse().ok())
        .ok_or("lan-route-gateway-missing")?;
    Ok((interface, gateway))
}

#[cfg(any(test, target_os = "macos"))]
fn mac_neighbor(arp: &str, interface: &str, gateway: Ipv4Addr) -> Result<String, &'static str> {
    let mut found = None;
    for line in arp.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let Some(on) = fields.iter().position(|word| *word == "on") else {
            continue;
        };
        if fields.get(on + 1) != Some(&interface)
            || on < 3
            || fields[on - 2] != "at"
            || fields[on - 3]
                .trim_matches(['(', ')'])
                .parse::<Ipv4Addr>()
                .ok()
                != Some(gateway)
        {
            continue;
        }
        let mac = valid_mac(fields[on - 1]).ok_or("lan-neighbor-unresolved")?;
        if found.replace(mac).is_some() {
            return Err("lan-neighbor-ambiguous");
        }
    }
    found.ok_or("lan-neighbor-missing")
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn gateway() -> Result<(String, Ipv4Addr, String), &'static str> {
    Err("lan-platform-unsupported")
}

#[test]
fn mac_route_and_neighbor_are_scoped_and_normalized() {
    let route = "  gateway: 192.0.2.1\n  interface: en7\n";
    let (iface, ip) = mac_route(route).unwrap();
    let line = "? (192.0.2.1) at 2:0:ab:c:de:f on en7 ifscope [ethernet]\n";
    assert_eq!(mac_neighbor(line, iface, ip).unwrap(), "0200ab0cde0f");
    assert_eq!(
        mac_neighbor(&line.replace("? (192.0.2.1)", "192.0.2.1"), iface, ip).unwrap(),
        "0200ab0cde0f"
    );
    assert_eq!(mac_neighbor(line, "en8", ip), Err("lan-neighbor-missing"));
    assert_eq!(
        mac_neighbor(&line.repeat(2), iface, ip),
        Err("lan-neighbor-ambiguous")
    );
    assert_eq!(
        mac_neighbor(&line.replace("2:0:ab:c:de:f", "(incomplete)"), iface, ip),
        Err("lan-neighbor-unresolved")
    );
    assert!(mac_route(&route.repeat(2)).is_err());
    assert!(valid_mac("02:00::ab:0c:de:0f").is_none());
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
