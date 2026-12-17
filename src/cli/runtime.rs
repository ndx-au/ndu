use serde::Serialize;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

#[derive(Serialize)]
pub struct Runtime {
    pub runtime_dir: Option<PathBuf>,
    pub runtime_dir_ready: bool,
    pub sleepi_config: Config,
    pub sleepi_status_socket_present: bool,
    pub resource_cop_socket: Option<PathBuf>,
    pub mesh_control_socket: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Config {
    pub path: PathBuf,
    pub state: &'static str,
}

impl Runtime {
    pub fn inspect(home: &Path) -> Self {
        let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let runtime_dir_ready = runtime_dir.as_deref().is_some_and(ready_runtime_dir);
        let rcop_user_socket = runtime_dir
            .as_ref()
            .map(|dir| dir.join("resource-cop/daemon.sock"))
            .or_else(|| {
                cfg!(target_os = "macos")
                    .then(|| home.join(".local/share/resource-cop/run/resource-cop/daemon.sock"))
            });
        let resource_cop_socket = rcop_user_socket.filter(|path| is_socket(path)).or_else(|| {
            let system = PathBuf::from("/run/resource-cop/daemon.sock");
            is_socket(&system).then_some(system)
        });
        let fallback = home.join(".local/state/ndu/run");
        let mesh_control_socket = runtime_dir
            .as_ref()
            .or(Some(&fallback))
            .filter(|path| ready_runtime_dir(path))
            .map(|dir| dir.join("ndu/meshd-control.sock"))
            .filter(|path| is_socket(path));
        let sleepi_dir = runtime_dir
            .as_deref()
            .unwrap_or_else(|| Path::new("/tmp"))
            .join(format!("sleepi-{}", user_id()));
        let sleepi_status_socket_present = fs::read_dir(sleepi_dir).is_ok_and(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|suffix| suffix == "sock")
                    && entry.file_type().is_ok_and(|kind| kind.is_socket())
            })
        });
        let path = home.join(".sleepi/config.json");
        let state = match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= 1024 * 1024 => {
                match fs::read(&path) {
                    Ok(raw)
                        if serde_json::from_slice::<serde_json::Value>(&raw)
                            .is_ok_and(|value| value.is_object()) =>
                    {
                        "json_object"
                    }
                    Ok(_) => "invalid_json",
                    Err(_) => "unreadable",
                }
            }
            Ok(_) => "unsupported_file",
            Err(error) if error.kind() == io::ErrorKind::NotFound => "missing",
            Err(_) => "unreadable",
        };
        Self {
            runtime_dir,
            runtime_dir_ready,
            sleepi_config: Config { path, state },
            sleepi_status_socket_present,
            resource_cop_socket,
            mesh_control_socket,
        }
    }

    pub fn print(&self, diagnose: bool) {
        println!(
            "Sleepi configuration: {} ({})",
            self.sleepi_config.path.display(),
            self.sleepi_config.state
        );
        println!(
            "Sleepi status socket: {}",
            if self.sleepi_status_socket_present {
                "present"
            } else {
                "absent"
            }
        );
        print_socket("Resource Cop socket", self.resource_cop_socket.as_deref());
        print_socket("Mesh control socket", self.mesh_control_socket.as_deref());
        if diagnose {
            if self.runtime_dir.is_some() && !self.runtime_dir_ready {
                println!(
                    "Mesh requires XDG_RUNTIME_DIR to be an absolute directory owned by this user with mode 0700."
                );
            }
            if self.sleepi_config.state == "missing" {
                println!("Sleepi creates its default configuration on first run.");
            } else if self.sleepi_config.state != "json_object" {
                println!(
                    "Check the Sleepi configuration with sleepi --validate-config {}.",
                    self.sleepi_config.path.display()
                );
            }
            println!("Verify live responses with rcop status, sleepi status and ndu mesh status.");
        }
    }
}

fn user_id() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

fn ready_runtime_dir(path: &Path) -> bool {
    path.is_absolute()
        && fs::symlink_metadata(path).is_ok_and(|metadata| {
            metadata.is_dir()
                && metadata.uid() == user_id()
                && metadata.permissions().mode() & 0o7777 == 0o700
        })
}

fn is_socket(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_socket())
}

fn print_socket(label: &str, path: Option<&Path>) {
    match path {
        Some(path) => println!("{label}: {}", path.display()),
        None => println!("{label}: absent"),
    }
}
