use super::{executable, terminal};
use ndx_dev_utils::mesh_unit::{UNIT, manager, unit_path};
use ndx_dev_utils::updater::{Progress, home_dir, read_active_manifest};
use std::fs::File;
use std::process::{Command, Stdio};

pub fn offer(tty: &mut File, plain: bool) -> Result<(), String> {
    let home = home_dir()?;
    let current = home.join(".local/share/ndx-dev-utils/current");
    let release = read_active_manifest(&current.join("release.json"))?;
    if release.meshd.is_none() {
        return Ok(());
    }
    let meshd = current.join("meshd");
    if !executable(&meshd) {
        return Err(
            "Installed meshd is unavailable. Run ndu doctor to inspect the installation.".into(),
        );
    }
    let progress = Progress::new(false, plain);
    if !cfg!(target_os = "linux")
        || progress
            .activity("Checking the systemd user session for meshd", || {
                manager(&["show-environment"])
            })
            .is_err()
    {
        println!(
            "Mesh persistence requires a Linux systemd user session. Run ~/.local/bin/meshd status for details."
        );
        return Ok(());
    }
    if manager(&["is-enabled", "--quiet", UNIT]).is_ok()
        && manager(&["is-active", "--quiet", UNIT]).is_ok()
    {
        println!(
            "Mesh user service is already active. Run ~/.local/bin/meshd status to inspect it."
        );
        return Ok(());
    }
    let unit =
        unit_path().map_err(|error| format!("Cannot find the mesh unit location: {error}"))?;
    println!(
        "Mesh provides read-only telemetry to local clients running as your user. This setup opens no LAN or tailnet listener."
    );
    println!("User service file: {}", unit.display());
    if !terminal::confirm(
        tty,
        "Enable and start meshd as a persistent local user service?",
    )? {
        println!("Skipped mesh setup. Run ~/.local/bin/meshd enable to opt in later.");
        return Ok(());
    }
    let run = |action| {
        let mut command = Command::new(&meshd);
        command.arg(action).stdin(Stdio::null());
        if plain {
            command.env("TERM", "dumb");
        }
        command
            .status()
            .map_err(|error| format!("Cannot run meshd {action}: {error}"))
    };
    if !run("enable")?.success() {
        return Err("Mesh setup did not complete. After resolving the service error, retry ~/.local/bin/meshd enable.".into());
    }

    // The enable command verifies systemd state. Status also reports local IPC
    // and discovery scope, which can take a moment to initialize at startup.
    if !run("status")?.success() {
        return Err("Mesh status could not be checked. Retry ~/.local/bin/meshd status.".into());
    }
    Ok(())
}
