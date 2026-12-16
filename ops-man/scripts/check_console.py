"""Test read-only CLI and PTY parity against isolated, disposable processes."""
from contextlib import contextmanager
from pathlib import Path
import json
import os
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

from terminal import ENTER, ESC, terminal

if not __debug__:
    raise SystemExit("Assertions required")
binary = Path(sys.argv[1]).resolve(strict=True)
allow = {"rcop incidents --history --last 10 --json", "sleepi status"}
# Ensure no real collector can leak into this child process or any PTY.
for key in list(os.environ):
    if key.startswith("OPS_MAN_"):
        del os.environ[key]


def rejected(label, check, *args):
    try:
        check(*args)
    except AssertionError:
        print("REJECTED", label)
    else:
        raise AssertionError(f"Accepted {label}")


def exact(actual, expected):
    assert actual == expected, (actual, expected)


def passive(calls, expected):
    assert set(calls) == expected, calls
    assert all(calls.count(command) > 0 for command in expected)


def healthy(elapsed):
    assert elapsed < 1, elapsed


def resource(display, data):
    n = data["available_bytes"]
    assert f"{n / 2**30:.1f} GiB free / N/A" in display, display
    assert data.get("total_bytes") is None and "HISTORICAL" in display


def check_id(display, service):
    assert "ID          " + service["id"] in display, display
    assert service["reason"] in display


def cli(code, *argv, **extra):
    run = subprocess.run([binary, *argv, "--json"], cwd=root, env={**env, **extra},
                         stdin=subprocess.DEVNULL, capture_output=True, timeout=6)
    exact(run.returncode, code)
    assert not run.stderr and b"TEST_VALUE" not in run.stdout
    return json.loads(run.stdout)


def install(client, source):
    command = root / client
    command.write_text('#!/bin/sh\necho "' + client + ' $*" >>"$HOME/calls"\n' + source)
    command.chmod(0o700)


def devices(rcop, sleepi):
    for name in ("rcop", "sleepi"):
        (root / name).unlink(missing_ok=True)
    if rcop:
        install("rcop", 'exec /bin/cat "$HOME/history"\n')
    if sleepi:
        install("sleepi", 'exec /bin/cat "$HOME/services"\n')
    calls.write_text("")


def populate(stale=False):
    frame = dict(boot_id="boot-a", timestamp_unix_ms=time.time_ns()//10**6,
                 sample_age_ms=42, monotonic_ms=100, stale=stale,
                 truncated=False, available_bytes=3*2**30,
                 workloads=[dict(id="build", memory_bytes=2**30)])
    record = dict(sequence=3, onset=True, dropped=0, action="observe", outcome="ok", frame=frame)
    (root/"history").write_text(json.dumps(dict(schema_version=1, records=[record])))
    rows = [dict(id=name, state=state, reason=reason, min_awake_seconds=40,
                 can_wake=False, observed_ns=time.monotonic_ns(), freshness="live")
            for name, state, reason in [
                ("cache", "ready", "token=TEST_VALUE\x1b[31m"),
                ("indexer", "waiting", "Capacity unavailable")]]
    (root/"services").write_text(json.dumps(rows))


@contextmanager
def console(size, flags=()):
    with terminal(binary, size, fixture=None, flags=flags, **env) as tty:
        yield tty
        tty.quit()
        assert b"TEST_VALUE" not in tty.raw


def combination(size, rcop, sleepi):
    devices(rcop, sleepi)
    populate()
    outcome, code = [("unavailable", 4), ("partial", 3), ("ok", 0)][rcop+sleepi]
    report = cli(code, "status")
    exact(report["outcome"], outcome)
    with console(size) as tty:
        tty.wait("[LIVE]", "[READ-ONLY]", f"[{outcome.upper()}]", "#1")
        data = report["data"]
        if sleepi:
            row = data["services"][1]
            detail = tty.wait("SERVICES / INSPECT", "Capacity unavailable", keys=ENTER)
            check_id(detail, row)
            rejected("identity swap", check_id, detail, data["services"][0])
            tty.wait("[redacted]", keys=b"3")
        else:
            tty.wait("N/A - no provider data", keys=b"3")
            assert "services" not in data
        if rcop:
            screen = tty.wait("[2 Resources]", "HISTORICAL", keys=b"2")
            resource(screen, data["resources"])
            rejected("incorrect unit", resource, screen.replace("GiB", "MiB"), data["resources"])
            rejected("missing as zero", resource, screen.replace("N/A", "0 B"), data["resources"])
            tty.wait("[1 Overview]", keys=b"1")
            tty.wait("WORKLOADS / INSPECT", data["workloads"][0]["id"], "1.0 GiB", keys=b"w")
            event = data["events"][0]
            tty.wait(event["id"], "observe / ok", keys=b"5")
            tty.wait("EVENTS / INSPECT", event["source"], str(event["observed_ms"]), keys=ENTER)
        else:
            tty.wait("[2 Resources]", "N/A free / N/A", keys=b"2")
            assert "resources" not in data
        tty.wait("[6 Diagnostics]", "Last good", keys=b"6")
    expected = {cmd for cmd in allow if (rcop if cmd.startswith("rcop") else sleepi)}
    logs = calls.read_text().splitlines()
    passive(logs, expected)
    rejected("wake on refresh", passive, logs + ["sleepi wake cache"], expected)
    print("PASS", size, rcop, sleepi)


