"""Exercise real process boundaries with protocol-shaped disposable providers."""
from collections import Counter
from pathlib import Path
import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time

if not __debug__:
    raise SystemExit("Assertions required")
binary = Path(sys.argv[1]).resolve(strict=True)
rcop_args = "incidents --history --last 10 --json"


def rejected(name, check, *args):
    try:
        check(*args)
    except AssertionError:
        print("Rejected", name)
    else:
        raise AssertionError(f"Missed {name}")


def passive(log):
    assert Counter(log) == Counter({"sleepi status": 100, "rcop " + rcop_args: 100})


def no_child(pid):
    assert not Path(f"/proc/{pid}").exists()


def provider_helpers():
    # Linux PR_SET_CHILD_SUBREAPER makes the test adopt orphaned grandchildren.
    # Wait on the actual helper, independent of the host init's reaping policy.
    assert ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0
    leaks = []
    for action, code in (("exit 0", 0), ("exit 1", 4), ("exec /bin/sleep 5", 4)):
        install("sleepi", f"/bin/sleep 5 >/dev/null &\necho $! > helper\necho '[]'\n{action}")
        report = run(code, "services")
        if action.startswith("exec"):
            matches(report["sources"]["sleepi"]["state"], "timed_out")
        pid = int((root / "helper").read_text())
        time.sleep(0.1)
        if os.waitpid(pid, os.WNOHANG)[0] == 0:
            leaks.append(action)
            os.kill(pid, 9)
            os.waitpid(pid, 0)
        no_child(pid)
    assert not leaks, f"provider helpers survived {leaks}"
    print("No surviving helpers after success, failure or timeout")


def unavailable(report):
    assert report["mode"] == "live" and not report["data"]


def missing(value):
    assert value is None


def matches(state, expected):
    assert state == expected, (state, expected)


def install(name, body):
    path = root / name
    path.write_text('#!/bin/sh\necho "' + name + ' $*" >>calls\n' + body + '\n')
    path.chmod(0o700)


def rcop():
    install("rcop", 'exec /bin/cat history')


def sleepi():
    install("sleepi", 'exec /bin/cat rows')


def service(name, state):
    return dict(id=name, state=state, reason="Waiting for startup capacity.",
                min_awake_seconds=60, can_wake=False, freshness="live",
                observed_ns=time.monotonic_ns(), new_field="omitted")


