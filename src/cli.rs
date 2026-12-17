mod mesh_setup;
mod runtime;
mod terminal;

use ndx_dev_utils::manifest::{ActiveManifest, parse_semver, validate_asset_path};
use ndx_dev_utils::skills::{self, Action};
use ndx_dev_utils::updater::{
    self, Options, WIKI_URL, home_dir, read_active_manifest, target_host,
};
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::{env, fs};

const USAGE: &str = "Usage: ndu <install|update|check|doctor|status|version|help|rollback|uninstall|build|mesh|skills> [options]";
const INTRO: &str = "NDX Dev Utilities coordinates Resource Cop, Sleepi, Ops Man and Ops Mon.";

fn help(topic: Option<&str>) -> Result<(), String> {
    match topic {
        None => println!(
            "{INTRO}\n\n{USAGE}\n\n  install     Install the suite\n  update      Refresh the installed suite\n  check       Compare the installed and selected release\n  doctor      Diagnose local installation and PATH problems\n  status      Show the active and previous installations\n  version     Show suite and component versions\n  rollback    Restore the previous verified installation\n  uninstall   Remove the managed suite\n  build       Submit a check, test or release to a configured worker\n  mesh        Inspect or configure mesh participation\n  skills      Install, update, list or remove optional agent skills\n\nRun ndu help <command> for options.\nDocumentation: {WIKI_URL}"
        ),
        Some("install" | "update" | "check") => {
            let command = topic.unwrap();
            println!(
                "Usage: ndu {command} [--channel alpha|beta|stable] [--version TAG] [--manifest PATH_OR_URL] [--pinned-key HEX]"
            );
            if command == "check" {
                println!("  --json            Print release comparison as JSON");
            } else {
                println!(
                    "  --quiet           Suppress routine output and optional skill prompts\n  --binaries-only   Skip service changes and optional skill installation or refresh\n  --no-services     Skip service changes\n  --standalone      Persistently opt out of mesh participation\n  --plain           Omit terminal artwork\n  --force           Restage the selected release\n  --replace         Permit replacement of conflicting commands"
                );
            }
        }
        Some("doctor" | "status" | "version") => {
            println!("Usage: ndu {} [--json]", topic.unwrap());
        }
        Some("rollback" | "uninstall") => {
            println!("Usage: ndu {} [--quiet]", topic.unwrap());
        }
        Some("skills") => println!(
            "Usage: ndu skills <install|update|list|remove> [--skill-harness NAME]... [--quiet]\n\nHarnesses: agents, codex, claude, opencode, agy\nUse ndu skills list --json for machine-readable output."
        ),
        Some("mesh") => println!(
            "Usage: ndu mesh [status|peers|enable|disable|reset|lan <allow|deny|forget|enable|disable|reset> [SCOPE]] [--json]"
        ),
        Some("build") => {
            crate::build_client::run([OsString::from("--help")].into_iter());
        }
        Some("help") => println!("Usage: ndu help [command]"),
        Some(other) => return Err(format!("unknown command {other}")),
    }
    Ok(())
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .filter(|value| !value.is_empty() && !value.starts_with('-'))
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn release_options(
    command: &str,
    mut args: impl Iterator<Item = String>,
) -> Result<(Options, bool), String> {
    let mut options = Options::default();
    let mut json = false;
    let select = matches!(command, "install" | "update" | "check");
    let install = matches!(command, "install" | "update");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--channel" if select => {
                let channel = value(&mut args, &arg)?;
                if !matches!(
                    channel.as_str(),
                    "alpha" | "beta" | "stable" | "dev" | "release"
                ) {
                    return Err("--channel must be alpha, beta or stable".into());
                }
                options.channel = channel;
            }
            "--version" if select => options.version = Some(value(&mut args, &arg)?),
            "--manifest" if select => options.manifest = Some(value(&mut args, &arg)?),
            "--pinned-key" if select => options.pinned_key = Some(value(&mut args, &arg)?),
            "--visibility" if select => options.visibility = value(&mut args, &arg)?,
            "--quiet" | "-q" if command != "check" => options.quiet = true,
            "--plain" if install => options.plain = true,
            "--replace" if install => options.replace = true,
            "--force" if install => options.force = true,
            "--no-services" if install => options.no_services = true,
            "--standalone" if install => options.standalone = true,
            "--binaries-only" if install => {
                options.no_services = true;
                options.no_skills = true;
            }
            "--json" if command == "check" => json = true,
            _ => return Err(format!("unknown option {arg} for ndu {command}")),
        }
    }
    Ok((options, json))
}

