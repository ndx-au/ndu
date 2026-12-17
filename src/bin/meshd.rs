#[path = "meshd/automatic.rs"]
mod automatic;
#[path = "meshd/dial.rs"]
mod dial;
#[path = "meshd/discovery.rs"]
mod discovery;
#[path = "meshd/ingress.rs"]
mod ingress;
#[path = "meshd/lan.rs"]
mod lan;
#[path = "meshd/local.rs"]
mod local;
#[path = "meshd/management.rs"]
mod management;
#[path = "meshd/mdns.rs"]
mod mdns;
#[path = "meshd/network.rs"]
mod network;
#[path = "meshd/registry.rs"]
mod registry;
#[path = "meshd/sampler.rs"]
mod sampler;
#[path = "meshd/tailnet.rs"]
mod tailnet;

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    ndu_observation::dispatch("meshd", env!("CARGO_PKG_VERSION"));
    ndu_observation::finish("meshd", run_cli())
}

fn run_cli() -> ExitCode {
    let args: Vec<_> = ndu_observation::args().skip(1).collect();
    let result = match args.as_slice() {
        [mode, rest @ ..] if mode == "run" => run(rest),
        [op] if op == "enable" => management::enable(),
        [op] if op == "disable" => management::disable(),
        [op] if op == "lan-scope" => {
            println!(
                "{}",
                match lan::identify() {
                    Ok(lan) => serde_json::json!({"scope": lan.key}),
                    Err(reason) => serde_json::json!({"scope": null, "reason": reason}),
                }
            );
            Ok(())
        }
        [op] if op == "stop" => management::stop(),
        [op] if op == "status" => management::inspect("status", false),
        [op] if op == "peers" => management::inspect("peers", false),
        [op, format] if op == "status" && format == "--json" => management::inspect("status", true),
        [op, format] if op == "peers" && format == "--json" => management::inspect("peers", true),
        [] => usage(),
        [flag] if flag == "--help" => usage(),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unknown command (see meshd --help)",
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("meshd: {error}");
            if error.kind() == io::ErrorKind::InvalidInput {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

fn run(args: &[std::ffi::OsString]) -> io::Result<()> {
    let mut options = local::Options::default();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        if flag == "--auto" && !options.auto {
            options.auto = true;
            continue;
        } else if (flag == "--lan-only" || flag == "--tailnet-only") && options.only.is_none() {
            options.only = Some(if flag == "--lan-only" {
                registry::Transport::Lan
            } else {
                registry::Transport::Tailnet
            });
            continue;
        } else if flag == "--lan" && !options.lan {
            options.lan = true;
            continue;
        } else if flag == "--persistent" && !options.persistent {
            options.persistent = true;
            continue;
        } else if flag == "--tailnet-directory" && options.tailnet.is_none() {
            if let Some(value) = args.next().and_then(|value| value.to_str()) {
                let (interface, endpoint) = value
                    .split_once('=')
                    .map_or((None, value), |(interface, endpoint)| {
                        (Some(interface.to_owned()), endpoint)
                    });
                if let Ok(endpoint) = endpoint.parse() {
                    options.tailnet = Some((interface, endpoint));
                    continue;
                }
            }
        } else if flag == "--listen" && options.network.len() < 8 {
            if let Some((name, address)) = args
                .next()
                .and_then(|value| value.to_str())
                .and_then(|value| value.split_once('='))
                && !name.is_empty()
                && !options
                    .network
                    .iter()
                    .any(|selection| selection.name == name)
                && let Ok(address) = address.parse()
            {
                options.network.push(network::Selection {
                    name: name.into(),
                    address,
                });
                continue;
            }
        } else if flag == "--resource-cop-ingress" && options.resource_cop_ingress.is_none() {
            if let Some(value) = args.next() {
                options.resource_cop_ingress = Some(PathBuf::from(value));
                continue;
            }
        } else if flag == "--fixture-dir" && options.fixtures.is_none() {
            options.fixtures = args.next().map(PathBuf::from);
            if options.fixtures.is_some() {
                continue;
            }
        } else if flag == "--fixture-interval-ms"
            && let Some(delay) = args
                .next()
                .and_then(|value| value.to_str())
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|millis| (20..=5_000).contains(millis))
        {
            options.interval = Duration::from_millis(delay);
            continue;
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid run option (see meshd --help)",
        ));
    }
    if options.fixtures.is_none() && options.interval != Duration::from_secs(5) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a fixture interval requires --fixture-dir",
        ));
    }
    if (options.lan || options.tailnet.is_some()) && options.network.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "mesh discovery requires --listen",
        ));
    }
    if options.only.is_some() && !options.auto {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "transport isolation requires --auto",
        ));
    }
    let explicit = options.fixtures.is_some() || !options.network.is_empty();
    if options.auto && explicit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--auto cannot be combined with a fixture or explicit listener",
        ));
    }
    if options.auto
        && let Some(reason) = lan::disabled_reason()
    {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, reason));
    }
    local::serve(options)
}

fn usage() -> io::Result<()> {
    println!("Usage: meshd <run|enable|disable|status|peers|stop>");
    println!(
        "       meshd run [--auto [--lan-only|--tailnet-only]] [--persistent] [--listen IFACE=IP:PORT] [--lan] [--tailnet-directory [IFACE=]IP:PORT] [--fixture-dir DIR] [--fixture-interval-ms N] [--resource-cop-ingress PATH]"
    );
    Ok(())
}
