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
    let mut line: Vec<_> = request
        .iter()
        .copied()
        .filter(|byte| *byte != b'\n')
        .collect();
    line.push(b'\n');
    stream.write_all(&line).unwrap();
    read_response(stream)
}

fn read_response(stream: UnixStream) -> Vec<u8> {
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
    // The daemon must reject the limit breach before a delimiter arrives.
    let mut stream = connect(&runtime);
    stream.write_all(&[b' '; 16_385]).unwrap();
    assert_eq!(read_response(stream), b"reason=unbounded\n");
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

fn assert_public_provider_fields(frame: &serde_json::Value) {
    for (provider, data) in frame["providers"].as_object().unwrap() {
        let allowed: &[&str] = match provider.as_str() {
            "ops-mon" => &["age_ms", "cpu_percent", "memory_available_bytes"],
            "resource-cop" => &["age_ms", "pressure"],
            "sleepi" => &["age_ms", "awake", "asleep"],
            other => panic!("unexpected provider {other}"),
        };
        assert!(
            data.as_object()
                .unwrap()
                .keys()
                .all(|field| allowed.contains(&field.as_str()))
        );
    }
}

#[test]
fn automatic_local_broker_publishes_measured_ops_mon_metrics() {
    let runtime = Runtime::new();
    let daemon_path = runtime.0.join("meshd");
    fs::copy(env!("CARGO_BIN_EXE_meshd"), &daemon_path).unwrap();
    let producer = runtime.0.join("ops-mon");
    fs::write(
        &producer,
        b"#!/bin/sh\n[ \"$1\" = --sample ] || exit 1\nprintf '%s\\n' '{\"version\":1,\"age_ms\":0,\"cpu_percent\":0,\"memory_available_bytes\":4096,\"hostname\":\"private-name\"}'\n",
    )
    .unwrap();
    fs::set_permissions(&producer, fs::Permissions::from_mode(0o700)).unwrap();
    let _daemon = Daemon(
        Command::new(daemon_path)
            .args(["run", "--auto"])
            .env("XDG_RUNTIME_DIR", &runtime.0)
            .env("HOME", &runtime.0)
            .env("XDG_CONFIG_HOME", &runtime.0)
            // The private configuration has no LAN approval and no executable
            // in this PATH can report tailnet membership.
            .env("PATH", &runtime.0)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut viewer = subscribe(&runtime, &["ops-mon.sample"]);
    viewer
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(7)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(7);
    loop {
        let observation = frame(&mut viewer);
        assert_public_provider_fields(&observation);
        let provider = &observation["providers"]["ops-mon"];
        if provider["memory_available_bytes"] == 4096 {
            assert_eq!(provider["cpu_percent"], 0.0);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "live provider did not produce a memory measurement"
        );
    }
}

#[test]
fn abrupt_final_client_exit_removes_endpoint() {
    let runtime = Runtime::new();
    let mut daemon = runtime.start();
    let mut viewer = subscribe(&runtime, &["ops-man.inspect"]);
    assert_public_provider_fields(&frame(&mut viewer));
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
case "$2" in
    enable) : > "$NDX_TEST_MANAGER_CALLS.active" ;;
    disable) : > "$NDX_TEST_MANAGER_CALLS.disabled" ;;
    is-enabled|is-active) [ -f "$NDX_TEST_MANAGER_CALLS.active" ] && [ ! -f "$NDX_TEST_MANAGER_CALLS.disabled" ] ;;
esac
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
    let commands = fs::read_to_string(&calls).unwrap();
    assert_eq!(
        commands
            .matches("--user enable --now ndu-meshd.service")
            .count(),
        1
    );
    assert!(commands.contains("--user is-active --quiet ndu-meshd.service"));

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
    assert_public_provider_fields(&frame(&mut viewer));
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
    assert!(
        fs::read_to_string(&calls)
            .unwrap()
            .contains("--user disable --now ndu-meshd.service")
    );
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

