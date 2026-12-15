use super::local;
use serde_json::{json, Value};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const UNIT: &str = "ndu-meshd.service";
const MARKER: &str = "# Managed by NDU meshd.\n";

pub fn inspect(operation: &str, json: bool) -> io::Result<()> {
    let result = match request(operation)? {
        Some(result) => result,
        None => {
            let configured = match unit_path() {
                Ok(path) => read_unit(&path)?.is_some(),
                Err(_) => false,
            };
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
        Err(error)
            if env::var_os("XDG_RUNTIME_DIR").is_none_or(|value| value.is_empty())
                || error.kind() == io::ErrorKind::NotFound =>
        {
            return Ok(None)
        }
        Err(error) => return Err(error),
    };
    match fs::symlink_metadata(&path) {
        Ok(metadata) if !is_private_socket(&metadata) => {
            return Err(io::Error::other("unsafe meshd control socket"))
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
            return Ok(None)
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
    BufReader::new(stream).take(4096).read_line(&mut response)?;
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
    require_manager()?;
    let path = unit_path()?;
    let content = unit_content(&env::current_exe()?)?;
    match read_unit(&path)? {
        Some(existing) if existing != content => {
            return Err(io::Error::other(
                "meshd unit differs from this executable; disable it before enabling again",
            ))
        }
        Some(_) => (),
        None => {
            fs::create_dir_all(path.parent().expect("unit has parent"))?;
            publish_unit(&path, &content)?;
        }
    }
    manager(&["daemon-reload"])?;
    manager(&["enable", "--now", UNIT])
}

pub fn disable() -> io::Result<()> {
    require_manager()?;
    let path = unit_path()?;
    if read_unit(&path)?.is_some() {
        manager(&["disable", "--now", UNIT])?;
        fs::remove_file(path)?;
        manager(&["daemon-reload"])?;
    }
    stop()
}

fn unit_path() -> io::Result<PathBuf> {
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

fn unit_content(executable: &Path) -> io::Result<String> {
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

fn manager(args: &[&str]) -> io::Result<()> {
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
