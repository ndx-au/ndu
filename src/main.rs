mod build_client;
mod cli;

use ndx_dev_utils::manifest::{SignedManifest, validate_manifest_full};
use ndx_dev_utils::skills::{self, Action};
use ndx_dev_utils::updater::{Options, WIKI_URL, install, rollback, uninstall};
use std::env;
use std::fs;
use std::process;

fn print_usage(out: &mut dyn std::io::Write) {
    let _ = writeln!(
        out,
        "usage: ndx-dev-utils [-h] [--quiet] [--plain] [--replace] [--force] [--no-services] [--binaries-only] [--standalone] [--rollback] [-rm] [--validate-manifest PATH] [--pinned-key HEX] [--manifest SRC] [--channel alpha|beta|stable|dev|release] [--version TAG] [--visibility private|public]\n       ndx-dev-utils <--install-skills|--update-skills|--remove-skills|--list-skills> [--skill-harness NAME]..."
    );
}

fn print_help() {
    print_usage(&mut std::io::stdout());
    println!("\nInstall or refresh the coordinated NDX utilities.\n");
    println!(
        "  --plain       omit terminal artwork\n  --standalone  persistently opt out of mesh participation\n"
    );
    println!("  --install-skills  install skills and opt in to suite refresh");
    println!("  --update-skills   refresh skills on opted-in harnesses");
    println!("  --remove-skills   remove unmodified managed skills and opt out");
    println!("  --list-skills     show available skills and ownership");
    println!(
        "  --skill-harness NAME  select agents, codex, claude, opencode or agy (repeatable)\n"
    );
    println!("Documentation: {WIKI_URL}");
}

fn exit_usage_err(msg: &str) -> ! {
    print_usage(&mut std::io::stderr());
    eprintln!("ndx-dev-utils: error: {msg}\nSee {WIKI_URL}");
    process::exit(2);
}

fn main() {
    let name = if build_client::is_alias(&env::args_os().next().unwrap_or_default()) {
        "ndu"
    } else {
        "ndx-dev-utils"
    };
    ndu_observation::dispatch(name, env!("CARGO_PKG_VERSION"));
    run_main(name);
    let _ = ndu_observation::finish(name, process::ExitCode::SUCCESS);
}
fn run_main(name: &str) {
    let mut os_args = ndu_observation::args();
    let binary = os_args.next().unwrap_or_default();
    let first = os_args.next();
    if first.as_deref() == Some(std::ffi::OsStr::new("build")) {
        let status = build_client::run(os_args);
        let _ = ndu_observation::finish(name, process::ExitCode::from(status as u8));
        process::exit(status);
    }
    unsafe {
        env::set_var("GH_PROMPT_DISABLED", "1");
    }
    if build_client::is_alias(&binary) {
        let status = cli::run(first.into_iter().chain(os_args));
        let _ = ndu_observation::finish(name, process::ExitCode::from(status as u8));
        process::exit(status);
    }
    let mut opts = Options::default();
    let mut skill_action = None;
    let mut skill_harnesses = Vec::new();
    let mut args = ndu_observation::args()
        .skip(1)
        .map(|s| s.to_string_lossy().into_owned());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "--install-skills" | "--update-skills" | "--remove-skills" | "--list-skills" => {
                let action = match arg.as_str() {
                    "--install-skills" => Action::Install,
                    "--update-skills" => Action::Update,
                    "--remove-skills" => Action::Remove,
                    _ => Action::List,
                };
                if skill_action.replace(action).is_some() {
                    exit_usage_err("choose one skills action");
                }
            }
            "--skill-harness" => {
                skill_harnesses.push(
                    args.next().unwrap_or_else(|| {
                        exit_usage_err("--skill-harness requires a harness name")
                    }),
                );
            }
            "--quiet" | "-q" => opts.quiet = true,
            "--plain" => opts.plain = true,
            "--replace" => opts.replace = true,
            "--force" => opts.force = true,
            "--no-services" => opts.no_services = true,
            "--standalone" => opts.standalone = true,
            "--binaries-only" => {
                opts.no_services = true;
                opts.no_skills = true;
            }
            "--rollback" => opts.rollback = true,
            "-rm" | "--uninstall" => opts.uninstall = true,
            "--validate-manifest" => {
                let val = args
                    .next()
                    .unwrap_or_else(|| exit_usage_err("--validate-manifest requires a path"));
                opts.validate_manifest = Some(val);
            }
            "--pinned-key" => {
                let val = args
                    .next()
                    .unwrap_or_else(|| exit_usage_err("--pinned-key requires a hex key"));
                opts.pinned_key = Some(val);
            }
            "--manifest" => {
                let val = args
                    .next()
                    .unwrap_or_else(|| exit_usage_err("--manifest requires a path or URL"));
                opts.manifest = Some(val);
            }
            "--channel" => {
                let val = args
                    .next()
                    .unwrap_or_else(|| exit_usage_err("--channel requires a channel name"));
                opts.channel = val;
            }
            "--version" => {
                let val = args
                    .next()
                    .unwrap_or_else(|| exit_usage_err("--version requires a release tag"));
                opts.version = Some(val);
            }
            "--visibility" => {
                let val = args
                    .next()
                    .unwrap_or_else(|| exit_usage_err("--visibility requires private or public"));
                opts.visibility = val;
            }
            other => exit_usage_err(&format!("unrecognized arguments: {other}")),
        }
    }

    if opts.rollback && (opts.force || opts.uninstall || opts.replace) {
        exit_usage_err("--rollback cannot be combined with --force, --replace, or --uninstall");
    }

    if skill_action.is_none() && !skill_harnesses.is_empty() {
        exit_usage_err("--skill-harness requires a skills action");
    }

    let result = if let Some(action) = skill_action {
        if opts.uninstall
            || opts.rollback
            || opts.validate_manifest.is_some()
            || opts.force
            || opts.replace
            || opts.manifest.is_some()
            || opts.version.is_some()
            || opts.no_skills
            || opts.standalone
        {
            exit_usage_err(
                "skills actions cannot be combined with suite installation or removal options",
            );
        }
        skills::run(action, &skill_harnesses, opts.quiet)
    } else if let Some(path) = &opts.validate_manifest {
        fs::read_to_string(path)
            .map_err(|e| format!("Cannot read manifest {path}: {e}"))
            .and_then(|raw| {
                serde_json::from_str::<SignedManifest>(&raw)
                    .map_err(|e| format!("Invalid manifest JSON: {e}"))
            })
            .and_then(|m| validate_manifest_full(&m, opts.pinned_key.as_deref(), None))
            .map(|_| {
                if !opts.quiet {
                    println!("Manifest valid: {path}");
                }
            })
    } else if opts.uninstall {
        uninstall(&opts)
    } else if opts.rollback {
        rollback(&opts)
    } else {
        install(&opts).and_then(|()| {
            cli::offer_mesh(&opts);
            if env::var_os("NDU_OFFER_SKILLS").is_some_and(|value| value == "1") {
                cli::offer_setup(&opts)?;
            }
            Ok(())
        })
    };

    if let Err(err) = result {
        eprintln!("ndx-dev-utils: {err}");
        process::exit(1);
    }
}