fn skill_options(
    mut args: impl Iterator<Item = String>,
) -> Result<(Action, Vec<String>, bool, bool), String> {
    let action = match args.next().as_deref() {
        Some("install") => Action::Install,
        Some("update") => Action::Update,
        Some("list") => Action::List,
        Some("remove") => Action::Remove,
        _ => return Err("choose a skills action: install, update, list or remove".into()),
    };
    let mut harnesses = Vec::new();
    let mut quiet = false;
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--skill-harness" => harnesses.push(value(&mut args, &arg)?),
            "--quiet" | "-q" => quiet = true,
            "--json" if action == Action::List => json = true,
            _ => return Err(format!("unknown skills option {arg}")),
        }
    }
    Ok((action, harnesses, quiet, json))
}

fn json_output(report: impl Serialize) -> Result<(), String> {
    let line = serde_json::to_string(&report).map_err(|e| e.to_string())?;
    println!("{line}");
    Ok(())
}

fn locate_release(path: &Path) -> Result<Option<ActiveManifest>, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => read_active_manifest(&path.join("release.json")).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Cannot inspect {}: {e}", path.display())),
    }
}

fn print_versions(release: &ActiveManifest) {
    println!("Suite release: {}", release.installer.version);
    for (name, tool) in &release.tools {
        println!("{name}: {}", tool.version);
    }
    if let Some(meshd) = &release.meshd {
        println!("meshd: {}", meshd.version);
    }
}

fn inspection(command: &str, json: bool) -> Result<i32, String> {
    let home = home_dir();
    let root = home
        .as_ref()
        .map(|home| home.join(".local/share/ndx-dev-utils"));
    let active = root
        .as_ref()
        .map_err(|error| error.to_string())
        .and_then(|root| locate_release(&root.join("current")));
    if command == "version" {
        let version = env!("CARGO_PKG_VERSION");
        if json {
            json_output(json!({
                "version": version,
                "active": active.as_ref().ok().and_then(Option::as_ref),
                "error": active.as_ref().err()
            }))?;
        } else {
            println!("ndu {version}");
            if let Ok(Some(active)) = &active {
                print_versions(active);
            } else if let Err(error) = &active {
                eprintln!("ndu: {error}");
            }
        }
        return Ok(0);
    }

    let runtime = home
        .as_ref()
        .ok()
        .map(|home| runtime::Runtime::inspect(home));
    let mesh = mesh_setup::report()
        .unwrap_or_else(|error| json!({"state":"unavailable", "readiness_error":error}));
    if command == "status" {
        let previous = root
            .as_ref()
            .map_err(|error| error.to_string())
            .and_then(|root| locate_release(&root.join("previous")));
        if json {
            json_output(json!({
                "active": active.as_ref().ok().and_then(Option::as_ref),
                "active_error": active.as_ref().err(),
                "previous": previous.as_ref().ok().and_then(Option::as_ref),
                "mesh": mesh,
                "previous_error": previous.as_ref().err(),
                "runtime": runtime,
            }))?;
        } else {
            match &active {
                Ok(Some(release)) => print_versions(release),
                Ok(None) => println!("No active suite installation"),
                Err(error) => eprintln!("ndu: {error}"),
            }
            if let Some(runtime) = &runtime {
                runtime.print(false);
            }
            mesh_setup::print_report(&mesh, false);
            match &previous {
                Ok(Some(release)) => {
                    println!("Previous suite release: {}", release.installer.version)
                }
                Ok(None) => println!("No previous suite installation"),
                Err(error) => eprintln!("ndu: {error}"),
            }
        }
        return Ok(i32::from(active.is_err() || previous.is_err()));
    }

    let mut problems = Vec::new();
    let host = target_host();
    if let Err(error) = &host {
        problems.push(error.clone());
    }
    if let Ok(home) = &home {
        let bin = home.join(".local/bin");
        let search: Vec<PathBuf> = env::var_os("PATH")
            .map(|path| env::split_paths(&path).collect())
            .unwrap_or_default();
        if !search.contains(&bin) {
            problems.push(format!("Add {} to PATH", bin.display()));
        }
        if let Ok(Some(release)) = &active {
            let current = root.unwrap().join("current");
            if let Ok(host) = &host
                && host != &release.host
            {
                problems.push(format!(
                    "Installed target {} differs from this host ({host})",
                    release.host
                ));
            }
            diagnose_commands(release, &current, &bin, &search, &mut problems);
        }
    }
    match &active {
        Err(error) => problems.push(error.clone()),
        Ok(None) => problems.push("No active suite installation. Run ndu install.".into()),
        Ok(Some(_)) => {}
    }
    if json {
        json_output(json!({
            "mesh": mesh,
            "healthy": problems.is_empty(),
            "host": host.ok(),
            "active": active.as_ref().ok().and_then(Option::as_ref),
            "problems": problems,
            "runtime": runtime,
        }))?;
    } else {
        if problems.is_empty() {
            println!("NDU installation checks passed");
        } else {
            for problem in &problems {
                println!("{problem}");
            }
        }
        if let Some(runtime) = &runtime {
            runtime.print(true);
        }
        mesh_setup::print_report(&mesh, false);
    }
    Ok(i32::from(!problems.is_empty()))
}

