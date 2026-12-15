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
    Ok(cfg!(target_os = "linux")
        && matching_unit(&unit_path()?, &unit_content(executable)?)?.is_some())
}

pub fn disable_installed_unit(executable: &Path) -> io::Result<()> {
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
