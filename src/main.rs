mod build_client;

use ndx_dev_utils::manifest::{validate_manifest_full, SignedManifest};
use ndx_dev_utils::updater::{install, rollback, uninstall, Options, WIKI_URL};
use std::env;
use std::fs;
use std::process;

fn print_usage(out: &mut dyn std::io::Write) {
    let _ = writeln!(
        out,
        "usage: ndx-dev-utils [-h] [--quiet] [--plain] [--replace] [--force] [--no-services] [--rollback] [-rm] [--validate-manifest PATH] [--pinned-key HEX] [--manifest SRC] [--channel dev|release] [--visibility private|public]"
    );
}

fn print_help() {
    print_usage(&mut std::io::stdout());
    println!("\nInstall or refresh the coordinated NDX utilities.\n");
    println!("  --plain  omit terminal artwork\n");
    println!("Documentation: {WIKI_URL}");
}

fn exit_usage_err(msg: &str) -> ! {
    print_usage(&mut std::io::stderr());
    eprintln!("ndx-dev-utils: error: {msg}\nSee {WIKI_URL}");
    process::exit(2);
}

fn main() {
    let mut os_args = env::args_os();
    let binary = os_args.next().unwrap_or_default();
    let first = os_args.next();
    if first.as_deref() == Some(std::ffi::OsStr::new("build")) {
        process::exit(build_client::run(os_args));
    }
    if build_client::is_alias(&binary) {
        if first.as_ref().map_or(true, |arg| arg == "--help" || arg == "-h") {
            println!("usage: ndu build <check|test|release> [options]\nRun ndu build --help for worker configuration.");
            return;
        }
        eprintln!("ndu: unknown command. Run ndu --help.");
        process::exit(2);
    }

    unsafe {
        env::set_var("GH_PROMPT_DISABLED", "1");
    }
    let mut opts = Options::default();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "--quiet" | "-q" => opts.quiet = true,
            "--plain" => opts.plain = true,
            "--replace" => opts.replace = true,
            "--force" => opts.force = true,
            "--no-services" => opts.no_services = true,
            "--rollback" => opts.rollback = true,
            "-rm" | "--uninstall" => opts.uninstall = true,
            "--validate-manifest" => {
                let val = args.next().unwrap_or_else(|| exit_usage_err("--validate-manifest requires a path"));
                opts.validate_manifest = Some(val);
            }
            "--pinned-key" => {
                let val = args.next().unwrap_or_else(|| exit_usage_err("--pinned-key requires a hex key"));
                opts.pinned_key = Some(val);
            }
            "--manifest" => {
                let val = args.next().unwrap_or_else(|| exit_usage_err("--manifest requires a path or URL"));
                opts.manifest = Some(val);
            }
            "--channel" => {
                let val = args.next().unwrap_or_else(|| exit_usage_err("--channel requires dev or release"));
                opts.channel = val;
            }
            "--visibility" => {
                let val = args.next().unwrap_or_else(|| exit_usage_err("--visibility requires private or public"));
                opts.visibility = val;
            }
            other => exit_usage_err(&format!("unrecognized arguments: {other}")),
        }
    }

    if opts.rollback && (opts.force || opts.uninstall || opts.replace) {
        exit_usage_err("--rollback cannot be combined with --force, --replace, or --uninstall");
    }

    let result = if let Some(path) = &opts.validate_manifest {
        fs::read_to_string(path)
            .map_err(|e| format!("Cannot read manifest {path}: {e}"))
            .and_then(|raw| serde_json::from_str::<SignedManifest>(&raw).map_err(|e| format!("Invalid manifest JSON: {e}")))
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
        install(&opts)
    };

    if let Err(err) = result {
        eprintln!("ndx-dev-utils: {err}");
        process::exit(1);
    }
}
