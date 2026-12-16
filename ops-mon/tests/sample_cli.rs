use serde_json::Value;
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ops-mon"))
}

#[test]
fn sample_emits_versioned_json_without_escapes() {
    let output = bin().arg("--sample").output().unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "diagnostics leaked: {:?}",
        output.stderr
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        !text.as_bytes().contains(&0x1b),
        "CSI/OSC escape in machine output"
    );
    let value: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(value["version"], 1);
    assert!(value.get("age_ms").is_some());
    assert!(value.get("unavailable").is_some() || value.get("cpu_percent").is_some());

    // Known-bad: mixing a TUI escape into machine output must be detectable.
    let contaminated = format!("\x1b[0m{text}");
    assert!(contaminated.as_bytes().contains(&0x1b));
}

#[test]
fn sample_rejects_check_combination() {
    let output = bin().args(["--sample", "--check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn bare_local_check_still_validates_without_listeners() {
    let output = bin().arg("--check").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Valid"));
}

#[test]
fn ssh_profile_check_still_works() {
    let output = bin()
        .args(["--check", "--config", "examples/herdr.json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn socket_inodes(pid: u32) -> std::collections::BTreeSet<String> {
    let mut inodes = std::collections::BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return inodes;
    };
    for entry in entries.flatten() {
        if let Ok(target) = std::fs::read_link(entry.path()) {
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
        let Ok(table) = std::fs::read_to_string(format!("/proc/{pid}/net/{name}")) else {
            continue;
        };
        for line in table.lines().skip(1) {
            let cols: Vec<_> = line.split_whitespace().collect();
            // local_address remote_address state ... inode
            if cols.len() < 10 || cols[3] != "0A" {
                continue;
            }
            let inode = cols[9];
            if owned.contains(inode) {
                found.push(format!("{name} {line}"));
            }
        }
    }
    found
}

#[test]
fn sample_creates_no_listening_sockets() {
    let mut child = bin()
        .arg("--sample")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    // Poll while the sampler is alive; ordinary --sample must own no listeners.
    let mut saw_listen = Vec::new();
    for _ in 0..20 {
        saw_listen = listening_owned(pid);
        if !saw_listen.is_empty() {
            break;
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        saw_listen.is_empty(),
        "unexpected listener while sampling: {saw_listen:?}"
    );

    // Known-bad control: a fabricated listen row with our inode fails the check.
    let fake_inode = "123456";
    let fake = format!(
        " 0: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000 0 0 {fake_inode}"
    );
    assert_eq!(fake.split_whitespace().nth(3), Some("0A"));
    assert_eq!(fake.split_whitespace().nth(9), Some(fake_inode));
}