def staggered_events(size):
    devices(True, True)
    populate()
    install("sleepi", '/bin/sleep 0.7\nexec /bin/cat "$HOME/services"\n')
    event = "rcop:boot-a:3"
    with console(size) as tty:
        tty.wait("#1")
        tty.wait(event, keys=b"5")
        tty.wait("EVENTS / INSPECT", event, keys=ENTER)
        (root / "services").write_text((root / "services").read_text().replace("waiting", "ready"))
        tty.wait("[PREVIOUS]", "EVENTS / INSPECT", event, keys=b"r", timeout=1.5)
        tty.wait("#2", "EVENTS / INSPECT", event)
        # Select the one service change. Interim reads must retain that
        # session evidence without manufacturing another transition.
        tty.wait("EVENTS  2 / 2", keys=ESC)
        tty.wait("EVENTS / INSPECT", "waiting -> ready", keys=ESC+b"[A"+ENTER)
        tty.wait("[PREVIOUS]", "EVENTS / INSPECT", "waiting -> ready", keys=b"r")
        tty.wait("#3", "EVENTS / INSPECT", "waiting -> ready")
        tty.wait("EVENTS  2 / 2", keys=ESC)
    with console(size, ("--source", "sleepi")) as tty:
        tty.wait("#1")
        tty.wait("EVENTS  0 / 0", keys=b"5")
        interim = tty.wait("[PREVIOUS]", "EVENTS  0 / 0", keys=b"r")
        final = tty.wait("#2", "EVENTS  0 / 0")
        assert event not in interim + final
        observed = tty.wait("OBSERVED", keys=b"2")
        assert re.search(r"HISTORICAL  [0-9]+s ago", observed), observed
        diagnostics = tty.wait("SLEEPI   [Fresh]", keys=b"6")
        times = re.findall(r"Last good   ([0-9:]+Z)", diagnostics)
        assert len(times) == 2, diagnostics
        pending = tty.wait("Sleepi [PREVIOUS]", "SLEEPI   [PENDING]", keys=b"r")
        assert pending.count("Last good") == 2 and "Last good   " + times[1] in pending
        tty.wait("#3", "SLEEPI   [Fresh]")
        history = json.loads((root / "history").read_text())
        del history["records"][0]["frame"]["timestamp_unix_ms"]
        (root / "history").write_text(json.dumps(history))
        tty.wait("#4", keys=b"r")
        tty.wait("HISTORICAL  age unknown", keys=b"2")
    passive(calls.read_text().splitlines(), allow)
    print("PASS staggered event identity, session rows and filtering", size)


def reconnect(size):
    devices(True, True)
    populate(stale=True)
    assert cli(3, "status")["sources"]["rcop"]["state"] == "stale"
    with console(size) as tty:
        tty.wait("#1", "[STALE]", "indexer")
        tty.wait("SERVICES / INSPECT", "indexer", keys=ENTER)
        install("rcop", 'exec /bin/sleep 10\n')
        start = time.monotonic()
        tty.wait("Collecting", "indexer", "[PREVIOUS]", keys=b"r")
        tty.wait("[4 Workloads]", "build", keys=b"4")
        tty.wait("[3 Services]", "indexer", keys=b"3")
        healthy(time.monotonic()-start)
        tty.wait("#2", "[TIMEDOUT]", "indexer")
        rejected("blocking on hung provider", healthy, time.monotonic()-start)
        tty.wait("ops-man", "TimedOut", keys=b"5")
        tty.wait("[6 Diagnostics]", "Last good", keys=b"6")
        tty.wait("[3 Services]", "> indexer", keys=b"3"+ESC+b"[B")
        install("rcop", 'exec /bin/cat "$HOME/history"\n')
        populate()
        tty.wait("#3", "[OK]", "> indexer", timeout=8)
        (root/"services").write_text("[]")
        tty.wait("indexer left this list", keys=b"r")
    passive(calls.read_text().splitlines(), allow)


with TemporaryDirectory() as folder:
    root = Path(folder)
    calls = root / "calls"
    env = dict(HOME=folder, TMPDIR=folder, PATH=folder)
    for case, code in [("demo", 0), ("partial", 3), ("none", 4)]:
        events = cli(code, "events", "--fixture", case)
        if code != 4:
            row = events["data"]["events"][0]
            exact(cli(code, "events", "--fixture", case, "--id", row["id"])["data"]["events"], [row])
    cli(2, "events", "--samples", "121")
    cli(2, "events", "--samples", "0")
    cli(2, "status", "--samples", "2")
    devices(True, True)
    populate()
    # Produce one real service transition across samples, independent of any TUI.
    first = (root / "services").read_text()
    (root / "ready").write_text(first.replace('"waiting"', '"ready"'))
    install("sleepi", 'if [ -f "$HOME/seen" ]; then exec /bin/cat "$HOME/ready"; fi\n'
                      ': >"$HOME/seen"\nexec /bin/cat "$HOME/services"\n')
    changes = cli(0, "events", "--samples", "2")["data"]["events"]
    assert changes[0]["source"] == "ops-man" and changes[0]["kind"] == "session"
    assert changes[0]["entity"] == "indexer" and "waiting -> ready" in changes[0]["reason"]
    assert changes[1]["source"] == "rcop" and changes[1]["boot_id"] == "boot-a"
    for dimensions in [(80, 24), (120, 40)]:
        for rc in [False, True]:
            for sl in [False, True]:
                combination(dimensions, rc, sl)
        staggered_events(dimensions)
        reconnect(dimensions)
    print("PASS events, transitions, recovery and no unexpected provider commands")
