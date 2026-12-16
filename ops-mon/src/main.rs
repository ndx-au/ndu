mod terminal_output;
use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

const HELP: &str = "Ops Mon — read-only Linux telemetry

Usage: ops-mon [--config FILE] [--check] [--sample | --sample-all] [--mesh | --standalone]

  (no options)    Open local diagnostics and read a permitted running broker
  --config FILE   Use only the specified JSON profile
  --check         Validate offline without starting collection
  --sample        Emit one versioned JSON local sample and exit
  --sample-all    Emit one versioned JSON snapshot of local and configured SSH hosts
  --mesh          Observe an existing permitted broker
  --standalone    Monitor locally without contacting meshd
  -h, --help      Show this help
  -V, --version   Show the version

Example: ops-mon --check --config examples/local.json
Wiki: https://github.com/ndx-au/ops-mon/wiki";

const CLI_USAGE_HINT: &str =
    "Usage: ops-mon [--config FILE] [--check] [--sample | --sample-all] [--mesh | --standalone]
Example: ops-mon --check --config examples/local.json
Wiki: https://github.com/ndx-au/ops-mon/wiki";

#[derive(Default)]
struct Options {
    config: Option<PathBuf>,
    check: bool,
    sample: bool,
    sample_all: bool,
    mesh: bool,
    standalone: bool,
}

fn parse(args: impl Iterator<Item = OsString>) -> Result<Option<Options>, String> {
    let mut args = args.peekable();
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h")
                if args.peek().is_none()
                    && !options.check
                    && !options.sample
                    && !options.sample_all
                    && !options.mesh
                    && !options.standalone
                    && options.config.is_none() =>
            {
                println!("{HELP}");
                return Ok(None);
            }
            Some("--version" | "-V")
                if args.peek().is_none()
                    && !options.check
                    && !options.sample
                    && !options.sample_all
                    && !options.mesh
                    && !options.standalone
                    && options.config.is_none() =>
            {
                println!("ops-mon {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("--check") if !options.check && !options.sample && !options.sample_all => {
                options.check = true;
            }
            Some("--sample") if !options.sample && !options.sample_all && !options.check => {
                options.sample = true;
            }
            Some("--sample-all") if !options.sample && !options.sample_all && !options.check => {
                options.sample_all = true;
            }
            Some("--mesh") if !options.mesh && !options.sample && !options.sample_all => {
                options.mesh = true;
            }
            Some("--standalone") if !options.standalone => {
                options.standalone = true;
            }
            Some("--config") if options.config.is_none() => {
                let path = args
                    .next()
                    .filter(|p| !p.is_empty() && !p.as_encoded_bytes().starts_with(b"-"))
                    .ok_or("--config requires FILE (use ./ for paths beginning with '-')")?;
                options.config = Some(path.into());
            }
            _ => return Err(format!("unexpected argument {arg:?}. See --help")),
        }
    }
    if options.mesh && options.standalone {
        return Err("--mesh cannot be combined with --standalone".into());
    }
    if (options.mesh || options.standalone)
        && (options.check || options.sample || options.sample_all)
    {
        return Err("mesh launch options require interactive monitoring".into());
    }
    Ok(Some(options))
}

mod app;
mod collector;
mod diagnostics;
mod mesh;
mod pool;
mod producer;
pub mod profile;
pub mod sample;
mod sample_all;
mod ssh;
mod view;
use producer::Producer;
use profile::Profile;
use std::time::Duration;

const LOCAL: &str = r#"{"version":1,"hosts":[{"id":"local","local":true}]}"#;

fn emit_sample(profile: &Profile) -> Result<(), String> {
    let host = profile
        .hosts
        .iter()
        .find(|h| h.ssh.is_none() && !h.mesh)
        .ok_or("no local host in profile for --sample")?
        .clone();
    // Two polls so CPU and network rates can leave the first-delta unknown state.
    let period = Duration::from_millis(200);
    let timeout = Duration::from_secs(profile.timeout_seconds.max(1));
    let mut sub = Producer::start(host, period, timeout).map_err(|e| e.to_string())?;
    let mut sample = None;
    for _ in 0..3 {
        if let Some((_, next)) = sub.recv_timeout(Duration::from_secs(3)) {
            sample = Some(next);
        }
    }
    let sample = sample.ok_or("timed out waiting for a local sample")?;
    sample.validate().map_err(|e| e.to_string())?;
    let mut out = serde_json::to_string(&sample).map_err(|e| e.to_string())?;
    out.push('\n');
    // Machine stream must stay free of TUI escapes and diagnostics.
    if out.as_bytes().contains(&0x1b) {
        return Err("machine sample contained a terminal escape".into());
    }
    print!("{out}");
    Ok(())
}

