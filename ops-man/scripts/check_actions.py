"""CLI and PTY action contract. PATH contains only disposable simulators."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from tempfile import TemporaryDirectory
from jsonschema import Draft202012Validator
from terminal import terminal, ENTER, ESC

if not __debug__:
    raise SystemExit("Assertions required")
binary = Path(sys.argv[1]).resolve(strict=True)
validator = Draft202012Validator(json.loads((Path(__file__).resolve().parents[1] /
                                            "docs/schema-v1.json").read_text()))
provider = r'''
import json, os, sys, time
from pathlib import Path
root = Path(os.environ["HOME"])
with (root / "trace").open("a") as log:
    print(" ".join(sys.argv[1:]), file=log)
case = (root / "case").read_text()
if sys.argv[1:] != ["status"]:
    (root / "written").touch()
    if case in ("lost", "native-lost"):
        time.sleep(5)
    if case in ("denied", "native-denied"):
        print("PRIVATE OUTPUT", file=sys.stderr)
        sys.exit(1)
    sys.exit(0)
count = (root / "trace").read_text().splitlines().count("status")
if (root / "written").exists():
    state = {"cancel":"asleep", "native-cancel":"asleep", "queued":"waiting", "accepted":"asleep",
             "failed":"failed", "starting":"starting"}.get(case, "ready")
elif case == "hidden":
    state = "starting"
elif case == "running" or (case == "ended" and count > 1):
    state = "ready"
elif case in ("cancel", "ended", "generation", "identity", "expired", "nogeneration",
              "native-cancel", "native-no-wait"):
    state = "waiting"
else:
    state = "asleep"
row = dict(id="alpha", state=state, reason="waiting for capacity",
           can_wake=case!="disabled" and not (case=="revoked" and count>1),
           can_cancel=case in ("cancel", "ended", "running", "generation", "identity",
                               "expired", "nogeneration", "native-no-wait"),
           min_awake_seconds=10, freshness="live",
           observed_ns=time.monotonic_ns()-(35_000_000_000 if case=="stale" else 0),
           daemon_instance=("other" if case=="identity" and count>1 else
                            "changed" if case=="changed" and count>1 else "first"),
           generation=2 if case=="generation" and count>1 else 1,
           wait_id="wait-other" if case=="identity" and count>1 else "wait-alpha")
if case.startswith("native-") and (case != "native-changed" or count == 1):
    row["operator_binding"] = {
        "native-unsupported": 2, "native-string": "1", "native-null": None,
    }.get(case, 1)
if case == "native-cancel":
    row["pending_wait"] = dict(identity="native-wait", generation=18446744073709551615,
                               cancellation_eligible=True, reason="pressure",
                               expires_ns=time.monotonic_ns()+60_000_000_000)
if case == "native-bad-instance":
    row["daemon_instance"] = "--bad"
if case == "native-future":
    row["observed_ns"] += 60_000_000_000
if case=="missing":
    row.pop("daemon_instance")
if case=="nogeneration":
    row.pop("generation")
if case=="expired":
    row["decision_expires_ns"] = 1 if count>1 else time.monotonic_ns()+60_000_000_000
b = dict(row, id="beta")
rows = [row, b] if count%2 else [b, row]
if case=="duplicate":
    rows.append(row)
if case=="absent" or (case=="vanished" and count>1):
    rows=[b]
print(json.dumps(rows))
'''


def prepare(name):
    (root / "case").write_text(name)
    (root / "trace").write_text("")
    (root / "rcop-trace").write_text("")
    (root / "written").unlink(missing_ok=True)


def inspect(expected, trace=None):
    if trace is None:
        trace = (root / "trace").read_text().splitlines()
    assert [x for x in trace if x != "status"] == expected, trace
    return trace


def run(*args, code=0):
    p = subprocess.run([binary, *args, "--json"], env=env, cwd=root,
                       timeout=8, capture_output=True)
    assert p.returncode == code and not p.stderr, p
    assert b"PRIVATE" not in p.stdout
    report = json.loads(p.stdout)
    validator.validate(report)
    return report


def cli():
    args = ["--id", "alpha", "--controls", "--confirm"]
    prepare("ready")
    info = run("capabilities")
    assert info["sources"]["sleepi"]["actions"] == ["wake"]
    assert run("wake", *args[:-1])["data"]["result"] == "preview"
    run("wake", "--id", "alpha", "--confirm", code=5)
    run("wake", "--controls", "--confirm", code=2)
    run("wake", *args, "--fixture", "demo", code=5)
    inspect([])
    for case in ("stale", "disabled", "revoked", "absent", "duplicate",
                 "changed", "vanished", "missing", "hidden", "running", "ended",
                 "generation", "identity", "expired", "nogeneration"):
        prepare(case)
        verb = "cancel" if case in (
            "hidden", "running", "ended", "stale", "generation", "identity",
            "expired", "nogeneration") else "wake"
        report = run(verb, *args, code=5)
        assert report["outcome"] == "refused" and report["data"]["result"] == "rejected"
        inspect([])
    for case, result in [("cancel", "accepted"), ("denied", "unknown"), ("lost", "unknown"),
                         ("ready", "ready"), ("starting", "starting"), ("accepted", "accepted"),
                         ("queued", "queued"), ("failed", "failed")]:
        prepare(case)
        verb = "cancel" if case == "cancel" else "wake"
        report = run(verb, *args, code=5 if result in ("failed", "unknown") else 0)
        assert report["data"]["result"] == result and report["data"]["id"] == "alpha", report
        assert inspect([verb + " alpha"]) == ["status", "status", verb + " alpha", "status"]
        if result == "unknown":
            assert report["outcome"] == "indeterminate"
    for case in ("native-changed", "native-unsupported", "native-string",
                 "native-null", "native-bad-instance", "native-future", "native-no-wait"):
        prepare(case)
        verb = "cancel" if case == "native-no-wait" else "wake"
        report = run(verb, *args, code=5)
        assert report["outcome"] == "refused" and report["data"]["dispatched"] is False
        inspect([])
    for case in ("native-ready", "native-cancel", "native-denied", "native-lost"):
        prepare(case)
        verb = "cancel" if case == "native-cancel" else "wake"
        suffix = " --wait-identity native-wait --wait-generation 18446744073709551615" if verb == "cancel" else ""
        expected = verb + " alpha --daemon-instance first" + suffix
        failed = case in ("native-denied", "native-lost")
        report = run(verb, *args, code=5 if failed else 0)
        assert report["outcome"] == ("indeterminate" if failed else "ok")
        assert report["data"]["operator_binding"] == 1
        assert inspect([expected]) == ["status", "status", expected, "status"]
    prepare("lost")
    with subprocess.Popen([binary, "wake", *args, "--json"], env=env, cwd=root,
                          stdout=subprocess.PIPE) as first:
        deadline = time.monotonic() + 3
        while not (root / "written").exists():
            assert time.monotonic() < deadline
            time.sleep(0.01)
        assert run("wake", *args, code=5)["outcome"] == "refused"
        out, _ = first.communicate(timeout=6)
        assert first.returncode == 5 and json.loads(out)["outcome"] == "indeterminate"
    inspect(["wake alpha"])
    print("PASS CLI previews, refusal, revalidation, timeout reconciliation and one dispatch")


def journeys(size):
    for case, key, verb, result in [("ready", b"w", "wake", "ready"),
                                     ("cancel", b"c", "cancel", "accepted"),
                                     ("native-ready", b"w", "wake", "ready"),
                                     ("native-cancel", b"c", "cancel", "accepted")]:
        prepare(case)
        with terminal(binary, size, None, ("--controls",), **env) as t:
            t.wait("[CONTROLS]", "Sleepi [FRESH]", "#1")
            t.wait("SERVICES / INSPECT", "alpha", keys=b"3"+ENTER)
            t.wait("CONFIRM / SLEEPI", "local", "alpha", verb, keys=key)
            t.wait("Confirmation canceled", keys=ESC)
            t.wait("CONFIRM / SLEEPI", keys=key)
            t.wait("WORKLOADS", keys=b"4y")
            inspect([])
            t.wait("SERVICES / INSPECT", keys=b"3"+ENTER)
            t.wait("CONFIRM / SLEEPI", "alpha", keys=key)
            t.wait("#2", "alpha", "INSPECT", keys=b"ry")
            inspect([])
            t.wait("CONFIRM / SLEEPI", "alpha", keys=key)
            t.wait("Last action", verb, result, keys=b"yyy"+key+b"y")
            t.quit()
        bound = " --daemon-instance first" if case.startswith("native-") else ""
        if case == "native-cancel":
            bound += " --wait-identity native-wait --wait-generation 18446744073709551615"
        inspect([verb+" alpha"+bound])
    prepare("vanished")
    with terminal(binary, size, None, ("--controls",), **env) as t:
        t.wait("#1", "Sleepi [FRESH]")
        t.wait("CONFIRM / SLEEPI", "alpha", keys=b"3"+ENTER+b"w")
        t.wait("Selection cleared", keys=b"r")
        t.send(b"y")
        t.quit()
    inspect([])
    print("PASS PTY", size)


with TemporaryDirectory() as folder:
    root = Path(folder)
    env = dict(HOME=folder, PATH=folder, TMPDIR=folder, TMP=folder, TEMP=folder)
    os.environ.pop("OPS_MAN_RCOP_SNAPSHOT", None)
    rcop = r'''
import json, os, sys, time
from pathlib import Path
root = Path(os.environ["HOME"])
with (root / "rcop-trace").open("a") as log:
    print(" ".join(sys.argv[1:]), file=log)
if sys.argv[1:] != ["incidents", "--history", "--last", "10", "--json"]:
    sys.exit(2)
frame = dict(timestamp_unix_ms=time.time_ns()//1_000_000, sample_age_ms=1,
             stale=False, truncated=False)
print(json.dumps(dict(schema_version=1, records=[dict(
    sequence=1, onset=True, dropped=0, action="observe", outcome="observed", frame=frame)])))
'''
    for name, body in [("sleepi", provider), ("rcop", rcop)]:
        exe = root / name
        exe.write_text(f"#!{sys.executable} -I\n" + body)
        exe.chmod(0o700)
    cli()
    for size in [(80, 24), (120, 40)]:
        journeys(size)
    prepare("generation")
    both = run("status")
    assert both["sources"]["rcop"]["state"] == "fresh"
    assert both["sources"]["sleepi"]["state"] == "fresh"
    rcop_trace = (root / "rcop-trace").read_text()
    assert "incidents --history --last 10 --json" in rcop_trace
    assert "status" not in rcop_trace and "lease" not in rcop_trace
    prepare("generation")
    refused = run("cancel", "--id", "alpha", "--controls", "--confirm", code=5)
    assert refused["outcome"] == "refused" and refused["data"]["dispatched"] is False
    generation_trace = (root / "trace").read_text()
    assert "cancel" not in generation_trace

    def dispatched(trace):
        assert "cancel alpha" in trace

    try:
        dispatched(generation_trace)
    except AssertionError:
        print("REJECTED generation-changed cancel")
    else:
        raise AssertionError("missed generation control")
    for expected, bad in [([], ["wake alpha"]), (["wake alpha"], ["wake beta"]),
                          (["wake alpha"], ["wake alpha"]*2),
                          (["cancel alpha"], ["cancel alpha", "stop beta"]),
                          (["wake alpha"], ["wake alpha", "lease acquire"]),
                          ([], ["cancel alpha"])]:
        try:
            inspect(expected, bad)
        except AssertionError:
            print("REJECTED", bad)
        else:
            raise AssertionError("missed unsafe trace")