fn diagnose_commands(
    release: &ActiveManifest,
    current: &Path,
    bin: &Path,
    search: &[PathBuf],
    problems: &mut Vec<String>,
) {
    let mut names = BTreeSet::from(["ndx-dev-utils", "sleepi", "resource-cop"]);
    if release.installer.ndu_command {
        names.insert("ndu");
    }
    if release.meshd.is_some() {
        names.insert("meshd");
    }
    names.extend(release.tools.values().flat_map(|tool| {
        tool.hashes.keys().filter_map(|name| {
            (!name.ends_with(".whl") && validate_asset_path(name).is_ok()).then_some(name.as_str())
        })
    }));
    for name in names {
        let managed = bin.join(name);
        let expected = current.join(name);
        if !executable(&expected) {
            problems.push(format!(
                "Missing or nonexecutable command {}",
                expected.display()
            ));
        }
        if fs::read_link(&managed).as_ref().ok() != Some(&expected) {
            problems.push(format!(
                "Expected {} to link to {}",
                managed.display(),
                expected.display()
            ));
        }
        if let Some(found) = search
            .iter()
            .map(|dir| dir.join(name))
            .find(|p| executable(p))
            && found.canonicalize().ok() != expected.canonicalize().ok()
        {
            problems.push(format!("PATH resolves {name} to {}", found.display()));
        }
    }
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

pub fn offer_mesh(options: &Options) {
    if let Err(error) = mesh_setup::offer(options) {
        eprintln!("ndu: {error}");
    }
}

pub fn offer_setup(options: &Options) -> Result<(), String> {
    if options.quiet || options.no_skills {
        return Ok(());
    }
    let Some(mut tty) = terminal::open() else {
        return Ok(());
    };
    if !options.no_services
        && let Err(error) = terminal::offer_path(&mut tty)
    {
        eprintln!("ndu: {error}. Add ~/.local/bin to PATH in your shell startup configuration.");
    }
    if let Err(error) = skills::offer_install(|question| terminal::confirm(&mut tty, question)) {
        eprintln!("ndu: {error}");
    }
    Ok(())
}

pub fn run(args: impl Iterator<Item = OsString>) -> i32 {
    let Some(mut args) = args
        .map(|arg| arg.into_string().ok())
        .collect::<Option<Vec<_>>>()
    else {
        eprintln!("ndu: command arguments must be valid UTF-8");
        return 2;
    };
    if args.is_empty() {
        println!("{INTRO}\n{USAGE}\nRun ndu help for command details.");
        return 0;
    }
    let command = args.remove(0);
    let invalid = |error: String| {
        eprintln!("ndu: {error}\n{USAGE}");
        2
    };
    if matches!(command.as_str(), "help" | "--help" | "-h") {
        if args.len() > 1 {
            return invalid("help accepts one command".into());
        }
        return help(args.first().map(String::as_str)).map_or_else(invalid, |()| 0);
    }
    let command = if command == "--version" {
        "version"
    } else {
        &command
    };
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        return help(Some(command)).map_or_else(invalid, |()| 0);
    }

    let result = match command {
        "install" | "update" | "check" | "rollback" | "uninstall" => {
            let (mut options, json) = match release_options(command, args.into_iter()) {
                Ok(parsed) => parsed,
                Err(error) => return invalid(error),
            };
            if json {
                options.quiet = true;
            }
            match command {
                "rollback" => updater::rollback(&options).map(|()| 0),
                "uninstall" => updater::uninstall(&options).map(|()| 0),
                "check" => updater::check(&options).and_then(|(selected, installed)| {
                    let update = match installed.as_deref() {
                        None => true,
                        Some(installed) => match (parse_semver(&selected), parse_semver(installed))
                        {
                            (Ok(selected), Ok(installed)) => selected > installed,
                            _ => selected != installed,
                        },
                    };
                    if json {
                        json_output(json!({
                            "selected_version": selected,
                            "installed_version": installed,
                            "update_available": update,
                        }))?;
                    } else {
                        println!("Installed: {}", installed.as_deref().unwrap_or("none"));
                        println!("Selected: {selected}");
                        if installed.as_ref() == Some(&selected) {
                            println!("The selected release is already installed.");
                        }
                    }
                    Ok(0)
                }),
                _ => updater::install(&options)
                    .and_then(|()| {
                        offer_mesh(&options);
                        if command == "install" {
                            offer_setup(&options)
                        } else {
                            Ok(())
                        }
                    })
                    .map(|()| 0),
            }
        }
        "mesh" => mesh_setup::run(&args),
        "doctor" | "status" | "version" => {
            if !args.is_empty() && args != ["--json"] {
                return invalid(format!("usage: ndu {command} [--json]"));
            }
            inspection(command, !args.is_empty())
        }
        "skills" => {
            let (action, harnesses, quiet, json) = match skill_options(args.into_iter()) {
                Ok(parsed) => parsed,
                Err(error) => return invalid(error),
            };
            if json {
                skills::list_json(&harnesses)
            } else {
                skills::run(action, &harnesses, quiet)
            }
            .map(|()| 0)
        }
        _ => return invalid(format!("unknown command {command}")),
    };
    result.unwrap_or_else(|error| {
        eprintln!("ndu: {error}\nSee {WIKI_URL}");
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_options_and_binaries_only() {
        let args = [
            "--channel",
            "beta",
            "--version",
            "v1.0.0-beta.2",
            "--binaries-only",
        ];
        let (options, json) =
            release_options("update", args.map(String::from).into_iter()).unwrap();
        assert_eq!(options.channel, "beta");
        assert_eq!(options.version.as_deref(), Some("v1.0.0-beta.2"));
        assert!(options.no_services && options.no_skills && !json);
        assert!(release_options("check", ["--force".into()].into_iter()).is_err());
        assert!(release_options("install", ["--json".into()].into_iter()).is_err());
    }

    #[test]
    fn rejects_missing_selection_and_action_arguments() {
        assert!(
            release_options(
                "update",
                ["--version", "--quiet"].map(String::from).into_iter()
            )
            .is_err()
        );
        assert!(skill_options(["list", "--skill-harness"].map(String::from).into_iter()).is_err());
        assert!(skill_options(["remove", "--json"].map(String::from).into_iter()).is_err());
    }
}
