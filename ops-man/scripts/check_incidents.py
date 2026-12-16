"""End-to-end incident checks with disposable sources and offline PTYs."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from terminal import ENTER, ESC, terminal

if not __debug__:
    raise RuntimeError("Assertions required")
BIN = Path(sys.argv[1]).resolve(strict=True)
CANARY = "CANARY_SECRET_4892"


def reject(label, check, *args, **kwargs):
    try:
        check(*args, **kwargs)
    except AssertionError:
        print("REJECTED", label)
    else:
        raise AssertionError("Control accepted: " + label)


def run(*args, code=0):
    proc = subprocess.run([BIN, "events", *args, "--json"], env=env,
                          cwd=root, timeout=4, capture_output=True)
    assert proc.returncode == code and not proc.stderr, proc
    report = json.loads(proc.stdout)
    assert report["schema_version"] == 1 and report["command"] == "events"
    if code == 2:
        assert report["errors"] and report["outcome"] == "invalid"
    return report, proc.stdout


def journal():
    def record(boot, seq, time, action="observe"):
        return dict(sequence=seq, onset=True, dropped=0, action=action, outcome="ok",
                    frame=dict(boot_id=boot, timestamp_unix_ms=time, monotonic_ms=12,
                               sample_age_ms=0, stale=False, truncated=False))

    base = record("boot-b", 4, 110)
    records = [base, base, record("boot-b", 4, 111), record("boot-b", 2, 112),
               record("boot-a", 4, None), record("boot-a", 3, 2**60),
               record(None, 1, 106), record(None, 1, 106)]
    records[4]["dropped"] = 2
    records[5]["outcome"] = CANARY + "\x1b[5m"
    records[5]["action"] = "token=" + CANARY
    (root / "journal").write_text(json.dumps(dict(schema_version=1, records=records)))
    provider = root / "rcop"
    provider.write_text('#!/bin/sh\nexec /bin/cat journal\n')
    provider.chmod(0o700)

    def identities(events):
        assert [v["boot_id"] for v in events] == ["boot-b"]*3 + ["boot-a"]*2 + [None]*2
        assert all(v["host"] == "local" and v["source"] == "rcop" for v in events)
        assert all("id_conflict" in v["flags"] for v in events[:2])
        assert all("unknown_boot" in v["flags"] for v in events[-2:])

    report, _ = run(code=3)
    assert report["data"]["sleepi_history"] == "unsupported"
    events = report["data"]["events"]
    identities(events)
    reject("cross-boot merge", identities, list({r["sequence"]:r for r in events}.values()))
    assert "gap" in events[2]["flags"] and "clock_skew" in events[2]["flags"]
    assert events[3]["observed_ms"] is None and events[3]["order_uncertain"]
    assert set(events[3]["flags"]) == {"missing_clock", "gap", "boot_change"}
    assert "clock_skew" in events[4]["flags"]
    assert len(run("--limit", "2", code=3)[0]["data"]["events"]) == 2
    assert len(run("--since-ms", "110", "--until-ms", "111", code=3)[0]["data"]["events"]) == 2
    for args in [("--limit", "0"), ("--limit", "1129"), ("--since-ms", "2", "--until-ms", "1")]:
        run(*args, code=2)
    print("PASS deduplication, conflicts, uncertainty, gaps and bounds")


def conflicts():
    # The pair is distinct before export. Redaction leaves only the
    # occurrence to distinguish it when selecting the next row.
    journal_path = root / "journal"
    original = journal_path.read_bytes()
    trace = root / "conflicts.json"
    for boot in ("boot-a", None):
        rows = [dict(sequence=seq, onset=False, dropped=0, action=action, outcome="ok",
                     frame=dict(boot_id=boot, timestamp_unix_ms=1000, monotonic_ms=1,
                                sample_age_ms=1, stale=True, truncated=False))
                for seq, action in [(7, "custom-A"), (7, "custom-B"), (6, "L1")]]
        journal_path.write_text(json.dumps(dict(schema_version=1, records=rows)))
        report, raw = run("--export", code=3)
        assert b"custom-" not in raw
        trace.write_bytes(raw)
        events = report["data"]["events"]
        assert run("--replay", str(trace), code=3)[0] == report
        for size in [(80, 24), (120, 40)]:
            with terminal(BIN, size, fixture=None, flags=("--replay", str(trace)), **env) as tty:
                tty.wait("> " + events[0]["id"])
                tty.wait("> " + events[2]["id"], keys=b"\x1b[B\x1b[B")
                tty.quit()
        assert [r.get("occurrence") for r in events] == [1, 2, None]
        assert dict(events[0], occurrence=2) == events[1]
        # A query may legitimately retain only the second occurrence.
        reduced = json.loads(raw)
        reduced["data"]["events"] = [events[1]]
        trace.write_text(json.dumps(reduced))
        assert run("--replay", str(trace), code=3)[0] == reduced
        for bad in (1, 0, None):
            forged = json.loads(raw)
            forged["data"]["events"][1]["occurrence"] = bad
            trace.write_text(json.dumps(forged))
            run("--replay", str(trace), code=2)
        forged = json.loads(raw)
        forged["data"]["events"].append(events[2])
        trace.write_text(json.dumps(forged))
        run("--replay", str(trace), code=2)
    journal_path.write_bytes(original)
    trace.unlink()
    print("PASS conflict navigation across known and missing boots, rejected ambiguous captures")


def traces():
    def coincidence(rows):
        assert len(rows) == 2 and all(r["relation"] == "coincident" for r in rows)
        assert all(r["order_uncertain"] and "evidence_id" not in r for r in rows)

    for name in ("incident", "coincidence"):
        report, raw = run("--fixture", name)
        assert run("--fixture", name)[1] == raw and report["mode"] == "replay"
        rows = report["data"]["events"]
        if name == "incident":
            assert [r["id"] for r in rows] == ["recovery", "restart", "deferred", "pressure"]
            assert rows[1]["flags"] == ["gap"]
            assert all(r["relation"] == "shared_id" and r["evidence_id"] == "request-42"
                       for r in rows[2:])
            assert run("--fixture", name, "--source", "sleepi", "--entity", "indexer",
                       "--until-ms", "1699999990000")[0]["data"]["events"] == [rows[2]]
        else:
            coincidence(rows)
            reject("timestamp-only causation", coincidence,
                   [dict(rows[0], relation="caused_by"), rows[1]])
    print("PASS deterministic conflict and coincidence traces")


def private(raw):
    assert CANARY.encode() not in raw and b"\\u001b" not in raw
    assert len(raw) <= 1_048_576


def unwritten(before):
    assert snapshot() == before


def snapshot():
    return {p.name: (p.stat().st_mtime_ns, p.read_bytes()) for p in root.iterdir()}


def no_calls():
    assert not (root / "calls").exists()


def roundtrip():
    before = snapshot()
    report, raw = run("--export", code=3)
    private(raw)
    reject("secret canary", private, raw + CANARY.encode())
    reject("excess bytes", private, b"x"*1_048_577)
    unwritten(before)
    (root / "rcop").unlink()
    trace = root / "review.json"
    trace.write_bytes(raw)
    reject("unrequested write", unwritten, before)
    assert run("--replay", str(trace), code=3)[0] == report

    for provider in ("sleepi", "rcop"):
        trap = root / provider
        trap.write_text('#!/bin/sh\necho invoked >> "$HOME/calls"\nexit 99\n')
        trap.chmod(0o700)
    (root / "calls").touch()
    reject("live invocation", no_calls)
    (root / "calls").unlink()
    assert run("--replay", str(trace), code=3)[0] == report
    forged = json.loads(raw)
    forged["data"]["events"][0]["unexpected"] = CANARY
    forged["data"]["events"][0]["reason"] = CANARY + "\x1b[2J"
    forged["sources"]["sleepi"]["actions"] = ["wake"]
    trace.write_text(json.dumps(forged))
    clean, echoed = run("--replay", str(trace), code=3)
    private(echoed)
    assert not clean["sources"]["sleepi"]["actions"]
    for bad in [
            b"broken", b" " * 1_048_577,
            json.dumps(dict(report, schema_version=2)).encode(),
            json.dumps(dict(report, data=dict(report["data"], incident_version=7))).encode(),
            json.dumps(dict(report, data=dict(report["data"], events=[{}]))).encode(),
            json.dumps(dict(report, data=dict(report["data"],
                       events=report["data"]["events"][:1]*1129))).encode(),
    ]:
        trace.write_bytes(bad)
        error, _ = run("--replay", str(trace), code=2)
        assert error["mode"] == "replay"
    trace.unlink()
    os.mkfifo(trace)
    run("--replay", str(trace), code=2)
    trace.unlink()
    run("--replay", str(trace), code=2)
    run("--replay", str(trace), "--fixture", "incident", code=2)
    run("--replay", str(trace), "--export", code=2)
    no_calls()
    print("PASS private bounded export, no writes, absent and trapped sources, malformed input")


def parity(screen, row):
    assert "ID          " + row["id"] in screen
    assert "source       " + row["source"] in screen
    assert "boot_id      " + row["boot_id"] in screen
    assert "Evidence    " + row["relation"] in screen
    assert str(row["observed_ms"]) in screen and "[READ-ONLY]" in screen and "[REPLAY]" in screen
    if row["order_uncertain"]:
        assert "UNCERTAIN" in screen
    if row["flags"]:
        assert ", ".join(row["flags"]) in screen


def journeys():
    for name in ("incident", "coincidence"):
        original, _ = run("--fixture", name)
        export, raw = run("--fixture", name, "--export")
        trace = root / "review.json"
        trace.write_bytes(raw)
        replay, _ = run("--replay", str(trace))
        rows = original["data"]["events"]
        assert rows == export["data"]["events"] == replay["data"]["events"]
        before = snapshot()
        for size in [(80, 24), (120, 40)]:
            for fixture, flags in [(name, ()), (None, ("--replay", str(trace)))]:
                with terminal(BIN, size, fixture=fixture, flags=flags, **env) as tty:
                    tty.wait("[5 Events]", rows[0]["id"], "[REPLAY]", keys=b"5")
                    tty.wait("No matches", keys=b"/zzz")
                    tty.wait(rows[0]["id"], keys=ESC)
                    for i, row in enumerate(rows):
                        tty.wait("> " + row["id"], keys=b"\x1b[B" if i else b"")
                        screen = tty.wait("EVENTS / INSPECT", "observed_ms", str(row["observed_ms"]), keys=ENTER)
                        parity(screen, row)
                        if i == 0:
                            reject("swapped ID", parity, screen, rows[1])
                        if row["id"] == "restart":
                            reject("hidden gap", parity, screen.replace("gap", ""), row)
                        # Wide inspectors keep SOURCE ORDER visible. Require
                        # list focus before sending an arrow after Esc.
                        if i == 0 and size == (120, 40):
                            reject("missing Esc", tty.wait, "> EVENTS  ", "SOURCE ORDER",
                                   timeout=0.1)
                        tty.wait("> EVENTS  ", "SOURCE ORDER", keys=ESC)
                    tty.wait("SORTED", "> " + rows[-1]["id"], keys=b"s")
                    tty.wait("#2", "> " + rows[-1]["id"], keys=b"r")
                    tty.quit()
        unwritten(before)
        no_calls()
    print("PASS CLI and PTY evidence, filtering, identity and replay, both terminal sizes")


with TemporaryDirectory() as scratch:
    root = Path(scratch)
    env = dict(PATH=scratch, HOME=scratch, TMPDIR=scratch)
    journal()
    conflicts()
    traces()
    roundtrip()
    journeys()
