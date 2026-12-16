//! P06 mesh opt-in, lease cleanup and fixtures-first peer gates.
use std::{
    collections::BTreeSet,
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ops-mon"))
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/mesh")
        .join(name)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        PathBuf::from(std::env::var_os("TMPDIR").unwrap_or_else(|| "/tmp".into())).join(format!(
            "ops-mon-mesh-cli-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn socket_inodes(pid: u32) -> BTreeSet<String> {
    let mut inodes = BTreeSet::new();
    let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return inodes;
    };
    for entry in entries.flatten() {
        if let Ok(target) = fs::read_link(entry.path()) {
            let text = target.to_string_lossy();
            if let Some(rest) = text.strip_prefix("socket:[") {
                inodes.insert(rest.trim_end_matches(']').to_string());
            }
        }
    }
    inodes
}

fn listening_owned(pid: u32) -> Vec<String> {
    let owned = socket_inodes(pid);
    let mut found = Vec::new();
    for name in ["tcp", "tcp6", "udp", "udp6"] {
        let Ok(table) = fs::read_to_string(format!("/proc/{pid}/net/{name}")) else {
            continue;
        };
        for line in table.lines().skip(1) {
            let cols: Vec<_> = line.split_whitespace().collect();
            if cols.len() < 10 || cols[3] != "0A" {
                continue;
            }
            if owned.contains(cols[9]) {
                found.push(format!("{name} {line}"));
            }
        }
    }
    found
}

#[test]
fn help_lists_mesh() {
    let output = bin().arg("--help").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("--mesh"));
}

#[test]
fn check_paths_open_no_mesh_listeners() {
    // Bare TUI needs a terminal; offline check paths must still open no listeners.
    for args in [
        &["--check"][..],
        &["--check", "--config", "examples/herdr.json"],
        &["--sample"][..],
    ] {
        let mut child = bin()
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        let mut saw = Vec::new();
        for _ in 0..10 {
            saw = listening_owned(pid);
            if !saw.is_empty() {
                break;
            }
            if child.try_wait().unwrap().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "args={args:?} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(saw.is_empty(), "unexpected listeners for {args:?}: {saw:?}");
    }
}

#[test]
fn mesh_unavailable_fixture_does_not_hang_or_listen() {
    let state = temp_dir("unavailable");
    let mut child = bin()
        .arg("--mesh")
        .env("OPS_MON_MESH_FIXTURE", fixture("unavailable.json"))
        .env("OPS_MON_MESH_STATE_DIR", &state)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    // Without a TTY, app should exit quickly with a terminal-required error —
    // still proving lease/listener side effects under unavailable fixture.
    let mut saw = Vec::new();
    for _ in 0..20 {
        saw = listening_owned(pid);
        if !saw.is_empty() {
            break;
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        !output.status.success(),
        "expected non-TTY failure, got success"
    );
    assert!(saw.is_empty(), "unavailable mesh opened listeners: {saw:?}");
    assert!(
        !state.join("lease").exists(),
        "unavailable fixture must not leave a lease marker"
    );
}

#[test]
fn mesh_rejects_check_and_sample_combinations() {
    for args in [
        &["--mesh", "--check"][..],
        &["--mesh", "--sample"][..],
        &["--sample", "--mesh"][..],
    ] {
        let output = bin().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn profile_mesh_opt_in_is_accepted_offline() {
    let dir = temp_dir("profile");
    let path = dir.join("mesh-profile.json");
    fs::write(
        &path,
        r#"{"version":1,"mesh":true,"hosts":[{"id":"local","local":true}]}"#,
    )
    .unwrap();
    let output = bin()
        .args(["--check", "--config"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("mesh opt-in"),
        "check should note mesh without acquiring: {text}"
    );
}