#[test]
fn network_listening_is_explicit_and_provides_only_validated_snapshots() {
    use std::net::TcpStream;
    let runtime = Runtime::new();
    let interface = if cfg!(target_os = "macos") {
        "lo0"
    } else {
        "lo"
    };
    for address in [
        format!("{interface}=0.0.0.0:0"),
        format!("{interface}=192.0.2.10:0"),
        "no_such_mesh_interface=127.0.0.1:0".into(),
    ] {
        let mut rejected = Daemon(
            runtime
                .command()
                .args(["--listen", &address])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(1);
        let result = loop {
            if let Some(status) = rejected.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "a forbidden listen scope started"
            );
            thread::sleep(Duration::from_millis(20));
        };
        assert!(!result.success(), "a forbidden listen scope was accepted");
        assert!(!runtime.socket().exists());
    }
    let mut daemon = Daemon(
        runtime
            .command()
            .args(["--listen", &format!("{interface}=127.0.0.1:0")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    drop(connect(&runtime));
    let printed = Command::new(env!("CARGO_BIN_EXE_meshd"))
        .args(["status", "--json"])
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .output()
        .unwrap();
    assert!(printed.status.success());
    let status: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
    assert_eq!(status["interfaces"], serde_json::json!([interface]));
    let listen = status["listen"].as_str().unwrap();
    assert!(listen.starts_with("127.0.0.1:"));
    let mut reader = BufReader::new(TcpStream::connect(listen).unwrap());
    reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    reader.get_mut().write_all(b"next\n").unwrap();
    let mut text = String::new();
    reader.read_line(&mut text).unwrap();
    assert!(ndx_dev_utils::mesh::decode_summary(text.as_bytes()).is_ok());
    reader.get_mut().write_all(b"stop\n").unwrap();
    text.clear();
    reader.read_line(&mut text).unwrap();
    assert_eq!(text, "reason=malformed\n");
    assert!(
        daemon.0.try_wait().unwrap().is_none(),
        "remote action reached daemon management"
    );
}

#[cfg(target_os = "linux")]
fn tcp_viewer(runtime: &Runtime) -> BufReader<std::net::TcpStream> {
    let status = cli_json(runtime, "status");
    let socket = std::net::TcpStream::connect(status["listen"].as_str().unwrap()).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    BufReader::new(socket)
}

#[cfg(target_os = "linux")]
fn tcp_sample(reader: &mut BufReader<std::net::TcpStream>) -> u64 {
    reader.get_mut().write_all(b"next\n").unwrap();
    let mut line = String::new();
    assert_ne!(
        reader.read_line(&mut line).unwrap(),
        0,
        "meshd closed the active TCP viewer"
    );
    ndx_dev_utils::mesh::decode_summary(line.as_bytes()).unwrap();
    serde_json::from_str::<serde_json::Value>(&line).unwrap()["seq"]
        .as_u64()
        .unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn mixed_viewers_keep_ephemeral_daemon_until_final_disconnect() {
    let runtime = Runtime::new();
    let fixtures = runtime.0.join("fixtures");
    fs::create_dir(&fixtures).unwrap();
    let mut daemon = start_network(
        &runtime,
        "lo=127.0.0.1:0",
        &[
            "--fixture-dir",
            fixtures.to_str().unwrap(),
            "--fixture-interval-ms",
            "30",
        ],
    );
    let mut local = subscribe(&runtime, &["ops-mon.sample"]);
    assert_eq!(frame(&mut local)["version"], 1);
    let mut remote = tcp_viewer(&runtime);
    let first = tcp_sample(&mut remote);
    drop(local);

    // The first validated pull already holds the armed session, even if
    // the second request comes after the original local-only grace.
    thread::sleep(Duration::from_millis(650));
    assert!(tcp_sample(&mut remote) > first);
    drop(remote);

    // A new viewer during the reconnect grace gets the current session.
    thread::sleep(Duration::from_millis(180));
    let mut reconnected = tcp_viewer(&runtime);
    let first = tcp_sample(&mut reconnected);
    let deadline = Instant::now() + Duration::from_millis(650);
    let mut latest = first;
    while Instant::now() < deadline {
        let next = tcp_sample(&mut reconnected);
        assert!(next > latest);
        latest = next;
    }
    assert!(latest > first);
    drop(reconnected);
    wait_stopped(&mut daemon, &runtime);
    assert!(daemon.0.wait().unwrap().success());
}

#[cfg(target_os = "linux")]
#[test]
fn sustained_tcp_viewer_arms_ephemeral_cleanup_and_pending_requests_do_not_hold_it() {
    let runtime = Runtime::new();
    let fixtures = runtime.0.join("fixtures");
    fs::create_dir(&fixtures).unwrap();
    let mut daemon = start_network(
        &runtime,
        "lo=127.0.0.1:0",
        &[
            "--fixture-dir",
            fixtures.to_str().unwrap(),
            "--fixture-interval-ms",
            "30",
        ],
    );
    let mut probe = tcp_viewer(&runtime);
    tcp_sample(&mut probe);
    drop(probe);
    thread::sleep(Duration::from_millis(650));
    assert!(
        daemon.0.try_wait().unwrap().is_none(),
        "a one-shot probe armed ephemeral shutdown"
    );

    let mut viewer = tcp_viewer(&runtime);
    let current = tcp_sample(&mut viewer);
    assert!(tcp_sample(&mut viewer) > current);
    let mut partial = tcp_viewer(&runtime);
    partial.get_mut().write_all(b"nex").unwrap();
    let _silent = tcp_viewer(&runtime);
    let mut rejected = tcp_viewer(&runtime);
    rejected.get_mut().write_all(b"stop\n").unwrap();
    let mut response = String::new();
    rejected.read_line(&mut response).unwrap();
    assert_eq!(response, "reason=malformed\n");
    drop(viewer);

    wait_stopped(&mut daemon, &runtime);
    assert!(daemon.0.wait().unwrap().success());
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "run inside the disposable network namespace documented for meshd"]
fn isolated_lan_discovery_observes_goodbye_and_interface_loss() {
    let a = Runtime::new();
    let b = Runtime::new();
    let c = Runtime::new();
    let mut cold = start_network(&c, "lo=127.0.0.1:0", &[]);
    assert!(
        !fs::read_to_string("/proc/net/udp")
            .unwrap()
            .lines()
            .any(|line| {
                line.split_whitespace()
                    .nth(1)
                    .is_some_and(|address| address.ends_with(":14E9"))
            })
    );
    let mut one = start_network(&a, "lo=127.0.0.1:0", &["--lan"]);
    let mut two = start_network(&b, "lo=127.0.0.1:0", &["--lan"]);
    let first = wait_peers(&a, 1);
    assert_eq!(first[0]["transport"], "lan");
    let human = Command::new(env!("CARGO_BIN_EXE_meshd"))
        .arg("peers")
        .env("XDG_RUNTIME_DIR", &a.0)
        .output()
        .unwrap();
    assert!(human.status.success());
    let printed = String::from_utf8(human.stdout).unwrap();
    assert!(printed.contains(first[0]["peer"].as_str().unwrap()));
    assert!(printed.contains("lan"));
    assert!(!printed.contains("No discovered peers."));
    wait_peers(&b, 1);
    wait_peers(&c, 0);
    stop_cli(&b);
    wait_stopped(&mut two, &b);
    wait_peers(&a, 0);
    assert!(one.0.try_wait().unwrap().is_none());
    assert!(cold.0.try_wait().unwrap().is_none());

    let d = Runtime::new();
    let e = Runtime::new();
    let mut selected = start_network(
        &d,
        "lo=127.0.0.1:0",
        &["--listen", "mesh-left=198.18.0.1:0", "--lan"],
    );
    let _other = start_network(&e, "mesh-right=198.18.0.2:0", &["--lan"]);
    let running = wait_for(Duration::from_secs(3), || {
        let status = cli_json(&d, "status");
        (status["state"] == "running").then_some(status)
    });
    assert_eq!(
        running["interfaces"],
        serde_json::json!(["lo", "mesh-left"])
    );
    let remaining = running["listeners"][0]["address"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        Command::new("ip")
            .args(["address", "del", "198.18.0.1/24", "dev", "mesh-left"])
            .status()
            .unwrap()
            .success()
    );
    let degraded = wait_for(Duration::from_secs(3), || {
        let status = cli_json(&d, "status");
        (status["state"] == "degraded").then_some(status)
    });
    let removed = degraded["listeners"][1]["address"].as_str().unwrap();
    assert_eq!(degraded["listeners"][1]["listening"], false);
    assert!(std::net::TcpStream::connect(removed).is_err());
    assert_eq!(degraded["listeners"][0]["listening"], true);
    assert!(std::net::TcpStream::connect(remaining).is_ok());
    assert_eq!(cli_json(&a, "status")["state"], "running");
    assert!(selected.0.try_wait().unwrap().is_none());
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "run inside the disposable network namespace documented for meshd"]
fn isolated_tailnet_directory_rejects_unlisted_and_out_of_scope_peers() {
    use std::net::TcpListener;
    let directory = TcpListener::bind("127.0.0.1:0").unwrap();
    let fixture = TcpListener::bind("127.0.0.1:0").unwrap();
    let unannounced = TcpListener::bind("127.0.0.1:0").unwrap();
    let runtime = Runtime::new();
    let endpoint = directory.local_addr().unwrap().to_string();
    let peer = "7c2a9cb6-8b39-4e58-a69e-b2cb3648d799";
    let session = "e40a491c-ade4-4410-b2c6-244dd561e208";
    let target = fixture.local_addr().unwrap().to_string();
    let hidden = unannounced.local_addr().unwrap().to_string();
    let cold = start_network(&runtime, "lo=127.0.0.1:0", &["--lan"]);
    directory.set_nonblocking(true).unwrap();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(
        directory.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let advertised = Runtime::new();
    let mut active = start_network(
        &advertised,
        "lo=127.0.0.1:0",
        &["--tailnet-directory", &endpoint],
    );

    let (mut stream, origin) = wait_for(Duration::from_secs(2), || directory.accept().ok());
    assert_eq!(origin.ip().to_string(), "127.0.0.1");
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let mut request = String::new();
    BufReader::new(&stream).read_line(&mut request).unwrap();
    let body: serde_json::Value = serde_json::from_str(&request).unwrap();
    assert_eq!(body["version"], 1);
    assert_eq!(body["op"], "participants");
    assert_eq!(
        body["advertise"]["endpoint"],
        cli_json(&advertised, "status")["listen"]
    );
    let directory_reply = serde_json::json!({
        "version": 1,
        "participants": [
            {"peer": peer, "instance": session, "endpoint": target, "reachable": true, "ttl_seconds": 1},
            {"peer": session, "instance": session, "endpoint": hidden, "reachable": false, "ttl_seconds": 10},
            {"peer": session, "instance": peer, "endpoint": "192.0.2.1:1234", "reachable": true, "ttl_seconds": 10},
        ]
    });
    writeln!(stream, "{directory_reply}").unwrap();

    fixture.set_nonblocking(true).unwrap();
    let (mut socket, _) = wait_for(Duration::from_secs(2), || fixture.accept().ok());
    socket
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let mut line = String::new();
    BufReader::new(&socket).read_line(&mut line).unwrap();
    assert_eq!(line, "next\n");
    socket
        .write_all(b"{\"version\":1,\"redirect\":\"127.0.0.1:9\"}\n")
        .unwrap();
    let reported = wait_for(Duration::from_secs(2), || {
        let response = cli_json(&advertised, "peers");
        (response["peers"][0]["telemetry"] == "rejected").then_some(response)
    });
    assert_eq!(reported["peers"][0]["peer"], peer);
    assert_eq!(reported["peers"].as_array().unwrap().len(), 1);
    assert_eq!(reported["peers"][0]["transport"], "tailnet");
    unannounced.set_nonblocking(true).unwrap();
    assert_eq!(
        unannounced.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(directory);
    wait_peers(&advertised, 0);
    let unavailable = wait_for(Duration::from_secs(7), || {
        let state = cli_json(&advertised, "status");
        (state["state"] == "degraded").then_some(state)
    });
    assert_eq!(unavailable["interfaces"], serde_json::json!(["lo"]));
    let mut viewer = subscribe(&advertised, &["ops-man.inspect"]);
    assert!(frame(&mut viewer)["providers"].is_object());
    drop(viewer);
    wait_stopped(&mut active, &advertised);
    drop(cold);
}

#[cfg(target_os = "linux")]
fn start_network(runtime: &Runtime, scope: &str, extra: &[&str]) -> Daemon {
    let daemon = Daemon(
        runtime
            .command()
            .args(["--listen", scope])
            .args(extra)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    drop(connect(runtime));
    daemon
}

#[cfg(target_os = "linux")]
fn cli_json(runtime: &Runtime, operation: &str) -> serde_json::Value {
    let result = Command::new(env!("CARGO_BIN_EXE_meshd"))
        .args([operation, "--json"])
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    serde_json::from_slice(&result.stdout).unwrap()
}

#[cfg(target_os = "linux")]
fn wait_peers(runtime: &Runtime, count: usize) -> serde_json::Value {
    wait_for(Duration::from_secs(7), || {
        let response = cli_json(runtime, "peers");
        (response["peers"].as_array().unwrap().len() == count).then_some(response["peers"].clone())
    })
}

#[cfg(target_os = "linux")]
fn wait_for<T>(duration: Duration, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + duration;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "fixture condition did not become true"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "linux")]
fn stop_cli(runtime: &Runtime) {
    let status = Command::new(env!("CARGO_BIN_EXE_meshd"))
        .arg("stop")
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .status()
        .unwrap();
    assert!(status.success());
}

fn resource_cop_frame(seq: u64, age: u64) -> Vec<u8> {
    let value = serde_json::json!({
        "version": 1, "seq": seq,
        "peer": "11111111-1111-1111-1111-111111111111",
        "session": "22222222-2222-2222-2222-222222222222",
        "providers": {"resource-cop": {"age_ms": age, "pressure": "below_advisory",
            "governor_level": "l0_healthy", "capacity": {"ram":"ample", "disk":"ample",
            "build_slots":"available", "startup_slot":"available"}}}
    });
    format!("{value}\n").into_bytes()
}

#[test]
fn p11_producer_path_refuses_unsafe_and_conflicting_sources() {
    let runtime = Runtime::new();
    let fixtures = runtime.0.join("fixtures");
    fs::create_dir(&fixtures).unwrap();
    fs::set_permissions(&fixtures, fs::Permissions::from_mode(0o755)).unwrap();
    let path = runtime.0.join("producer.sock");
    let mut standalone = runtime.start();
    assert_eq!(exchange(&runtime, REQUEST), RESPONSE);
    assert!(!path.exists());
    standalone.kill();

    let foreign = UnixListener::bind(&path).unwrap();
    let inode = fs::symlink_metadata(&path).unwrap().ino();
    let assert_rejected = |arg: &Path, args: &[&str]| {
        let mut process = Daemon(
            runtime
                .command()
                .arg("--resource-cop-ingress")
                .arg(arg)
                .args(args)
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = process.0.try_wait().unwrap() {
                assert!(!status.success());
                break;
            }
            assert!(Instant::now() < deadline, "invalid ingress started");
            thread::sleep(Duration::from_millis(10));
        }
    };
    assert_rejected(&path, &[]);
    assert_eq!(fs::symlink_metadata(&path).unwrap().ino(), inode);
    drop(foreign);
    fs::remove_file(&path).unwrap();
    assert_rejected(Path::new("relative"), &[]);
    assert_rejected(&fixtures.join("producer.sock"), &[]);
    fs::write(fixtures.join("resource-cop.json"), b"{}").unwrap();
    assert_rejected(&path, &["--fixture-dir", fixtures.to_str().unwrap()]);
    assert!(!path.exists());
}

#[test]
fn p11_producer_bounds_projection_replay_and_cleanup_through_daemon() {
    let runtime = Runtime::new();
    let fixture_dir = runtime.0.join("fixtures");
    fs::create_dir(&fixture_dir).unwrap();
    fs::write(fixture_dir.join("sleepi.json"), b"{\"age_ms\":0}").unwrap();
    let path = runtime.0.join("producer.sock");
    let mut daemon = Daemon(
        runtime
            .command()
            .arg("--persistent")
            .arg("--resource-cop-ingress")
            .arg(&path)
            .arg("--fixture-dir")
            .arg(&fixture_dir)
            .args(["--fixture-interval-ms", "100"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut viewer = subscribe(&runtime, &["ops-man.inspect"]);
    assert_eq!(mode(&path), 0o600);
    let mut producer = UnixStream::connect(&path).unwrap();
    let mut oversized = resource_cop_frame(1, 0);
    oversized.splice(0..0, std::iter::repeat_n(b' ', 16_384));
    let _ = producer.write_all(&oversized);
    drop(producer);
    // Allow polling and buffered input reads before checking a newly sampled frame.
    thread::sleep(Duration::from_millis(300));
    for _ in 0..3 {
        let missing = frame(&mut viewer);
        assert!(
            missing["providers"].get("resource-cop").is_none(),
            "oversized sample published"
        );
    }

    let mut producer = UnixStream::connect(&path).unwrap();
    producer
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let partial = resource_cop_frame(2, 0);
    producer.write_all(&partial[..partial.len() - 1]).unwrap();
    thread::sleep(Duration::from_millis(2200));
    let mut closed = String::new();
    assert_eq!(BufReader::new(producer).read_line(&mut closed).unwrap(), 0);

    let mut producer = UnixStream::connect(&path).unwrap();
    let mut valid = resource_cop_frame(3, 58_500);
    valid.splice(0..0, std::iter::repeat_n(b' ', 16_385 - valid.len()));
    producer.write_all(&valid).unwrap();

    // Allow the buffered reader to consume older ordinary viewer frames.
    let projected = loop {
        let received = frame(&mut viewer);
        if received["providers"].get("resource-cop").is_some() {
            break received;
        }
        assert!(
            received["seq"].as_u64().unwrap() < 45,
            "16 KiB frame never accepted"
        );
    };
    assert_ne!(projected["peer"], "11111111-1111-1111-1111-111111111111");
    let pressure = &projected["providers"]["resource-cop"];
    assert_eq!(pressure["pressure"], "normal");
    assert_eq!(pressure.as_object().unwrap().len(), 2);
    ndx_dev_utils::mesh::decode_summary(projected.to_string().as_bytes()).unwrap();

    drop(producer);
    let mut producer = UnixStream::connect(&path).unwrap();
    producer.write_all(&resource_cop_frame(3, 0)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let received = frame(&mut viewer);
        if received["providers"].get("resource-cop").is_none() {
            break;
        }
        assert!(
            received["providers"]["resource-cop"]["age_ms"]
                .as_u64()
                .unwrap()
                >= 58_500
        );
        assert!(Instant::now() < deadline, "replay refreshed expired sample");
    }
    // SAFETY: the fixture still owns and has not reaped this daemon process.
    assert_eq!(
        unsafe { libc::kill(daemon.0.id() as libc::pid_t, libc::SIGTERM) },
        0
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    while daemon.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "ingress daemon did not stop");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!path.exists());
    assert!(!runtime.socket().exists());
}

#[test]
fn diagnostic_transport_modes_exclude_the_other_scope() {
    for (flag, other) in [("--lan-only", "tailnet"), ("--tailnet-only", "lan")] {
        let rt = Runtime::new();
        let _child = Daemon(
            rt.command()
                .args(["--auto", "--persistent", flag])
                .env("HOME", &rt.0)
                .env("PATH", &rt.0)
                .env("XDG_CONFIG_HOME", &rt.0)
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let out = Command::new(env!("CARGO_BIN_EXE_meshd"))
                .args(["status", "--json"])
                .env("HOME", &rt.0)
                .env("XDG_RUNTIME_DIR", &rt.0)
                .output()
                .unwrap();
            let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
            if v["scopes"].as_array().is_some_and(|scopes| {
                scopes.iter().any(|s| {
                    s["kind"] == other
                        && s["listening"] == "inactive"
                        && s["reason"] == "excluded-by-mode"
                })
            }) {
                break;
            }
            assert!(Instant::now() < deadline, "{flag}: {v}");
            thread::sleep(Duration::from_millis(50));
        }
    }
}
