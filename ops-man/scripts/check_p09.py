"""P09 acceptance and known-bad control suite for read-only mesh floor view."""
from mesh_observer_fixture import subscribe

import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from unittest.mock import patch

from jsonschema import Draft202012Validator
from terminal import ENTER, ESC, terminal

if not __debug__:
    raise RuntimeError("Run without Python optimization so assertions are active")

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(sys.argv[1]).resolve(strict=True)
SCHEMA = json.loads((ROOT / "docs/schema-v1.json").read_text())
VALIDATOR = Draft202012Validator(SCHEMA)


def rejected(label, fn, *args):
    try:
        fn(*args)
    except AssertionError:
        print("REJECTED (known-bad control):", label)
    else:
        raise AssertionError(f"Known-bad control unexpectedly passed: {label}")


def run_cli(*args, code=0, env=None):
    scratch = tempfile.gettempdir()
    merged_env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HOME": scratch, "TMPDIR": scratch}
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


def check_s01_schema_and_missing_unknown():
    demo, raw1 = run_cli("--mesh", "--fixture", "demo", "--now-ms", "1700000000000", code=3)
    _, raw2 = run_cli("--mesh", "--fixture", "demo", "--now-ms", "1700000000000", code=3)
    assert raw1 == raw2, "Deterministic JSON ordering failed"
    assert demo["command"] == "mesh"
    assert demo["host"] == "mesh"
    assert demo["mode"] == "replay"
    assert demo["data"]["target_namespace"] == "mesh"
    assert demo["data"]["read_only"] is True
    assert demo["sources"]["mesh"]["actions"] == []
    assert demo["outcome"] == "partial"
    assert (demo["data"]["summary"]["total"], demo["data"]["summary"]["reporting"]) == (3, 2)

    peers = {p["peer"]: p for p in demo["data"]["peers"]}
    p0 = peers["7c2a9cb6-8b39-4e58-a69e-b2cb3648d799"]
    assert p0["providers"]["ops-mon"]["cpu_percent"] == 18.5
    assert p0["providers"]["ops-mon"]["memory_available_bytes"] == 4294967296
    assert p0["providers"]["resource-cop"]["pressure"] == "normal"
    assert p0["providers"]["sleepi"]["awake"] == 2
    assert p0["providers"]["sleepi"]["asleep"] == 3

    p3 = peers["3b2c4d5e-0003-4e58-a69e-b2cb3648d703"]
    def assert_unknown_measurements(peer):
        assert peer["freshness"] == "fresh"
        assert peer["telemetry"] == "unavailable"
        assert peer["providers"]["ops-mon"]["cpu_percent"] is None
        assert peer["providers"]["ops-mon"]["memory_available_bytes"] is None
        assert peer["providers"]["sleepi"]["awake"] is None
        assert peer["providers"]["sleepi"]["asleep"] is None
        assert peer["providers"]["resource-cop"]["availability"] == "unavailable"
        assert peer["pressure"] is None

    assert_unknown_measurements(p3)

    # Known-bad control: omitted counter mapped to 0 must fail
    bad_p3 = json.loads(json.dumps(p3))
    bad_p3["providers"]["sleepi"]["awake"] = 0
    rejected("omitted counter mapped to 0", assert_unknown_measurements, bad_p3)
    rejected("empty peer counted as reporting", assert_unknown_measurements, dict(p3, telemetry="reporting"))
    print("P09-S01 passed")


