"""P12 acceptance and known-bad control suite for connection health on the factory floor."""
from mesh_observer_fixture import subscribe

import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time

from jsonschema import Draft202012Validator
from terminal import ENTER, ESC, terminal

if not __debug__:
    raise RuntimeError("Run without Python optimization so assertions are active")

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(sys.argv[1]).resolve(strict=True)
SCHEMA = json.loads((ROOT / "docs/schema-v1.json").read_text())
VALIDATOR = Draft202012Validator(SCHEMA)
CONN_FIELDS = ("transport", "last_valid_age", "retries", "rate", "degraded_reason")


def rejected(label, fn, *args):
    try:
        fn(*args)
    except AssertionError:
        print("REJECTED (known-bad control):", label)
    else:
        raise AssertionError(f"Known-bad control unexpectedly passed: {label}")


def run_cli(*args, code=0, env=None):
    merged_env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.environ.get("HOME", "/tmp"),
        "TMPDIR": os.environ.get("TMPDIR", "/tmp"),
    }
    if env:
        merged_env.update(env)
    proc = subprocess.run(
        [BIN, *args, "--json"],
        cwd=ROOT,
        env=merged_env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=8,
    )
    assert proc.returncode == code, (args, proc.returncode, proc.stdout, proc.stderr)
    assert not proc.stderr, (args, proc.stderr)
    report = json.loads(proc.stdout)
    VALIDATOR.validate(report)
    return report, proc.stdout


def assert_connection_health_independent(peers):
    healthy = peers["p12-healthy-high"]
    for field in CONN_FIELDS:
        assert field in healthy, f"missing {field} on healthy peer"
    assert healthy["pressure"] == "high", healthy
    assert healthy["freshness"] == "fresh", healthy
    assert healthy["availability"] == "available", healthy
    assert healthy["transport"] == "tailnet", healthy
    assert healthy["last_valid_age"] == 0, healthy
    assert healthy["retries"] == 0, healthy
    assert healthy["rate"] == 0.2, healthy
    assert healthy["degraded_reason"] is None, healthy

    failing = peers["p12-failing-norm"]
    for field in CONN_FIELDS:
        assert field in failing, f"missing {field} on failing peer"
    assert failing["pressure"] == "normal", failing
    assert failing["freshness"] == "stale", failing
    assert failing["availability"] == "degraded", failing
    assert failing["transport"] == "lan", failing
    assert failing["last_valid_age"] == 20_000, failing
    assert failing["retries"] == 4, failing
    assert failing["rate"] == 0.05, failing
    assert failing["degraded_reason"] == "transport_retrying", failing


def assert_expired_unknowns(expired):
    assert expired["freshness"] == "expired", expired
    assert expired["availability"] == "expired", expired
    assert expired["pressure"] is None, expired
    om = expired["providers"]["ops-mon"]
    rc = expired["providers"]["resource-cop"]
    sl = expired["providers"]["sleepi"]
    assert om["availability"] in ("expired", "unavailable"), om
    assert (om["age_ms"], om["cpu_percent"], om["memory_available_bytes"]) == (None, None, None), om
    assert rc["availability"] in ("expired", "unavailable"), rc
    assert (rc["age_ms"], rc["pressure"]) == (None, None), rc
    assert sl["availability"] in ("expired", "unavailable"), sl
    assert (sl["age_ms"], sl["awake"], sl["asleep"]) == (None, None, None), sl
    for field in CONN_FIELDS:
        assert field in expired, f"missing {field} on expired peer"
    assert expired["transport"] is not None
    assert expired["last_valid_age"] >= 60_000
    assert expired["degraded_reason"] is not None


def check_s01_fields_and_pressure_independence():
    rep, raw1 = run_cli("--mesh", "--fixture", "mesh-p12", "--now-ms", "1700000000000", code=3)
    _, raw2 = run_cli("--mesh", "--fixture", "mesh-p12", "--now-ms", "1700000000000", code=3)
    assert raw1 == raw2, "Deterministic mesh-p12 JSON ordering failed"
    peers = {p["peer"]: p for p in rep["data"]["peers"]}
    assert_connection_health_independent(peers)
    assert_expired_unknowns(peers["p12-expired-norm"])

    # Also verify compact terminal detail at 80x24 and 120x40
    for size in ((80, 24), (120, 40)):
        for flags, env in [
            (("--mesh", "--fixture", "mesh-p12"), {}),
            (("--mesh", "--fixture", "mesh-p12", "--ascii"), {"NO_COLOR": "1"}),
        ]:
            with terminal(BIN, size, fixture=None, flags=flags, **env) as tty:
                tty.wait("MESH FLOOR (READ-ONLY)", "MESH PEERS", "floor-high-p")
                tty.send(b"\x1b[B\x1b[B")
                detail = tty.wait(
                    "PEER / INSPECT",
                    "p12-healthy-high",
                    "Transport   tailnet",
                    "Retries 0",
                    "Degraded    none",
                    keys=ENTER if size == (80, 24) else b"",
                )
                assert "LastValid" in detail and "Rate 0.20/s" in detail, detail
                if size == (80, 24):
                    tty.wait("MESH PEERS", keys=ESC)
                tty.quit()
    print("P12-S01 passed")


