#!/usr/bin/env python3
"""Run the alpha.6 Linux first-use baseline and print sanitized observations."""

import fcntl
import hashlib
import json
import os
from pathlib import Path
import stat
import pty
import re
import select
import socket
import struct
import subprocess
import sys
import termios
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "protocol"))
from packaged_fleet import line, server, wait_for

RELEASE = "v0.1.0-alpha.6"
INSTALLER_SHA = "c5215b387135c13e9cc0d7a8c21fd2a786fc3c656028447b13f3e8c30d8ff6c6"


def command(*args, code=0):
    result = subprocess.run(args, capture_output=True, timeout=30)
    assert result.returncode == code, f"{args}: expected exit {code}, got {result.returncode}"
    return result.stdout if result.stdout else result.stderr


def screen(args, cols, rows, steps, capture):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        with subprocess.Popen(args, stdin=slave, stdout=slave, stderr=slave) as process:
            transcript = bytearray()
            try:
                for key, pattern in steps:
                    if key:
                        os.write(master, key)
                    buffer = b""
                    deadline = time.monotonic() + 15
                    while not re.search(pattern, buffer, flags=re.I):
                        remaining = deadline - time.monotonic()
                        if remaining <= 0 or not select.select([master], [], [], remaining)[0]:
                            raise AssertionError(f"{args}: missing terminal text {pattern!r}")
                        chunk = os.read(master, 65536)
                        buffer += chunk
                        transcript.extend(chunk)
                os.write(master, b"q")
                assert process.wait(timeout=5) == 0
            finally:
                capture.write_bytes(transcript)
                if process.poll() is None:
                    process.kill()
            return bytes(transcript)
    finally:
        os.close(slave)
        os.close(master)


def observe(frame, broker_args):
    provider = frame["providers"].get("ops-mon", {})
    if "cpu_percent" not in provider:
        return {"state": "unavailable"}
    assert "--fixture-dir" in broker_args, "unexpected CPU reading without a fixture source"
    assert "--resource-cop-ingress" not in broker_args
    directory = Path(broker_args[broker_args.index("--fixture-dir") + 1])
    fixture = json.loads((directory / "ops-mon.json").read_text())
    cpu_percent = provider["cpu_percent"]
    assert cpu_percent == fixture["cpu_percent"], "broker CPU differs from its fixture"
    return {"state": "reporting", "source": "fixture", "cpu_percent": cpu_percent}


def require_observation(actual, expected):
    assert actual == expected, f"expected {expected}, got {actual}"


def reject_control(actual, expected):
    try:
        require_observation(actual, expected)
    except AssertionError:
        return
    raise AssertionError("bad control passed")


def mesh_sample(work, fixture):
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    endpoint = runtime / "ndu/meshd.sock"
    peer = "00000000-0000-4000-a000-000000000001"
    instance = "00000000-0000-4000-b000-000000000001"
    providers = {} if fixture is None else {"ops-mon": {"age_ms": 30, "cpu_percent": fixture}}
    remote_frame = {"version": 1, "peer": peer, "session": instance, "seq": 1, "providers": providers}

    def reply(request):
        return line(remote_frame) if request == b"next\n" else None

    with server(reply) as remote:
        directory = line({"version": 1, "participants": [
            {"peer": peer, "instance": instance, "endpoint": remote,
             "reachable": True, "ttl_seconds": 15}
        ]})
        with server(lambda request: directory) as address:
            args = ["meshd", "run", "--persistent", "--listen", "lo=127.0.0.1:0",
                    "--tailnet-directory", address]
            if fixture is not None:
                fixtures = work / "fixtures"
                fixtures.mkdir(exist_ok=True)
                (fixtures / "ops-mon.json").write_bytes(line(providers["ops-mon"]))
                args += ["--fixture-dir", str(fixtures)]
            with subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as broker:
                try:
                    wait_for(endpoint.exists, "isolated broker IPC missing")
                    with socket.socket(socket.AF_UNIX) as local:
                        local.settimeout(8)
                        local.connect(str(endpoint))
                        local.sendall(line({"version": 1, "op": "subscribe", "client": peer,
                                            "capabilities": ["ops-mon.sample"]}))
                        with local.makefile("rb") as stream:
                            accepted = json.loads(stream.readline())
                            assert "ops-mon.sample" in str(accepted)
                            local_reading = json.loads(stream.readline())
                    status = json.loads(command("meshd", "status", "--json"))
                    assert status["state"] == "running"
                    host, port = status["listen"].rsplit(":", 1)
                    assert host == "127.0.0.1"
                    with socket.create_connection((host, int(port)), timeout=5) as subscriber:
                        subscriber.sendall(b"next\n")
                        with subscriber.makefile("rb") as stream:
                            network_reading = json.loads(stream.readline())

                    def validated():
                        entries = json.loads(command("meshd", "peers", "--json"))["peers"]
                        return bool(entries) and entries[0].get("telemetry") == "validated"

                    wait_for(validated, "loopback discovery route did not validate", timeout=20)
                    return [observe(frame, broker.args) for frame in (local_reading, network_reading)]
                finally:
                    if broker.poll() is None:
                        try:
                            command("meshd", "stop")
                            broker.wait(timeout=8)
                        finally:
                            if broker.poll() is None:
                                broker.kill()


