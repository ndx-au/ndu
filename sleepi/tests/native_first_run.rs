use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let home = std::env::temp_dir().join(format!(
            "sleepi-first-run-{}-{}",
            std::process::id(),
            nonce.as_nanos()
        ));
        fs::create_dir(&home).unwrap();
        Self(home)
    }

    fn config(&self) -> PathBuf {
        self.0.join(".sleepi/config.json")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sleepi"))
            .args(args)
            .current_dir(&self.0)
            .env("HOME", &self.0)
            .env("XDG_RUNTIME_DIR", &self.0)
            .output()
            .unwrap()
    }

    fn block_daemon_startup(&self) {
        // Daemon startup opens state storage before it binds any listener.
        fs::write(self.0.join("blocked-state"), "not a directory").unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn assert_reports_path(output: &Output, path: &Path) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{output:?}");
    assert!(stderr.contains(path.to_str().unwrap()), "{stderr}");
}

#[test]
fn foreground_start_creates_default_and_continues_to_daemon_startup() {
    let home = Home::new();
    home.block_daemon_startup();
    let config = home.config();
    let result = home.run(&["--state-dir", "blocked-state"]);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_reports_path(&result, &config);
    assert!(stderr.contains("open state dir blocked-state"), "{stderr}");
    assert!(result.stdout.is_empty(), "{result:?}");

    let original = fs::read(&config).unwrap();
    let document: serde_json::Value = serde_json::from_slice(&original).unwrap();
    let service = &document["services"][0];
    assert_eq!(service["id"], "test");
    assert_eq!(service["listen"], "127.0.0.1:8080");
    assert_eq!(service["on_boot"], "asleep");
    let start = Path::new(service["start"]["argv"][0].as_str().unwrap());
    assert!(start.starts_with(&home.0) && start.is_file(), "{start:?}");

    let mut edited = original;
    edited.push(b'\n');
    fs::write(&config, &edited).unwrap();
    let repeat = home.run(&["--state-dir", "blocked-state"]);
    assert_reports_path(&repeat, Path::new("blocked-state"));
    assert_eq!(fs::read(&config).unwrap(), edited);
}

#[test]
fn explicit_and_passive_commands_do_not_initialize() {
    let home = Home::new();
    home.block_daemon_startup();
    let config = home.config();
    let custom = home.0.join("custom.json");
    for explicit in [&config, &custom] {
        let result = home.run(&[
            "--config",
            explicit.to_str().unwrap(),
            "--state-dir",
            "blocked-state",
        ]);
        assert_reports_path(&result, explicit);
        assert!(!explicit.exists());
    }
    for command in ["--check", "status", "summary"] {
        let result = home.run(&[command]);
        assert_reports_path(&result, &config);
        assert!(result.stdout.is_empty(), "{result:?}");
    }
    assert!(!home.0.join(".sleepi").exists());
}

#[test]
fn foreground_start_preserves_broken_default_paths() {
    let home = Home::new();
    home.block_daemon_startup();
    let config = home.config();
    fs::create_dir(config.parent().unwrap()).unwrap();

    let malformed = b"{broken";
    fs::write(&config, malformed).unwrap();
    assert_reports_path(&home.run(&["--state-dir", "blocked-state"]), &config);
    assert_eq!(fs::read(&config).unwrap(), malformed);

    fs::remove_file(&config).unwrap();
    fs::create_dir(&config).unwrap();
    assert_reports_path(&home.run(&["--state-dir", "blocked-state"]), &config);
    assert!(config.is_dir());

    fs::remove_dir(&config).unwrap();
    let missing_target = home.0.join("missing-config-target");
    symlink(&missing_target, &config).unwrap();
    assert_reports_path(&home.run(&["--state-dir", "blocked-state"]), &config);
    assert_eq!(fs::read_link(&config).unwrap(), missing_target);
    assert!(!missing_target.exists());
    assert!(!home.0.join(".sleepi/svc").exists());
}