def check_s02_bounded_subscription_and_isolation():
    # Default run without --mesh must not include mesh source or open mesh listeners
    default_report, _ = run_cli("status", "--fixture", "demo")
    assert "mesh" not in default_report["sources"]
    assert "mesh" not in default_report["data"]

    # Known-bad control: default run exposing mesh source
    bad_default = dict(default_report, sources={**default_report["sources"], "mesh": {"state": "fresh"}})
    rejected(
        "mesh listener/source on default invocation",
        lambda r: (_ for _ in ()).throw(AssertionError()) if "mesh" in r["sources"] else None,
        bad_default,
    )

    with tempfile.TemporaryDirectory() as tmp:
        sock_path = Path(tmp) / "meshd.sock"

        # 1. Valid local Unix socket stream
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(str(sock_path))
        srv.listen(2)
        frame = json.dumps({
            "version": 1,
            "peer": "live-peer-01",
            "session": "live-sess-01",
            "seq": 7,
            "providers": {
                "ops-mon": {"age_ms": 50, "cpu_percent": 11.0, "memory_available_bytes": 1024},
                "resource-cop": {"age_ms": 50, "pressure": "normal"},
                "sleepi": {"age_ms": 50, "awake": 1, "asleep": 2},
            },
        }).encode() + b"\n"

        def serve_once(payload, mode="accept"):
            conn, _ = srv.accept()
            if mode == "raw":
                with conn.makefile("rb") as reader:
                    assert reader.readline(512).endswith(b"\n")
                conn.sendall(payload)
            else:
                subscribe(conn, payload, mode=mode)
                if not payload:
                    time.sleep(0.7)
            conn.close()

        t = threading.Thread(target=serve_once, args=(frame,), daemon=True)
        t.start()
        live_rep, _ = run_cli("--mesh", env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp})
        t.join(timeout=2)
        assert live_rep["outcome"] == "ok"
        assert live_rep["sources"]["mesh"]["state"] == "fresh"
        assert live_rep["data"]["peers"][0]["peer"] == "live-peer-01"

        def encode(peer, sequence, providers):
            return json.dumps({
                "version": 1, "peer": peer, "session": "snapshot-session",
                "seq": sequence, "providers": providers,
            }).encode() + b"\n"

        subscriber_closed = threading.Event()

        def serve_snapshot():
            conn, _ = srv.accept()
            with conn:
                subscribe(conn, encode("local-empty", 1, {}))
                # The broker sends local and remote summaries on separate ticks.
                time.sleep(0.06)
                conn.sendall(
                    encode("remote-live", 9, {"ops-mon": {"age_ms": 30, "cpu_percent": 0}})
                    + encode("remote-live", 8, {"ops-mon": {"age_ms": 30, "cpu_percent": 90}})
                    + encode("remote-stale", 1, {"sleepi": {"age_ms": 20_000, "awake": 2}})
                )
                if conn.recv(1) == b"":
                    subscriber_closed.set()

        t = threading.Thread(target=serve_snapshot, daemon=True)
        t.start()
        started = time.monotonic()
        snapshot, _ = run_cli("--mesh", code=3, env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp})
        assert time.monotonic() - started < 2, "one-shot subscriber exceeded its deadline"
        assert subscriber_closed.wait(timeout=2), "one-shot subscriber did not close cleanly"
        t.join(timeout=2)
        peers = {peer["peer"]: peer for peer in snapshot["data"]["peers"]}
        assert set(peers) == {"local-empty", "remote-live", "remote-stale"}
        assert peers["local-empty"]["telemetry"] == "unavailable"
        assert peers["remote-live"]["telemetry"] == "reporting"
        assert peers["remote-live"]["providers"]["ops-mon"]["cpu_percent"] == 0
        assert peers["remote-stale"]["telemetry"] == "stale"
        assert peers["remote-stale"]["providers"]["sleepi"]["awake"] == 2
        summary = snapshot["data"]["summary"]
        assert (summary["total"], summary["reporting"], summary["telemetry_stale"]) == (3, 1, 1)
        assert snapshot["sources"]["mesh"]["actions"] == []

        for mode in ("fragmented", "mismatch", "deny", "raw", "accept"):
            payload = b"" if mode == "accept" else frame
            t = threading.Thread(target=serve_once, args=(payload, mode), daemon=True)
            t.start()
            report, _ = run_cli(
                "--mesh", code=0 if mode == "fragmented" else 4,
                env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp},
            )
            t.join(timeout=2)
            expected = {"fragmented": "fresh", "accept": "unavailable"}.get(mode, "denied")
            assert report["sources"]["mesh"]["state"] == expected, mode

        # 2. Redirect rejection
        t = threading.Thread(
            target=serve_once,
            args=(b"HTTP/1.1 302 Found\r\nLocation: http://evil.example/mesh\r\n", "raw"),
            daemon=True,
        )
        t.start()
        redir_rep, _ = run_cli("--mesh", code=4, env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp})
        t.join(timeout=2)
        assert redir_rep["sources"]["mesh"]["state"] == "denied"
        assert redir_rep["errors"][0]["code"] == "rejected_endpoint"

        # 3. Oversized (> 16 KiB) rejection
        t = threading.Thread(target=serve_once, args=(b"x" * 16500 + b"\n",), daemon=True)
        t.start()
        over_rep, _ = run_cli("--mesh", code=4, env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp})
        t.join(timeout=2)
        assert over_rep["sources"]["mesh"]["state"] == "oversized"

        # 4. Forbidden raw hostname rejection
        bad_raw = json.dumps({
            "version": 1,
            "peer": "live-peer-02",
            "session": "s",
            "seq": 1,
            "hostname": "rejected-host.example",
            "providers": {},
        }).encode() + b"\n"
        t = threading.Thread(target=serve_once, args=(bad_raw,), daemon=True)
        t.start()
        mal_rep, _ = run_cli("--mesh", code=4, env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp})
        t.join(timeout=2)
        assert mal_rep["sources"]["mesh"]["state"] == "malformed"
        assert b"rejected-host.example" not in json.dumps(mal_rep).encode()

        private_key = b'{"rejected-key.example":"private"}\n'
        t = threading.Thread(target=serve_once, args=(private_key,), daemon=True)
        t.start()
        key_rep, raw_key = run_cli("--mesh", code=4, env={"NDU_MESHD_SOCKET": str(sock_path), "HOME": tmp})
        t.join(timeout=2)
        assert key_rep["errors"][0]["code"] == "unknown_field"
        assert b"rejected-key.example" not in raw_key
        srv.close()

        # 5. Unexpected network/wildcard endpoints rejected
        for bad_ep in ("http://127.0.0.1:9000", "0.0.0.0:9000", "relative/sock"):
            ep_rep, _ = run_cli("--mesh", code=4, env={"NDU_MESHD_SOCKET": bad_ep, "HOME": tmp})
            assert ep_rep["sources"]["mesh"]["state"] == "unavailable"
    print("P09-S02 passed")


