use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

static SEQUENCE: AtomicUsize = AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ops-mon-snapshot-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ops-mon"))
            .args(args)
            .env("XDG_CONFIG_HOME", &self.0)
            .env("SNAPSHOT_TEST_DIR", &self.0)
            .env("PATH", &self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn snapshot(output: &Output, exit: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(exit),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert!(!output.stdout.contains(&0x1b));
    assert_eq!(output.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["version"], 1);
    assert!(payload["collected_at_unix_ms"].as_u64().is_some());
    payload
}

#[test]
fn default_absence_is_local_and_bad_default_is_invalid() {
    let tmp = Scratch::new();
    let value = snapshot(&tmp.run(&["--sample-all"]), 0);
    let hosts = value["hosts"].as_array().unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0]["source"], "local");
    assert_eq!(hosts[0]["outcome"], "ok");
    assert_eq!(hosts[0]["freshness"], "fresh");
    assert_eq!(hosts[0]["sample"]["version"], 1);
    assert!(hosts[0]["sampled_at_unix_ms"].as_u64().is_some());

    fs::create_dir(tmp.0.join("ndu")).unwrap();
    let config = tmp.0.join("ndu/hosts.json");
    fs::write(&config, "broken").unwrap();
    let invalid = tmp.run(&["--sample-all"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());

    fs::write(
        config,
        r#"{"version":1,"hosts":[{"id":"from-default","local":true}]}"#,
    )
    .unwrap();
    let value = snapshot(&tmp.run(&["--sample-all"]), 0);
    assert_eq!(value["hosts"][0]["id"], "from-default");
}

#[test]
fn mixed_snapshot_deduplicates_and_preserves_partial_results() {
    let tmp = Scratch::new();
    let ssh = tmp.0.join("ssh");
    fs::write(
        &ssh,
        r#"#!/bin/sh
while [ "$1" != "--" ]; do shift; done
shift
printf '%s\n' "$1" >> "$SNAPSHOT_TEST_DIR/calls"
reply() {
  printf '%s\000' 'cpu 100 0 0 100 0 0 0 0' 'MemTotal: 100 kB
MemAvailable: 50 kB
SwapTotal: 0 kB' '' '' '0.0' '200.0' '' 'boot-a' ''
}
case "$1" in
  slow) /bin/sleep 10 ;;
  broken) printf 'truncated reply' ;;
  good) reply ;;
  flaky)
    if [ -f "$SNAPSHOT_TEST_DIR/seen-flaky" ]; then
      printf 'truncated reply'
    else
      : > "$SNAPSHOT_TEST_DIR/seen-flaky"
      reply
    fi ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700)).unwrap();
    let config = tmp.0.join("profile.json");
    fs::write(
        &config,
        r#"{
          "version":1,"mesh":true,"timeoutSeconds":1,"parallelism":16,
          "hosts":[{"id":"local","ssh":"good"},{"id":"dup","ssh":"good"},
                   {"id":"slow","ssh":"slow"},{"id":"bad","ssh":"broken"},
                   {"id":"flaky","ssh":"flaky"}]
        }"#,
    )
    .unwrap();
    let started = Instant::now();
    let value = snapshot(
        &tmp.run(&["--sample-all", "--config", config.to_str().unwrap()]),
        3,
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    let hosts = value["hosts"].as_array().unwrap();
    assert_eq!(hosts.len(), 5);
    assert_eq!(hosts[0]["source"], "local");
    assert_eq!(hosts[0]["id"], "local-1");
    assert_eq!(hosts[1]["id"], "local");
    assert_eq!(hosts[1]["ssh_alias"], "good");
    assert_eq!(hosts[1]["outcome"], "ok");
    assert_eq!(hosts[1]["sample"]["memory_available_bytes"], 51200);
    assert_eq!(hosts[2]["outcome"], "timeout");
    assert_eq!(hosts[3]["outcome"], "error");
    for host in &hosts[2..4] {
        assert_eq!(host["freshness"], "unavailable");
        assert!(host["sample"].is_null());
        assert!(host["sampled_at_unix_ms"].is_null());
    }
    assert_eq!(hosts[4]["id"], "flaky");
    assert_eq!(hosts[4]["outcome"], "error");
    assert_eq!(hosts[4]["freshness"], "fresh");
    assert_eq!(hosts[4]["sample"]["warming_up"], true);
    assert_eq!(hosts[4]["sample"]["memory_available_bytes"], 51200);
    let mut calls: Vec<_> = fs::read_to_string(tmp.0.join("calls"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    calls.sort();
    assert_eq!(calls, ["broken", "flaky", "flaky", "good", "good", "slow"]);
}

#[test]
fn sample_all_rejects_conflicting_modes_and_missing_explicit_profile() {
    let tmp = Scratch::new();
    for args in [
        &["--sample-all", "--mesh"][..],
        &["--mesh", "--sample-all"],
        &["--sample-all", "--sample"],
        &["--sample", "--sample-all"],
        &["--sample-all", "--check"],
        &["--sample-all", "--sample-all"],
        &["--sample-all", "--config", "absent-profile.json"],
    ] {
        let result = tmp.run(args);
        assert_eq!(result.status.code(), Some(2), "{args:?}");
        assert!(result.stdout.is_empty());
    }
}
