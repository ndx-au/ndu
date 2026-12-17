use std::env;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const UNIT: &str = "ndu-meshd.service";
pub const MARKER: &str = "# Managed by NDU meshd.\n";

pub fn unit_path() -> io::Result<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|path| !path.is_empty())
                .map(|path| PathBuf::from(path).join(".config"))
        })
        .ok_or_else(|| io::Error::other("XDG_CONFIG_HOME or HOME is required"))?;
    if !config.is_absolute() {
        return Err(io::Error::other(
            "meshd configuration directory must be absolute",
        ));
    }
    Ok(config.join("systemd/user").join(UNIT))
}

pub fn unit_content(executable: &Path) -> io::Result<String> {
    let path = executable
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("meshd path is unsupported by the service unit"))?;
    let escaped = path
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    Ok(format!(
        "{MARKER}[Unit]\nDescription=NDU Mesh v1 daemon\n\n[Service]\nExecStart=\"{escaped}\" run --persistent\n\n[Install]\nWantedBy=default.target\n"
    ))
}

pub fn executable_for_unit(executable: PathBuf) -> PathBuf {
    // The release directory changes on upgrade. Use the installer-owned alias
    // when this is the active installed executable.
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return executable;
    };
    let candidate = home.join(".local/bin/meshd");
    let target = home.join(".local/share/ndx-dev-utils/current/meshd");
    if target.is_absolute()
        && fs::read_link(&candidate).ok().as_ref() == Some(&target)
        && fs::canonicalize(target).ok().as_ref() == Some(&executable)
    {
        return candidate;
    }
    executable
}

fn matching_unit(path: &Path, expected: &str) -> io::Result<Option<Metadata>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error)
            if error.kind() == io::ErrorKind::NotFound
                || error.raw_os_error() == Some(libc::ELOOP) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    // SAFETY: geteuid has no preconditions.
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o022 != 0
        || metadata.len() != expected.len() as u64
    {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(expected.len() as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok((bytes == expected.as_bytes()).then_some(metadata))
}

pub fn installed_unit_exists(executable: &Path) -> io::Result<bool> {
    Ok(automatic_state(executable)? == "managed"
        || (cfg!(target_os = "linux")
            && matching_unit(&unit_path()?, &unit_content(executable)?)?.is_some()))
}

pub fn disable_installed_unit(executable: &Path) -> io::Result<()> {
    if automatic_state(executable)? == "managed" {
        return disable_automatic(executable);
    }
    if !cfg!(target_os = "linux") {
        return Ok(());
    }
    let path = unit_path()?;
    let expected = unit_content(executable)?;
    let Some(identity) = matching_unit(&path, &expected)? else {
        return Ok(());
    };
    manager(&["disable", "--now", UNIT])?;
    let current = matching_unit(&path, &expected)?;
    if current.is_some_and(|entry| entry.dev() == identity.dev() && entry.ino() == identity.ino()) {
        fs::remove_file(path)?;
        manager(&["daemon-reload"])?;
    }
    Ok(())
}

pub fn manager(args: &[&str]) -> io::Result<()> {
    let result = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()?;
    if result.status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "systemctl --user {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&result.stderr).trim()
    )))
}

const LABEL: &str = "video.ndx.ndu-meshd";

pub fn config_dir() -> io::Result<PathBuf> {
    let path = env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("An absolute XDG_CONFIG_HOME or HOME is required"))?;
    Ok(path.join("ndu"))
}

pub fn disabled_reason() -> Option<&'static str> {
    if env::var_os("NDU_MESH_DISABLED").is_some_and(|value| value == "1") {
        return Some("administratively-disabled");
    }
    match config_dir().ok()?.join("mesh-disabled").symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        _ => Some("user-disabled"),
    }
}

pub fn set_user_disabled(disabled: bool) -> io::Result<()> {
    let path = config_dir()?.join("mesh-disabled");
    if disabled {
        fs::create_dir_all(path.parent().unwrap())?;
        match publish(&path, "") {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            result => result,
        }
    } else {
        match fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

pub fn mesh_manager() -> &'static str {
    if cfg!(target_os = "macos") {
        "launchd"
    } else if cfg!(target_os = "linux") {
        "systemd"
    } else {
        "unsupported"
    }
}

fn launch_domain() -> String {
    // SAFETY: geteuid has no preconditions.
    format!("gui/{}", unsafe { libc::geteuid() })
}

fn launch_target() -> String {
    format!("{}/{LABEL}", launch_domain())
}

fn launchctl(args: &[&str]) -> io::Result<()> {
    let output = Command::new("launchctl").args(args).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "launchctl {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    )))
}

pub fn check_manager() -> io::Result<()> {
    match mesh_manager() {
        "systemd" => manager(&["show-environment"]),
        "launchd" => launchctl(&["print", &launch_domain()]),
        _ => Err(io::Error::other("No supported user service manager")),
    }
}

fn automatic_path() -> io::Result<PathBuf> {
    if mesh_manager() == "launchd" {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| io::Error::other("An absolute HOME is required"))?;
        Ok(home
            .join("Library/LaunchAgents")
            .join(format!("{LABEL}.plist")))
    } else {
        unit_path()
    }
}

