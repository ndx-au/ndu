use super::local;
use ndx_dev_utils::mesh_unit::{
    self, MARKER, UNIT, executable_for_unit, manager, unit_content, unit_path,
};
use ndx_dev_utils::updater::Progress;
use serde_json::{Value, json};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, IsTerminal, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub fn inspect(operation: &str, json: bool) -> io::Result<()> {
    let progress = Progress::new(json || !io::stderr().is_terminal(), false);
    let result = match progress.activity(format_args!("Requesting mesh {operation}"), || {
        request(operation)
    })? {
        Some(result) => result,
        None => {
            let executable = executable_for_unit(env::current_exe()?);
            let configured = mesh_unit::installed_unit_exists(&executable)?;
            report(
                operation,
                if configured { "degraded" } else { "disabled" },
                configured,
            )
        }
    };
    if json {
        println!("{result}");
    } else {
        let state = result["state"].as_str().unwrap_or("degraded");
        let interfaces = result["interfaces"]
            .as_array()
            .map_or_else(Vec::new, |values| {
                values.iter().filter_map(Value::as_str).collect()
            });
        let scope = if interfaces.is_empty() {
            "none".into()
        } else {
            interfaces.join(", ")
        };
        println!("Mesh {state}. Discovery scope: {scope}.");
        if operation == "peers" {
            let peers = result["peers"].as_array().map_or(&[][..], Vec::as_slice);
            if peers.is_empty() {
                println!("No discovered peers.");
            }
            for peer in peers {
                let id = peer["peer"].as_str().unwrap_or("unknown");
                let state = peer["state"].as_str().unwrap_or("unknown");
                if let Some(transport) = peer["transport"].as_str() {
                    println!("{id}  {transport}  {state}");
                } else {
                    println!("{id}  {state}");
                }
            }
        }
    }
    Ok(())
}

pub fn report(operation: &str, state: &str, persistent: bool) -> Value {
    let mut result = json!({"state": state, "persistent": persistent, "interfaces": []});
    if operation == "peers" {
        result["peers"] = json!([]);
    }
    result
}

pub fn stop() -> io::Result<()> {
    request("stop").map(|_| ())
}

fn request(operation: &str) -> io::Result<Option<Value>> {
    let path = match local::directory() {
        Ok(directory) => directory.join("meshd-control.sock"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !is_private_socket(&metadata) => {
            return Err(io::Error::other("unsafe meshd control socket"));
        }
        Ok(_) => (),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    let mut stream = match UnixStream::connect(path) {
        Ok(stream) => stream,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    if !local::same_user(&stream) {
        return Err(io::Error::other(
            "meshd control peer does not belong to the current user",
        ));
    }
    let timeout = Some(Duration::from_secs(2));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    writeln!(stream, "{operation}")?;
    let mut response = String::new();
    use std::io::Read;
    BufReader::new(stream)
        .take(1_048_577)
        .read_line(&mut response)?;
    if response.len() > 1_048_576 {
        return Err(io::Error::other(
            "meshd control response exceeds the size limit",
        ));
    }
    serde_json::from_str(&response)
        .map(Some)
        .map_err(io::Error::other)
}

fn is_private_socket(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    metadata.file_type().is_socket()
        && metadata.uid() == local::owner()
        && metadata.mode() & 0o7777 == 0o600
}

pub fn enable() -> io::Result<()> {
    if let Some(reason) = mesh_unit::disabled_reason() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, reason));
    }
    let executable = executable_for_unit(env::current_exe()?);
    if cfg!(target_os = "macos") || mesh_unit::automatic_state(&executable)? == "managed" {
        return mesh_unit::enable_automatic(&executable, false);
    }
    require_manager()?;
    let path = unit_path()?;
    let content = unit_content(&executable_for_unit(env::current_exe()?))?;
    match read_unit(&path)? {
        Some(existing) if existing != content => {
            return Err(io::Error::other(
                "meshd unit differs from this executable; inspect it before retrying",
            ));
        }
        Some(_) => {
            if manager(&["is-enabled", "--quiet", UNIT]).is_ok()
                && manager(&["is-active", "--quiet", UNIT]).is_ok()
            {
                println!(
                    "Mesh user service is already enabled and active ({}).",
                    path.display()
                );
                return Ok(());
            }
            println!("Reusing mesh user service file {}.", path.display());
        }
        None => {
            fs::create_dir_all(path.parent().expect("unit has parent"))?;
            publish_unit(&path, &content)?;
            println!("Installed mesh user service file {}.", path.display());
        }
    }
    let progress = Progress::new(false, false);
    progress.activity("Running systemctl --user daemon-reload", || {
        manager(&["daemon-reload"])
    })?;
    progress.activity(
        format_args!("Running systemctl --user enable --now {UNIT}"),
        || manager(&["enable", "--now", UNIT]),
    )?;
    progress.activity(
        format_args!("Verifying {UNIT} is enabled and active"),
        || {
            manager(&["is-enabled", "--quiet", UNIT])?;
            manager(&["is-active", "--quiet", UNIT])
        },
    )?;
    println!(
        "Mesh user service is enabled and active. Local read-only telemetry uses the user socket. No network listener is configured."
    );
    println!("Run meshd status to inspect the service or meshd disable to turn it off.");
    Ok(())
}

pub fn disable() -> io::Result<()> {
    let executable = executable_for_unit(env::current_exe()?);
    if cfg!(target_os = "macos") || mesh_unit::automatic_state(&executable)? == "managed" {
        mesh_unit::set_user_disabled(true)?;
        return mesh_unit::disable_automatic(&executable);
    }
    require_manager()?;
    let path = unit_path()?;
    if read_unit(&path)?
        .is_some_and(|text| unit_content(&executable).is_ok_and(|expected| text == expected))
    {
        let progress = Progress::new(false, false);
        progress.activity(
            format_args!("Running systemctl --user disable --now {UNIT}"),
            || manager(&["disable", "--now", UNIT]),
        )?;
        fs::remove_file(&path)?;
        println!("Removed mesh user service file {}.", path.display());
        progress.activity("Running systemctl --user daemon-reload", || {
            manager(&["daemon-reload"])
        })?;
    } else {
        println!("No managed mesh user service file at {}.", path.display());
    }
    stop()?;
    println!("Mesh persistence is disabled. Run meshd status to inspect the local endpoint.");
    Ok(())
}

fn read_unit(path: &Path) -> io::Result<Option<String>> {
    use std::io::Read;
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.uid() != local::owner() || metadata.mode() & 0o022 != 0 {
        return Err(io::Error::other("unsafe meshd user unit"));
    }
    let mut text = String::new();
    file.take(4097).read_to_string(&mut text)?;
    if !text.starts_with(MARKER) || text.len() > 4096 {
        return Err(io::Error::other(
            "refusing to replace or remove an unmanaged user unit",
        ));
    }
    Ok(Some(text))
}

fn publish_unit(path: &Path, content: &str) -> io::Result<()> {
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

fn require_manager() -> io::Result<()> {
    if cfg!(target_os = "linux") {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "persistent mesh requires a supported systemd user manager",
        ))
    }
}