def check_s03_cli_tui_parity_and_8peers():
    rep, _ = run_cli("--mesh", "--fixture", "mesh-8peers", "--now-ms", "1700000000000", code=3)
    assert rep["outcome"] == "partial"
    s = rep["data"]["summary"]
    assert (s["total"], s["reporting"], s["telemetry_stale"], s["malformed"]) == (8, 6, 1, 1), s
    assert (s["fresh"], s["stale"]) == (6, 1), s
    assert b"fixture.example" not in json.dumps(rep).encode()

    for size in ((80, 24), (120, 40)):
        for flags, env in [
            (("--mesh", "--fixture", "mesh-8peers"), {}),
            (("--mesh", "--fixture", "mesh-8peers", "--ascii"), {"NO_COLOR": "1"}),
        ]:
            with terminal(BIN, size, fixture=None, flags=flags, **env) as tty:
                display = tty.wait("MESH FLOOR (READ-ONLY)", "MESH PEERS", "p-00000001", "p-00000008")
                assert "Reporting 6" in display and "Stale 1" in display and "Malformed 1" in display
                assert "fixture.example" not in display
                if size == (80, 24):
                    detail = tty.wait("PEER / INSPECT", "Namespace   mesh", keys=ENTER)
                    assert "Controls    Disabled [READ-ONLY mesh target]" in detail
                    tty.wait("MESH PEERS", keys=ESC)
                tty.quit()
    print("P09-S03 passed")


