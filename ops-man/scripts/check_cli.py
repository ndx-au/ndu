"""Run against the executable from a provider-free working directory."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from jsonschema import Draft202012Validator, ValidationError
import check_p08

if not __debug__:
    raise RuntimeError("Run without Python optimization so assertions are active")
ROOT = Path(__file__).resolve().parents[1]
BIN = Path(sys.argv[1]).resolve(strict=True)
SCHEMA = json.loads((ROOT / "docs/schema-v1.json").read_text())
Draft202012Validator.check_schema(SCHEMA)
validator = Draft202012Validator(SCHEMA)


def decode(raw):
    value = json.loads(raw)
    validator.validate(value)
    return value


def run(*args, code=0):
    result = subprocess.run(
        [BIN, *args, "--json"], cwd=scratch, timeout=6, capture_output=True,
        stdin=subprocess.DEVNULL, env={"PATH": scratch, "HOME": scratch, "TMPDIR": scratch}
    )
    assert result.returncode == code, (args, result)
    assert not result.stderr, (args, result.stderr)
    return decode(result.stdout), result.stdout


def rejects(name, error, oracle, *args):
    try:
        oracle(*args)
    except error:
        print("Rejected", name)
    else:
        raise AssertionError(f"Missed control: {name}")


def no_demo(value):
    assert value["mode"] == "live"
    assert not value["data"]
    assert all(s["state"] != "fresh" for s in value["sources"].values())


def frozen(first, second):
    assert first == second


def source(value, key, state):
    assert value["sources"][key]["state"] == state, value


for sample in (ROOT / "docs/examples").glob("*.json"):
    decode(sample.read_bytes())

with tempfile.TemporaryDirectory() as scratch:
    no_demo(run("status", code=4)[0])
    for command in ("services", "workloads", "events"):
        for mode in ((), ("--fixture", "none")):
            for selection in ((), ("--id", "missing")):
                missing = run(command, *mode, *selection, code=4)[0]
                assert command not in missing["data"]
        empty = run(command, "--fixture", "demo", "--id", "missing")[0]
        assert empty["data"][command] == []
    for command in ("doctor", "capabilities", "help", "version"):
        run(command)
    for args in (("unknown",), ("status", "--fixture", "bad"), ("--now-ms", "1")):
        assert run(*args, code=2)[0]["errors"]
    demo, raw = run("status", "--fixture", "demo")
    assert demo["mode"] == "replay"
    assert demo["data"]["invocations"] == ["fixture:rcop:read", "fixture:sleepi:read"]
    frozen(raw, run("status", "--fixture", "demo")[1])
    stale, changed = run("status", "--fixture", "demo", "--now-ms", "1700000030000", code=3)
    source(stale, "rcop", "stale")
    assert stale["sources"]["sleepi"]["observed_ms"] == 1700000000000
    rows = run("services", "--fixture", "demo", "--id", "indexer")[0]["data"]["services"]
    assert [row["id"] for row in rows] == ["indexer"]
    run("status", "--fixture", "none", code=4)
    run("status", "--fixture", "partial", code=3)
    for key, other in (("rcop", "sleepi"), ("sleepi", "rcop")):
        for case in ("denied", "unavailable", "unsupported", "stale", "skew", "timeout",
                     "delay", "malformed", "oversized", "additive", "major"):
            expected = {"skew": "clock_skew", "timeout": "timed_out", "major": "unsupported",
                        "delay": "fresh", "additive": "fresh"}.get(case, case)
            start = time.monotonic()
            report, _ = run("status", "--fixture", f"{key}-{case}", code=0 if expected == "fresh" else 3)
            elapsed = time.monotonic() - start
            if case in ("timeout", "delay"):
                assert elapsed >= (0.1 if case == "timeout" else 0.05)
            source(report, key, expected)
            source(report, other, "fresh")
            healthy = "services" if other == "sleepi" else "resources"
            assert report["data"][healthy] == demo["data"][healthy]
            if case == "oversized":
                assert ("resources" if key == "rcop" else "services") not in report["data"]
    assert not list(Path(scratch).iterdir())
    rejects("mixed stdout", json.JSONDecodeError, decode, b"log\n" + raw)
    rejects("major 2", ValidationError, decode, json.dumps(dict(demo, schema_version=2)))
    rejects("missing host", ValidationError, decode, json.dumps({k: v for k, v in demo.items() if k != "host"}))
    rejects("silent demo fallback", AssertionError, no_demo, demo)
    rejects("drifting collection clock", AssertionError, frozen, raw, changed)
    rejects("oversized response accepted", AssertionError, source, demo, "rcop", "oversized")
    check_p08.check(run, rejects)
    print("CLI contract passed")