def run(work):
    for key, directory in (("HOME", work / "home"), ("XDG_RUNTIME_DIR", work / "run"),
                           ("TMPDIR", work), ("TMP", work), ("TEMP", work)):
        if (Path(os.environ[key]).resolve() != directory or not directory.is_dir()
                or stat.S_IMODE(directory.stat().st_mode) != 0o700):
            raise ValueError(f"{key} must point to the corresponding private job directory")
    for directory in (work / "home", work / "run"):
        if any(directory.iterdir()):
            raise ValueError(f"{directory.name} must be empty before starting the trial")
    installer = work / "install.sh"
    command("curl", "-fsSL", f"https://github.com/ndx-au/ndu/releases/download/{RELEASE}/install.sh",
            "-o", str(installer))
    assert hashlib.sha256(installer.read_bytes()).hexdigest() == INSTALLER_SHA
    with (work / "install.log").open("wb") as log:
        subprocess.run(["sh", installer, "--version", RELEASE, "--binaries-only", "--plain"],
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=180)
    install = (work / "install.log").read_bytes()
    assert b"verified native binaries" in install and b"Service setup skipped" in install
    assert RELEASE[1:].encode() in command("ndu", "version")
    doctor = command("ndu", "doctor")
    assert all(fragment in doctor for fragment in (b"installation checks passed", b"(missing)",
                                                   b"Sleepi status socket: absent",
                                                   b"Resource Cop socket: absent"))
    print("install: verified alpha.6; binaries-only; doctor exit 0; Sleepi and Resource Cop absent")

    for cols, rows in ((80, 24), (132, 42)):
        screen(["ops-mon"], cols, rows, [
            (b"", rb"GRID 1/1[\s\S]*?cpu[\s\S]*?\x1b\[4;[0-9]+H(?:\x1b\[[0-9;]+m)* *\?"),
            (b"", rb"\x1b\[4;[0-9]+H(?:\x1b\[[0-9;]+m)* *[0-9.]+%"),
            (b"\r", rb"FOCUS"), (b"?", rb"Esc close"), (b"\x1b", rb"FOCUS"),
        ], work / f"ops-mon-{cols}.pty")
    assert b"offline" in command("rcop", "status", code=1)
    processes = json.loads(command("rcop", "processes", "--json"))
    assert processes
    assert b"%CPU" in command("top", "-b", "-n", "1", "-o", "%CPU", "-w", "80")
    for extra in ([], ["--previous-boot"]):
        assert b"cannot read incident history" in command("rcop", "incidents", "--history", *extra, code=1)
    print("local: Ops Mon warmup and numeric CPU, Grid/Focus/help at 80x24 and 132x42;"
          " rcop process groups available; daemon and history unavailable")

    for verb in ("resources", "events"):
        assert json.loads(command("ops-man", verb, code=4))["outcome"] == "unavailable"
    screen(["ops-man", "tui", "--no-color"], 80, 24,
           [(b"", rb"unavailable"), (b"6", rb"diagnostics")], work / "live.pty")
    demo_args = ["ops-man", "tui", "--fixture", "demo", "--no-color"]
    demo_screen = screen(demo_args, 80, 24,
                         [(b"", rb"\[REPLAY\][\s\S]*?\[READ-ONLY\][\s\S]*?indexer"),
                          (b"4", rb"compile")], work / "demo.pty")
    visible = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", demo_screen)
    demo_evidence = {
        "source": f"fixture:{demo_args[demo_args.index('--fixture') + 1]}",
        "mode": "replay" if b"[REPLAY]" in visible else "unknown",
        "read_only": b"[READ-ONLY]" in visible,
        "fixture_label_on_screen": bool(re.search(rb"\b(?:fixture|demo)\b", visible, re.I)),
    }
    expected_demo = {"source": "fixture:demo", "mode": "replay", "read_only": True,
                     "fixture_label_on_screen": False}
    require_observation(demo_evidence, expected_demo)
    reject_control(demo_evidence | {"source": "live"}, expected_demo)
    print("ops-man demo evidence", json.dumps(demo_evidence, sort_keys=True))
    archive = work / "incident.json"
    archive.write_bytes(command("ops-man", "events", "--fixture", "demo", "--export", "--json"))
    assert b"indexer" in command("ops-man", "events", "--replay", str(archive), "--entity", "indexer")
    screen(["ops-man", "tui", "--replay", str(archive), "--no-color"], 80, 24,
           [(b"", rb"indexer"), (b"\r", rb"uncertain")], work / "replay.pty")
    print("ops-man: live resources/events unavailable; diagnostics opens;"
          " events archive replays indexer and uncertain ordering")

    assert b"sleepi init" in command("sleepi", "status", code=1)
    command("sleepi", "init", "--guide")
    command("sleepi", "init")
    decision = json.loads(command("sleepi", "--check"))
    assert decision["observation_source"] == "offline" and decision["decision"] == "defer"
    assert json.loads(command("sleepi", "status"))[0]["state"] == "unreachable"
    assert json.loads(command("sleepi", "summary"))["providers"] == {}
    services = json.loads(command("ops-man", "services", code=4))
    assert services["data"]["services"][0]["state"] == "unreachable"
    print("partial setup: Sleepi offline idle decision defer; live runtime unreachable;"
          " empty summary; Ops Man retains unreachable service")

    assert json.loads(command("meshd", "status", "--json"))["state"] == "disabled"
    unavailable = {"state": "unavailable"}
    for fixture in (None, 44.5, 0):
        observations = mesh_sample(work, fixture)
        expected = unavailable if fixture is None else {
            "state": "reporting", "source": "fixture", "cpu_percent": fixture
        }
        for observation in observations:
            require_observation(observation, expected)
        print("mesh: loopback route validated; first CPU readings", json.dumps(
            dict(zip(("owner_ipc", "loopback_tcp"), observations)), sort_keys=True))
        if fixture == 44.5:
            reject_control(observations[1] | {"source": "live"}, expected)
        if fixture == 0:
            reject_control(observations[1], unavailable)
    print("controls rejected: demo or fixture CPU labeled live; fixture zero substituted for missing data")


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve())