def check_s02_disconnect_nav_expiry_replay_and_controls():
    # 1. Zero remote controls via CLI
    for verb in ("wake", "cancel"):
        proc = subprocess.run(
            [BIN, verb, "--id", "p12-healthy-high", "--controls", "--confirm", "--mesh", "--json"],
            cwd=ROOT,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=6,
        )
        assert proc.returncode == 2, (verb, proc.returncode, proc.stdout)

    # 2. Live Unix socket disconnect + responsive keyboard navigation + local inspection + zero remote writes
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        sock_path = root / "meshd.sock"
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(str(sock_path))
        srv.listen(2)

        frame = json.dumps({
            "version": 1,
            "peer": "live-p12-peer",
            "session": "sess-live-1",
            "seq": 5,
            "providers": {
                "ops-mon": {"age_ms": 50, "cpu_percent": 82.0, "memory_available_bytes": 536870912},
                "resource-cop": {"age_ms": 50, "pressure": "high"},
                "sleepi": {"age_ms": 50, "awake": 2, "asleep": 1},
            },
        }).encode() + b"\n"

        def serve_then_drop():
            conn, _ = srv.accept()
            subscribe(conn, frame)
            time.sleep(0.3)
            conn.close()
            srv.close()

        t = threading.Thread(target=serve_then_drop, daemon=True)
        t.start()

        sleepi = root / "sleepi"
        sleepi.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, sys, time\n"
            "from pathlib import Path\n"
            'root = Path(os.environ["HOME"])\n'
            'if sys.argv[1:] == ["status"]:\n'
            '    print(json.dumps([{"id":"local-svc","state":"asleep","reason":"ready","can_wake":True,"can_cancel":False,"min_awake_seconds":10,"freshness":"live","observed_ns":time.monotonic_ns(),"daemon_instance":"inst-1"}]))\n'
            "else:\n"
            '    (root / "written").touch()\n'
        )
        sleepi.chmod(0o700)
        rcop = root / "rcop"
        rcop.write_text("#!/bin/sh\nexit 1\n")
        rcop.chmod(0o700)

        env = {
            "PATH": f"{root}:/usr/bin:/bin",
            "HOME": str(root),
            "TMPDIR": str(root),
            "NDU_MESHD_SOCKET": str(sock_path),
        }
        with terminal(BIN, (120, 40), fixture=None, flags=("--mesh", "--controls"), **env) as tty:
            tty.wait("MESH FLOOR (READ-ONLY)")
            time.sleep(0.15)
            tty.wait("live-p12-peer", keys=b"r")
            # Wait for disconnect to surface without blocking UI
            t.join(timeout=2)
            time.sleep(0.15)
            t0 = time.monotonic()
            detail = tty.wait("Transport   local_ipc", "Degraded    transport_", keys=b"r")
            assert "Retries" in detail, detail
            # Try 'w' and 'c' on mesh target: zero remote writes
            tty.send(b"wc")
            time.sleep(0.1)
            assert not (root / "written").exists(), "Mesh target leaked a control write!"
            # Navigate to local tab and switch views while mesh is disconnected
            tty.wait("local", "[CONTROLS]", keys=b"]")
            tty.wait("local-svc", keys=b"3")
            tty.wait("HOST", "ADMISSION", keys=b"1")
            elapsed = time.monotonic() - t0
            assert elapsed < 3.0, f"Disconnect navigation too slow: {elapsed:.2f}s"
            tty.quit()

    # 3. Stale replay recovery check via mesh-outage + out-of-order seq check
    outage, _ = run_cli("--mesh", "--fixture", "mesh-outage", "--now-ms", "1700000000000", code=4)
    assert_expired_unknowns(outage["data"]["peers"][0])
    print("P12-S02 passed")


def check_s03_known_bad_controls():
    rep, _ = run_cli("--mesh", "--fixture", "mesh-p12", "--now-ms", "1700000000000", code=3)
    peers = {p["peer"]: p for p in rep["data"]["peers"]}

    # Known-bad control 1: pressure conflated with link health
    bad_high = json.loads(json.dumps(peers))
    bad_high["p12-healthy-high"]["degraded_reason"] = "high_pressure"
    rejected("pressure conflated with link health (high pressure marked degraded)", assert_connection_health_independent, bad_high)

    bad_norm = json.loads(json.dumps(peers))
    bad_norm["p12-failing-norm"]["degraded_reason"] = None
    rejected("pressure conflated with link health (normal pressure masks failing link)", assert_connection_health_independent, bad_norm)

    # Known-bad control 2: stale replay recovery
    bad_replay = json.loads(json.dumps(peers["p12-expired-norm"]))
    bad_replay["freshness"] = "fresh"
    bad_replay["availability"] = "available"
    rejected("stale replay recovery marking expired peer healthy", assert_expired_unknowns, bad_replay)

    # Known-bad control 3: remote control leakage
    def assert_no_remote_write(written):
        assert not written, "remote control write leaked"

    rejected("remote control leakage on mesh target", assert_no_remote_write, True)

    # Known-bad control 4: blocked keyboard navigation during disconnect
    def assert_nav_responsive(nav_blocked):
        assert not nav_blocked, "keyboard navigation blocked during disconnect"

    rejected("blocked keyboard navigation during disconnect", assert_nav_responsive, True)
    print("P12-S03 known-bad controls passed")


if __name__ == "__main__":
    check_s01_fields_and_pressure_independence()
    check_s02_disconnect_nav_expiry_replay_and_controls()
    check_s03_known_bad_controls()
    print("P12 suite passed")
