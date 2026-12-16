use ndx_dev_utils::manifest::{ActiveInstaller, ActiveManifest, ActiveTool};
use ndx_dev_utils::updater::target_host;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const INSTALLER: &str = env!("CARGO_BIN_EXE_ndx-dev-utils");
static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
    bin: PathBuf,
    current: PathBuf,
    command: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("ndu-cli-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let bin = root.join(".local/bin");
        let current = root.join(".local/share/ndx-dev-utils/current");
        let command = root.join("ndu");
        symlink(INSTALLER, &command).unwrap();
        Self {
            root,
            bin,
            current,
            command,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(&self.command)
            .env_clear()
            .env("HOME", &self.root)
            .env("PATH", &self.bin)
            .env("XDG_RUNTIME_DIR", self.root.join("runtime"))
            .args(args)
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str], expected_status: i32) -> Value {
        let result = self.run(args);
        assert_eq!(result.status.code(), Some(expected_status), "{result:?}");
        serde_json::from_slice(&result.stdout).unwrap()
    }

    fn write_active_release(&self) {
        let release = ActiveManifest {
            schema: 2,
            host: target_host().unwrap(),
            installer: ActiveInstaller {
                ndu_command: true,
                version: "1.0.0-beta.1".into(),
                publisher: "ndx-au/ndu".into(),
                digest: "unused-in-local-inspection".into(),
            },
            tools: BTreeMap::from([(
                "ops-mon".into(),
                ActiveTool {
                    version: "0.2.0".into(),
                    publisher: "ndx-au/ndu".into(),
                    hashes: BTreeMap::from([(
                        "ops-mon".into(),
                        "unused-in-local-inspection".into(),
                    )]),
                },
            )]),
            meshd: None,
        };
        fs::create_dir_all(&self.current).unwrap();
        fs::create_dir_all(&self.bin).unwrap();
        fs::write(
            self.current.join("release.json"),
            serde_json::to_vec(&release).unwrap(),
        )
        .unwrap();
        for name in ["ndu", "ndx-dev-utils", "resource-cop", "sleepi", "ops-mon"] {
            symlink(INSTALLER, self.current.join(name)).unwrap();
            symlink(self.current.join(name), self.bin.join(name)).unwrap();
        }
    }
}

#[test]
fn doctor_reports_local_configuration_and_provider_socket_presence() {
    let fixture = Fixture::new();
    fixture.write_active_release();
    let runtime = fixture.root.join("runtime");
    let rcop = runtime.join("resource-cop");
    fs::create_dir_all(&rcop).unwrap();
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
    let socket = rcop.join("daemon.sock");
    let _listener = UnixListener::bind(&socket).unwrap();
    fs::create_dir(fixture.root.join(".sleepi")).unwrap();
    fs::write(fixture.root.join(".sleepi/config.json"), "{ invalid").unwrap();
    let runtime = fixture.json(&["doctor", "--json"], 0)["runtime"].clone();
    assert_eq!(runtime["runtime_dir_ready"], true);
    assert_eq!(
        runtime["resource_cop_socket"],
        socket.to_string_lossy().as_ref()
    );
    assert_eq!(runtime["sleepi_config"]["state"], "invalid_json");
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn bare_command_and_local_inspections_are_passive() {
    let fixture = Fixture::new();
    let intro = fixture.run(&[]);
    assert!(intro.status.success());
    let intro = String::from_utf8(intro.stdout).unwrap();
    assert!(intro.contains("NDX Dev Utilities"));
    assert!(intro.contains("install|update|check|doctor|status"));
    assert!(fixture.json(&["status", "--json"], 0)["active"].is_null());
    assert_eq!(fixture.json(&["doctor", "--json"], 1)["healthy"], false);
    assert_eq!(
        fixture.json(&["version", "--json"], 0)["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(!fixture.root.join(".local").exists());
    assert_eq!(fixture.run(&["nonesuch"]).status.code(), Some(2));

    fixture.write_active_release();
    let status = fixture.json(&["status", "--json"], 0);
    assert_eq!(status["active"]["installer"]["version"], "1.0.0-beta.1");
    assert_eq!(status["active"]["tools"]["ops-mon"]["version"], "0.2.0");
    assert_eq!(fixture.json(&["doctor", "--json"], 0)["healthy"], true);
    fs::remove_file(fixture.bin.join("ops-mon")).unwrap();
    let problems = fixture.json(&["doctor", "--json"], 1);
    assert!(
        problems["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|problem| { problem.as_str().unwrap().contains("ops-mon") })
    );
}

#[test]
fn legacy_and_new_skill_commands_share_ownership() {
    let fixture = Fixture::new();
    let result = Command::new(INSTALLER)
        .env_clear()
        .env("HOME", &fixture.root)
        .args(["--install-skills", "--skill-harness", "agents", "--quiet"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let list = fixture.json(
        &["skills", "list", "--skill-harness", "agents", "--json"],
        0,
    );
    assert_eq!(list["harnesses"][0]["status"], "opted in");
    assert_eq!(list["harnesses"][0]["skills"]["ndu"], "managed");
    let removed = fixture.run(&["skills", "remove", "--skill-harness", "agents", "--quiet"]);
    assert!(removed.status.success(), "{removed:?}");
    assert!(!fixture.root.join(".agents/skills/ndu").exists());
}
