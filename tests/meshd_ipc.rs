#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs::{self, DirBuilder};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Runtime(PathBuf);

impl Runtime {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "meshd-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn socket(&self) -> PathBuf {
        self.0.join("ndu/meshd.sock")
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_meshd"));
        command.arg("run").env("XDG_RUNTIME_DIR", &self.0);
        command
    }

    fn start(&self) -> Daemon {
        Daemon(
            self.command()
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Daemon(Child);

impl Daemon {
    fn kill(&mut self) {
        let _ = self.0.kill();
        self.0.wait().unwrap();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.kill();
    }
}

const REQUEST: &[u8] =
    include_bytes!("../protocol/fixtures/valid/subscription-ops-mon-and-command.json");
const RESPONSE: &[u8] =
    include_bytes!("../protocol/fixtures/expected/subscription-ops-mon-and-command.json");

fn connect(runtime: &Runtime) -> UnixStream {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match UnixStream::connect(runtime.socket()) {
            Ok(stream) => {
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                return stream;
            }
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Err(error) => panic!("meshd unavailable: {error}"),
        }
    }
}

fn exchange(runtime: &Runtime, request: &[u8]) -> Vec<u8> {
    let mut stream = connect(runtime);
    // The on-disk JSON fixtures may be pretty-printed. IPC frames are NDJSON.
    let line: Vec<_> = request
        .iter()
        .copied()
        .filter(|byte| *byte != b'\n')
        .collect();
    stream.write_all(&line).unwrap();
    stream.write_all(b"\n").unwrap();
    let mut response = Vec::new();
    BufReader::new(stream)
        .read_until(b'\n', &mut response)
        .unwrap();
    response
}

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

#[test]
fn one_process_owns_socket_and_stale_endpoint_recovers() {
    let runtime = Runtime::new();
    let first = runtime.start();
    let second = runtime.start();
    let mut processes = [first, second];
    assert_eq!(exchange(&runtime, REQUEST), RESPONSE);
    let deadline = Instant::now() + Duration::from_secs(3);
    let index = loop {
        let running: Vec<_> = processes
            .iter_mut()
            .enumerate()
            .filter_map(|(i, child)| child.0.try_wait().unwrap().is_none().then_some(i))
            .collect();
        if running.len() == 1 {
            break running[0];
        }
        assert!(
            Instant::now() < deadline,
            "expected one live instance, got {running:?}"
        );
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(mode(runtime.socket().parent().unwrap()), 0o700);
    assert_eq!(mode(&runtime.socket()), 0o600);
    let socket = fs::symlink_metadata(runtime.socket()).unwrap();
    let conflict = runtime.command().output().unwrap();
    assert!(!conflict.status.success());
    assert_eq!(
        fs::symlink_metadata(runtime.socket()).unwrap().ino(),
        socket.ino()
    );
    processes[index].kill();
    assert!(
        runtime.socket().exists(),
        "SIGKILL left an abandoned socket"
    );
    let _new = runtime.start();
    assert_eq!(exchange(&runtime, REQUEST), RESPONSE);
}

#[test]
fn unsuitable_runtime_and_foreign_endpoints_survive() {
    let runtime = Runtime::new();
    for invalid in [None, Some(""), Some("relative")] {
        let mut command = runtime.command();
        match invalid {
            Some(value) => command.env("XDG_RUNTIME_DIR", value),
            None => command.env_remove("XDG_RUNTIME_DIR"),
        };
        assert!(!command.output().unwrap().status.success());
    }
    fs::set_permissions(&runtime.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!runtime.command().output().unwrap().status.success());
    assert!(!runtime.socket().exists());
    fs::set_permissions(&runtime.0, fs::Permissions::from_mode(0o700)).unwrap();
    DirBuilder::new()
        .mode(0o700)
        .create(runtime.socket().parent().unwrap())
        .unwrap();
    fs::write(runtime.socket(), b"foreign").unwrap();
    assert!(!runtime.command().output().unwrap().status.success());
    assert_eq!(fs::read(runtime.socket()).unwrap(), b"foreign");
    fs::remove_file(runtime.socket()).unwrap();
    let _foreign = UnixListener::bind(runtime.socket()).unwrap();
    fs::set_permissions(runtime.socket(), fs::Permissions::from_mode(0o600)).unwrap();
    let inode = fs::symlink_metadata(runtime.socket()).unwrap().ino();
    assert!(!runtime.command().output().unwrap().status.success());
    assert_eq!(fs::symlink_metadata(runtime.socket()).unwrap().ino(), inode);
}

#[test]
fn hostile_requests_fail_closed_and_valid_client_recovers() {
    let runtime = Runtime::new();
    let _daemon = runtime.start();
    let cases: &[(&[u8], &[u8])] = &[
        (
            include_bytes!(
                "../protocol/fixtures/invalid/unknown-version/subscription-version-2.json"
            ),
            b"reason=unknown-version\n",
        ),
        (
            include_bytes!(
                "../protocol/fixtures/invalid/duplicate-id/subscription-duplicate-cap.json"
            ),
            b"reason=duplicate-id\n",
        ),
        (
            include_bytes!("../protocol/fixtures/invalid/command/subscription-op-command.json"),
            b"reason=command\n",
        ),
        (
            include_bytes!("../protocol/fixtures/invalid/unbounded/subscription-cap-65.json"),
            b"reason=unbounded\n",
        ),
        (b"{\"version\":1,\"version\":1}", b"reason=duplicate-id\n"),
        (b"broken", b"reason=malformed\n"),
    ];
    for (request, reason) in cases {
        assert_eq!(exchange(&runtime, request), *reason);
    }
    let oversized = vec![b' '; 16_385];
    assert_eq!(exchange(&runtime, &oversized), b"reason=unbounded\n");
    assert_eq!(exchange(&runtime, REQUEST), RESPONSE);
}

fn request(stream: &mut UnixStream, operation: &str, capabilities: &[&str]) {
    let mut line = serde_json::json!({
        "version": 1,
        "op": operation,
        "client": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
        "capabilities": capabilities,
    })
    .to_string();
    line.push('\n');
    stream.write_all(line.as_bytes()).unwrap();
}

fn frame(stream: &mut BufReader<UnixStream>) -> serde_json::Value {
    let mut line = String::new();
    stream.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

fn subscribe(runtime: &Runtime, capabilities: &[&str]) -> BufReader<UnixStream> {
    let mut stream = connect(runtime);
    request(&mut stream, "subscribe", capabilities);
    let mut reader = BufReader::new(stream);
    assert_eq!(frame(&mut reader)["op"], "subscribed");
    reader
}

#[test]
fn shared_samples_continue_with_one_stalled_reader() {
    let runtime = Runtime::new();
    let fixtures = runtime.0.join("fixtures");
    fs::create_dir(&fixtures).unwrap();
    fs::write(
        fixtures.join("ops-mon.json"),
        b"{\"age_ms\":123,\"cpu_percent\":44.5}",
    )
    .unwrap();
    fs::write(
        fixtures.join("resource-cop.json"),
        b"{\"age_ms\":5,\"pressure\":\"normal\",\"token\":\"private\"}",
    )
    .unwrap();
    let mut daemon = Daemon(
        runtime
            .command()
            .arg("--fixture-dir")
            .arg(&fixtures)
            .args(["--fixture-interval-ms", "30"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut left = subscribe(&runtime, &["ops-mon.sample", "resource-cop.pressure"]);
    let mut right = subscribe(&runtime, &["ops-mon.sample"]);
    let mut a = frame(&mut left);
    let b = frame(&mut right);
    while a["seq"].as_u64().unwrap() < b["seq"].as_u64().unwrap() {
        a = frame(&mut left);
    }
    assert_eq!(a, b, "independent viewers receive the same sampler output");
    assert_eq!(a["providers"]["ops-mon"]["cpu_percent"], 44.5);
    assert!(a["providers"].get("sleepi").is_none());
    assert!(a["providers"].get("resource-cop").is_none());
    assert!(a["providers"]["ops-mon"]["age_ms"].as_u64().unwrap() >= 123);

    // Leave right's socket unread while requiring six actual healthy deliveries.
    let mut sequence = a["seq"].as_u64().unwrap();
    for _ in 0..6 {
        let next = frame(&mut left)["seq"].as_u64().unwrap();
        assert!(next > sequence);
        sequence = next;
    }
    let pending = frame(&mut right)["seq"].as_u64().unwrap();
    let latest = frame(&mut right)["seq"].as_u64().unwrap();
    assert!(
        latest > pending + 2,
        "slow reader got replayed intermediate samples"
    );
    assert!(
        latest + 1 >= sequence,
        "slow reader failed to recover to a current sample"
    );

    drop(right);
    let mut new = subscribe(&runtime, &["ops-mon.sample"]);
    assert!(frame(&mut new)["seq"].as_u64().unwrap() >= latest);
    drop(new);
    request(left.get_mut(), "unsubscribe", &["ops-mon.sample"]);
    loop {
        if frame(&mut left)["op"] == "unsubscribed" {
            break;
        }
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "ephemeral daemon retained a worker after final unsubscribe"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!runtime.socket().exists());
}

#[test]
fn abrupt_final_client_exit_removes_endpoint() {
    let runtime = Runtime::new();
    let mut daemon = runtime.start();
    let mut viewer = subscribe(&runtime, &["ops-man.inspect"]);
    assert!(frame(&mut viewer)["providers"]
        .as_object()
        .unwrap()
        .is_empty());
    drop(viewer);
    let deadline = Instant::now() + Duration::from_secs(2);
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "ephemeral daemon retained a worker after final client exited"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!runtime.socket().exists());
}

#[cfg(target_os = "linux")]
#[test]
fn explicit_user_service_lifecycle_is_bounded_and_passive() {
    let runtime = Runtime::new();
    let config = runtime.0.join("config");
    let path = runtime.0.join("stub");
    fs::create_dir(&path).unwrap();
    let calls = runtime.0.join("manager-calls");
    let trap = runtime.0.join("provider-calls");
    let rejected = runtime.0.join("manager-denied");
    let manager = path.join("systemctl");
    fs::write(
        &manager,
        r#"#!/bin/sh
printf '%s\n' "$*" >> "$NDX_TEST_MANAGER_CALLS"
if [ -f "$NDX_TEST_MANAGER_DENIED" ]; then
    printf '%s\n' 'stub denied operation' >&2
    exit 1
fi
"#,
    )
    .unwrap();
    fs::set_permissions(&manager, fs::Permissions::from_mode(0o700)).unwrap();
    for provider in ["resource-cop", "sleepi", "ops-mon", "ops-man"] {
        let executable = path.join(provider);
        fs::write(
            &executable,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$NDX_TEST_PROVIDER_CALLS\"\nexit 88\n",
        )
        .unwrap();
        fs::set_permissions(executable, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_meshd"))
            .args(args)
            .env("XDG_RUNTIME_DIR", &runtime.0)
            .env("XDG_CONFIG_HOME", &config)
            .env("PATH", &path)
            .env("NDX_TEST_MANAGER_CALLS", &calls)
            .env("NDX_TEST_MANAGER_DENIED", &rejected)
            .env("NDX_TEST_PROVIDER_CALLS", &trap)
            .output()
            .unwrap()
    };
    let assert_json_state = |args: &[&str], value: &str| {
        let result = invoke(args);
        assert!(result.status.success(), "{:?}", result.stderr);
        let data: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(data["state"], value);
        assert_eq!(data["interfaces"], serde_json::json!([]));
        if args[0] == "peers" {
            assert_eq!(data["peers"], serde_json::json!([]));
        }
        data
    };
    assert!(invoke(&[]).status.success());
    assert_json_state(&["status", "--json"], "disabled");
    assert_json_state(&["peers", "--json"], "disabled");
    assert!(!runtime.socket().exists());
    assert!(!config.exists());
    assert!(!calls.exists());

    fs::write(&rejected, "").unwrap();
    let failure = invoke(&["enable"]);
    assert!(
        !failure.status.success(),
        "a denied manager operation was reported successful"
    );
    assert!(String::from_utf8_lossy(&failure.stderr).contains("stub denied operation"));
    assert_json_state(&["status", "--json"], "degraded");
    fs::remove_file(&rejected).unwrap();
    assert!(invoke(&["enable"]).status.success());
    assert!(invoke(&["enable"]).status.success());
    let unit_path = config.join("systemd/user/ndu-meshd.service");
    let unit = fs::read_to_string(&unit_path).unwrap();
    assert!(unit.contains(" run --persistent\n"));
    assert!(unit.contains("WantedBy=default.target"));
    assert!(
        !runtime.socket().exists(),
        "stub never starts a live system service"
    );
    assert!(fs::read_to_string(&calls)
        .unwrap()
        .contains("--user enable --now ndu-meshd.service"));

    // Exercise the exact daemon arguments in the unit without contacting systemd.
    let mut daemon = Daemon(
        runtime
            .command()
            .arg("--persistent")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut viewer = subscribe(&runtime, &["ops-man.inspect"]);
    assert!(frame(&mut viewer)["providers"]
        .as_object()
        .unwrap()
        .is_empty());
    drop(viewer);
    thread::sleep(Duration::from_millis(650));
    assert!(daemon.0.try_wait().unwrap().is_none());
    assert_eq!(
        assert_json_state(&["status", "--json"], "running")["persistent"],
        true
    );
    assert!(invoke(&["stop"]).status.success());
    wait_stopped(&mut daemon, &runtime);
    assert_json_state(&["status", "--json"], "degraded");

    let mut daemon = Daemon(
        runtime
            .command()
            .arg("--persistent")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    drop(connect(&runtime));
    assert!(invoke(&["disable"]).status.success());
    wait_stopped(&mut daemon, &runtime);
    assert!(invoke(&["disable"]).status.success());
    assert!(!unit_path.exists());
    assert_json_state(&["status", "--json"], "disabled");
    assert!(!trap.exists(), "management reached a provider executable");
    assert!(fs::read_to_string(&calls)
        .unwrap()
        .contains("--user disable --now ndu-meshd.service"));
}

#[cfg(target_os = "linux")]
fn wait_stopped(daemon: &mut Daemon, runtime: &Runtime) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "managed daemon did not stop");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!runtime.socket().exists());
    assert!(!runtime.0.join("ndu/meshd-control.sock").exists());
}