def run(code, command="status", **env):
    proc = subprocess.run(
        [binary, command, "--json"], cwd=root, timeout=4, capture_output=True,
        env=dict(HOME=str(root), PATH=str(root), TMPDIR=str(root), **env))
    matches(proc.returncode, code)
    assert not proc.stderr
    return json.loads(proc.stdout)


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    history = root / "history"
    rows = root / "rows"
    calls = root / "calls"
    frame = dict(timestamp_unix_ms=time.time_ns() // 1_000_000, monotonic_ms=23,
                 sample_age_ms=1, stale=False, truncated=False,
                 workloads=[dict(id="build"), dict(id="build/sub", memory_bytes=0)])
    record = dict(sequence=9, onset=True, dropped=0, action="observe",
                  outcome="observed", frame=frame)
    history.write_text(json.dumps(dict(schema_version=1, records=[record])))
    rows.write_text(json.dumps([service(s, s) for s in ("awake", "asleep", "waiting", "failed")]))
    unavailable(run(4))
    rejected("silent fallback", unavailable, run(0, "doctor"))
    rejected("wrong exit", matches, 0, 4)
    rcop()
    assert run(3)["sources"]["rcop"]["state"] == "fresh"
    missing(run(0, "resources")["data"]["resources"]["available_bytes"])
    groups = run(0, "workloads")["data"]["workloads"]
    missing(groups[0]["memory_bytes"])
    matches(groups[1]["memory_bytes"], 0)
    rejected("missing bytes as zero", missing, 0)
    (root / "rcop").unlink()
    sleepi()
    matches({s["state"] for s in run(3)["data"]["services"]},
            {"awake", "asleep", "waiting", "failed"})
    rcop()
    calls.write_text("")
    for _ in range(100):
        report = run(0)
        assert report["data"]["resources"]["historical"]
        assert all(not source["actions"] for source in report["sources"].values())
    logs = calls.read_text().splitlines()
    passive(logs)
    rejected("wake on status", passive, [*logs, "sleepi wake asleep"])
    rejected("daemon status", passive, [*logs, "rcop status --json"])
    print("100 reads stable, both/either/neither passed")
    frame["timestamp_unix_ms"] = 1234
    history.write_text(json.dumps(dict(schema_version=1, records=[record])))
    source = run(3, "resources")["sources"]["rcop"]
    matches(source["observed_ms"], 1234)
    matches(source["state"], "stale")
    rejected("stale as fresh", matches, "fresh", "stale")
    rejected("retimed history", matches, time.time_ns() // 1_000_000, 1234)
    status = root / "snapshot"
    snapshot = dict(OPS_MAN_RCOP_SNAPSHOT=str(status))
    status.write_text(json.dumps(dict(schema_version=1, daemon_version="0.1.0",
        governor_level="L1_ADVISORY", socket_path="omit-me",
        telemetry={"timestamp_unix_ms":time.time_ns() // 1_000_000, "memory":{"total_bytes":8000}},
        top_memory_groups=[dict(name="build",total_bytes=300)])))
    report = run(0, **snapshot)
    assert "omit-me" not in json.dumps(report)
    matches(report["data"]["resources"]["governor_level"], "L1_ADVISORY")
    missing(report["data"]["resources"]["available_bytes"])
    matches(report["data"]["workloads"][0]["memory_bytes"], 300)
    status.write_text('{"schema_version":2}')
    matches(run(3, **snapshot)["sources"]["rcop"]["state"], "unsupported")
    status.unlink()
    os.mkfifo(status)
    matches(run(3, **snapshot)["sources"]["rcop"]["state"], "malformed")
    rows.write_text('[]')
    matches(run(0, "services")["data"]["services"], [])
    down = service("index", "unreachable")
    rows.write_text(json.dumps([down]))
    result = run(4, "services")
    matches(result["data"]["services"][0]["state"], "unreachable")
    rejected("down as healthy", matches, "fresh", result["sources"]["sleepi"]["state"])
    rows.write_text(json.dumps([down, service("docs", "ready")]))
    assert len(run(3, "services")["data"]["services"]) == 2
    rows.write_text("{")
    matches(run(4, "services")["sources"]["sleepi"]["state"], "malformed")
    install("sleepi", "exit 1")
    matches(run(4, "services")["sources"]["sleepi"]["state"], "unsupported")
    (root / "sleepi").chmod(0o600)
    matches(run(4, "services")["sources"]["sleepi"]["state"], "denied")
    install("sleepi", "exec /usr/bin/head -c 1048577 /dev/zero")
    matches(run(4, "services")["sources"]["sleepi"]["state"], "oversized")
    install("sleepi", "kill -TERM $$")
    assert "resources" in run(3)["data"]
    install("sleepi", "echo $$ > pid; exec /bin/sleep 10")
    start = time.monotonic()
    report = run(3)
    elapsed = time.monotonic() - start
    assert 1.9 <= elapsed < 3.0 and "resources" in report["data"]
    matches(report["sources"]["sleepi"]["state"], "timed_out")
    no_child(int((root / "pid").read_text()))
    rejected("leaked child", no_child, os.getpid())
    sleepi()
    rows.write_text(json.dumps([service("docs", "ready")]))
    matches(run(0, "services")["sources"]["sleepi"]["state"], "fresh")
    print(f"Interrupted, timed out ({elapsed:.3f}s), reaped and recovered")
    provider_helpers()