fn launch(
    options: Options,
    monitor: impl FnOnce(Profile) -> std::io::Result<()>,
) -> Result<(), String> {
    let mut profile = if let Some(path) = options.config {
        let json = std::fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))?;
        Profile::parse(&json).map_err(|e| format!("{path:?}: {e}"))?
    } else {
        Profile::parse(LOCAL)?
    };
    if options.check {
        println!(
            "Valid {:?} profile, {} host{}, {}s refresh{}",
            profile.mode,
            profile.hosts.len(),
            if profile.hosts.len() == 1 { "" } else { "s" },
            profile.refresh_seconds,
            if profile.mesh {
                " (mesh opt-in recorded, lease not acquired)"
            } else {
                ""
            }
        );
    } else if options.sample {
        emit_sample(&profile)?;
    } else {
        if options.mesh && profile.mesh_setting == Some(false) {
            return Err("--mesh conflicts with a mesh-disabled profile".into());
        }
        if options.standalone && profile.mesh_setting == Some(true) {
            return Err("--standalone conflicts with a mesh-enabled profile".into());
        }
        if options.standalone && profile.hosts.iter().any(|host| host.ssh.is_some()) {
            return Err("--standalone requires a local-only profile".into());
        }
        profile.mesh = mesh::enabled(
            options.standalone,
            profile.mesh_setting,
            env::var_os("NDU_MESH_DISABLED").as_deref(),
            mesh::config_root().as_deref(),
        );
        monitor(profile).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsString::from("--local-groups-json")])
    {
        println!("{}", diagnostics::groups());
        return ExitCode::SUCCESS;
    }
    ndu_observation::dispatch("ops-mon", env!("CARGO_PKG_VERSION"));
    ndu_observation::finish("ops-mon", run_cli())
}

fn run_cli() -> ExitCode {
    let mut args = ndu_observation::args();
    if args.next().as_deref() == Some(std::ffi::OsStr::new(sample::DISK_PROBE)) {
        if let Some(usage) = args
            .next()
            .as_deref()
            .and_then(|path| path.to_str())
            .and_then(sample::disk)
        {
            println!("{} {}", usage.used, usage.total);
        }
        return ExitCode::SUCCESS;
    }
    let options = match parse(args) {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ops-mon: {}\n\n{CLI_USAGE_HINT}", error.escape_debug());
            return ExitCode::from(2);
        }
    };
    if options.sample_all {
        return match sample_all::profile(options.config.as_deref())
            .and_then(|profile| sample_all::emit(&profile))
        {
            Ok(status) => ExitCode::from(status),
            Err(error) => {
                terminal_output::report_error(&format!("ops-mon: {}\n", error.escape_debug()));
                ExitCode::from(2)
            }
        };
    }
    let local_first = options.config.is_none() || options.standalone;
    match launch(options, |profile| app::run(profile, local_first)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // A terminal hangup can close stderr at the same time as stdin.
            terminal_output::report_error(&format!("ops-mon: {}\n", error.escape_debug()));
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn offline_and_invalid_launch_never_poll() {
        let mut polls = Vec::new();
        let mut now = Duration::ZERO;
        for (check, config, valid) in [
            (true, None, true),
            (true, Some("examples/herdr.json"), true),
            (false, Some("schema/profile-v1.json"), false),
            (false, None, true),
        ] {
            let result = launch(
                Options {
                    check,
                    sample: false,
                    sample_all: false,
                    mesh: false,
                    standalone: false,
                    config: config.map(Into::into),
                },
                |profile| {
                    polls.push((now, profile.hosts[0].id.clone()));
                    Ok(())
                },
            );
            assert_eq!(result.is_ok(), valid);
            now += Duration::from_secs(1);
        }
        assert_eq!(polls, [(Duration::from_secs(3), "local".to_owned())]);
    }

    #[test]
    fn mesh_flag_sets_profile_opt_in_without_check() {
        let mut saw_mesh = false;
        launch(
            Options {
                check: false,
                sample: false,
                sample_all: false,
                mesh: true,
                standalone: false,
                config: None,
            },
            |profile| {
                saw_mesh = profile.mesh;
                Ok(())
            },
        )
        .unwrap();
        assert!(saw_mesh);
    }

    #[test]
    fn standalone_launch_disables_mesh() {
        let mut saw_mesh = true;
        launch(
            Options {
                check: false,
                sample: false,
                sample_all: false,
                mesh: false,
                standalone: true,
                config: None,
            },
            |profile| {
                saw_mesh = profile.mesh;
                Ok(())
            },
        )
        .unwrap();
        assert!(!saw_mesh);
    }
}