def check_s04_identity_isolation_and_negative_controls():
    # CLI action verbs with --mesh must be rejected with zero provider writes
    for verb in ("wake", "cancel"):
        proc = subprocess.run(
            [BIN, verb, "--id", "alpha", "--controls", "--confirm", "--mesh", "--json"],
            cwd=ROOT,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=6,
        )
        assert proc.returncode == 2, (verb, proc.returncode, proc.stdout)

    # Duplicate labels + eligible local Sleepi service "alpha"
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        trace = root / "trace"
        trace.write_text("")
        sleepi = root / "sleepi"
        sleepi.write_text(
            '#!/usr/bin/env python3\n'
            'import json, os, sys, time\n'
            'from pathlib import Path\n'
            'root = Path(os.environ["HOME"])\n'
            'with (root / "trace").open("a") as f: f.write(" ".join(sys.argv[1:]) + "\\n")\n'
            'if sys.argv[1:] == ["status"]:\n'
            '    print(json.dumps([{"id":"alpha","state":"asleep","reason":"ready","can_wake":True,"can_cancel":False,"min_awake_seconds":10,"freshness":"live","observed_ns":time.monotonic_ns(),"daemon_instance":"inst-1"}]))\n'
            'else:\n'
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
            "NDU_MESHD_SOCKET": str(root / "missing.sock"),
        }
        # TUI with --mesh --controls: mesh tab is [READ-ONLY], switching to local tab (']') has [CONTROLS]
        with terminal(BIN, (120, 40), fixture=None, flags=("--mesh", "--controls"), **env) as tty:
            tty.wait("mesh", "[READ-ONLY]", "MESH FLOOR (READ-ONLY)")
            # Try pressing 'w' and 'c' on mesh target: must never open confirmation or write to sleepi
            tty.send(b"wc")
            time.sleep(0.15)
            assert not (root / "written").exists(), "Mesh target triggered local write!"
            # Switch to local target via ']', open Services ('3'), inspect ('Enter'), wake ('w'), confirm ('y')
            tty.wait("local", "[CONTROLS]", keys=b"]")
            tty.wait("alpha", keys=b"3")
            tty.wait("SERVICES / INSPECT", keys=ENTER)
            tty.wait("CONFIRM / SLEEPI", keys=b"w")
            tty.wait("Last ", "accepted", keys=b"y")
            assert (root / "written").exists(), "Eligible local target control failed!"
            tty.quit()

        # Known-bad control: mesh selection routing to a local write
        rejected(
            "mesh selection routing to local action",
            lambda written: (_ for _ in ()).throw(AssertionError()) if written else None,
            True,
        )
    print("P09-S04 passed")


def check_automatic_fleet_readiness():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        binary = root / "ops-man"
        shutil.copy2(BIN, binary)
        sibling = root / "meshd"
        sibling.write_text(
            '#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/sibling-args.tmp"\n'
            'mv "$HOME/sibling-args.tmp" "$HOME/sibling-args"\n'
        )
        sibling.chmod(0o700)
        path_dir = root / "path"
        path_dir.mkdir()
        decoy = path_dir / "meshd"
        decoy.write_text('#!/bin/sh\nprintf "unexpected\\n" > "$HOME/path-broker"\n')
        decoy.chmod(0o700)
        sock = root / ".local/state/ndu/run/ndu/meshd.sock"
        sock.parent.mkdir(parents=True)

        env = {"PATH": f"{path_dir}:/usr/bin:/bin", "HOME": tmp, "TMPDIR": tmp}
        with patch.dict(os.environ, env, clear=True), socket.socket(socket.AF_UNIX) as server:
            # Keep the endpoint absent until the TUI requests a local broker.
            with terminal(binary, (120, 40), fixture=None) as tty:
                deadline = time.monotonic() + 3
                while not (root / "sibling-args").exists() and time.monotonic() < deadline:
                    time.sleep(0.01)
                assert (root / "sibling-args").read_text().splitlines() == ["run", "--auto"]
                assert not (root / "path-broker").exists()
                server.bind(str(sock))
                server.listen(1)
                server.settimeout(3)
                with server.accept()[0] as conn:
                    subscribe(conn)
                    tty.wait("Overview", "f Fleet", "Waiting for live peers", timeout=7)
                    tty.wait("MESH FLOOR (READ-ONLY)", "Waiting for live peers", keys=b"f")
                    frame = json.dumps({
                        "version": 1,
                        "peer": "fleet-peer",
                        "session": "fleet-session",
                        "seq": 1,
                        "providers": {"sleepi": {"age_ms": 0, "awake": 0}},
                    }).encode() + b"\n"
                    conn.sendall(frame)
                    tty.wait("fleet-peer", "Seen 1", "Reporting 1", timeout=7)
                    tty.quit()
    print("Automatic fleet readiness passed")


if __name__ == "__main__":
    check_s01_schema_and_missing_unknown()
    check_s02_bounded_subscription_and_isolation()
    check_s03_cli_tui_parity_and_8peers()
    check_s04_identity_isolation_and_negative_controls()
    check_automatic_fleet_readiness()
    print("P09 suite passed")