fn automatic_content(executable: &Path) -> io::Result<String> {
    let config = config_dir()?;
    let config = config
        .parent()
        .unwrap()
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Unsupported mesh configuration path"))?;
    if mesh_manager() != "launchd" {
        let config = config
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%");
        return unit_content(executable).map(|value| {
            value.replace(
                " run --persistent\n",
                &format!(" run --auto --persistent\nEnvironment=\"XDG_CONFIG_HOME={config}\"\n"),
            )
        });
    }
    let path = executable
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("meshd path is unsupported by LaunchAgents"))?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let config = config
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>Label</key><string>{LABEL}</string>\n\
         <key>ProgramArguments</key><array><string>{path}</string><string>run</string><string>--auto</string><string>--persistent</string></array>\n\
         <key>EnvironmentVariables</key><dict><key>XDG_CONFIG_HOME</key><string>{config}</string></dict>\n\
         <key>RunAtLoad</key><true/>\n\
         </dict></plist>\n"
    ))
}

fn publish(path: &Path, content: &str) -> io::Result<()> {
    use std::io::Write;
    let temporary = path.with_extension(format!("pending-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| {
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        fs::hard_link(&temporary, path)
    })();
    let _ = fs::remove_file(temporary);
    result
}

pub fn automatic_state(executable: &Path) -> io::Result<&'static str> {
    let path = automatic_path()?;
    if matching_unit(&path, &automatic_content(executable)?)?.is_some() {
        return Ok("managed");
    }
    match path.symlink_metadata() {
        Ok(_) => Ok("conflict"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok("unconfigured"),
        Err(error) => Err(error),
    }
}

pub fn enable_automatic(executable: &Path, restart: bool) -> io::Result<()> {
    if let Some(reason) = disabled_reason() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, reason));
    }
    let path = automatic_path()?;
    let state = automatic_state(executable)?;
    if state == "conflict" {
        return Err(io::Error::other(format!(
            "Existing service at {} is owned separately. Its owner controls its listeners.",
            path.display()
        )));
    }
    check_manager()?;
    if state == "unconfigured" {
        let broker = Command::new(executable)
            .args(["status", "--json"])
            .output()?;
        if !broker.status.success() {
            return Err(io::Error::other(format!(
                "Cannot verify the existing mesh endpoint. {}",
                String::from_utf8_lossy(&broker.stderr).trim()
            )));
        }
        let result: serde_json::Value =
            serde_json::from_slice(&broker.stdout).map_err(io::Error::other)?;
        if result["state"] == "running" || result["local"].is_object() {
            return Err(io::Error::other(
                "A broker already owns the local mesh endpoint",
            ));
        }
        if mesh_manager() == "systemd" {
            let fragment = Command::new("systemctl")
                .args(["--user", "show", "--property=FragmentPath", "--value", UNIT])
                .output()?;
            if fragment.status.success()
                && !String::from_utf8_lossy(&fragment.stdout).trim().is_empty()
            {
                return Err(io::Error::other(
                    "A separately owned systemd service already uses the mesh unit name",
                ));
            }
        } else if launchctl(&["print", &launch_target()]).is_ok() {
            return Err(io::Error::other(
                "A separately owned LaunchAgent already uses the mesh service label",
            ));
        }
        fs::create_dir_all(path.parent().unwrap())?;
        publish(&path, &automatic_content(executable)?)?;
    }
    if mesh_manager() == "launchd" {
        let target = launch_target();
        if launchctl(&["print", &target]).is_err() {
            let path = path
                .to_str()
                .ok_or_else(|| io::Error::other("Unsupported LaunchAgent path"))?;
            launchctl(&["bootstrap", &launch_domain(), path])?;
        } else if restart {
            launchctl(&["kickstart", "-k", &target])?;
        }
        return launchctl(&["print", &target]);
    }
    if state == "managed"
        && manager(&["is-enabled", "--quiet", UNIT]).is_ok()
        && manager(&["is-active", "--quiet", UNIT]).is_ok()
    {
        return if restart {
            manager(&["restart", UNIT])
        } else {
            Ok(())
        };
    }
    manager(&["daemon-reload"])?;
    manager(&["enable", "--now", UNIT])?;
    manager(&["is-enabled", "--quiet", UNIT])?;
    manager(&["is-active", "--quiet", UNIT])
}

pub fn suspend_automatic(executable: &Path) -> io::Result<()> {
    if automatic_state(executable)? != "managed" {
        return Ok(());
    }
    if mesh_manager() == "launchd" {
        check_manager()?;
        let target = launch_target();
        if launchctl(&["print", &target]).is_ok() {
            launchctl(&["bootout", &target])?;
        }
    } else {
        manager(&["disable", "--now", UNIT])?;
    }
    Ok(())
}

pub fn disable_automatic(executable: &Path) -> io::Result<()> {
    let path = automatic_path()?;
    let expected = automatic_content(executable)?;
    let Some(identity) = matching_unit(&path, &expected)? else {
        return Ok(());
    };
    suspend_automatic(executable)?;
    let current = matching_unit(&path, &expected)?;
    if current.is_some_and(|entry| entry.dev() == identity.dev() && entry.ino() == identity.ino()) {
        fs::remove_file(path)?;
        if mesh_manager() == "systemd" {
            manager(&["daemon-reload"])?;
        }
    }
    Ok(())
}

pub fn supports_automatic(executable: &Path) -> bool {
    Command::new(executable)
        .arg("lan-scope")
        .output()
        .ok()
        .is_some_and(|output| {
            output.status.success()
                && serde_json::from_slice::<serde_json::Value>(&output.stdout)
                    .ok()
                    .is_some_and(|value| value.get("scope").is_some())
        })
}
