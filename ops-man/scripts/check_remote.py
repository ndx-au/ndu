"""Exercise normal CLI and PTY paths with an isolated recording transport."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

from terminal import ENTER, terminal

if not __debug__:
    raise SystemExit("Assertions required")


def rejects(label, test, *args):
    try:
        test(*args)
    except AssertionError:
        print("REJECTED", label)
    else:
        raise AssertionError("Missed " + label)


def calls(log, expected):
    assert len(log) == len(expected)
    for argv, (alias, command) in zip(log, expected):
        assert argv[-5:] == ["--", alias, "ops-man", command, "--json"], argv
        assert "-T" in argv and "-oBatchMode=yes" in argv
        assert "-oStrictHostKeyChecking=yes" in argv


def distinct(rows):
    assert len({(row["host"], row["id"]) for row in rows}) == 2


def clocks(rows):
    assert all(r["clock_uncertain"] for r in rows)


def frame(screen, host, state):
    assert " " + host + " " in screen and ("State       " + state) in screen


def fast(elapsed):
    assert elapsed < 1.0, elapsed


def cli(binary, env, code, *args):
    response = subprocess.run([binary, *args, "--json"], stdin=subprocess.DEVNULL,
                              capture_output=True, env=env, timeout=7)
    assert response.returncode == code and not response.stderr, response
    return json.loads(response.stdout)


def journey(binary, env, size, offline, online):
    with terminal(binary, size, fixture=None, flags=("--host","east","--host","west"), **env) as tty:
        tty.wait("east", "Clock uncertain", "[READ-ONLY]", "[3 Services]", "cache", keys=b"3")
        a = tty.wait("SERVICES / INSPECT", "State       asleep", keys=b"/asleep"+ENTER+ENTER)
        frame(a, "east", "asleep")
        rejects("state swap", frame, a, "west", "ready")
        tty.wait("west", "[1 Overview]", keys=b"]")
        tty.wait("cache", "[READY]", keys=b"3")
        b = tty.wait("SERVICES / INSPECT", "State       ready", keys=ENTER)
        frame(b, "west", "ready")
        tty.wait("READ-ONLY", keys=b"w")
        offline()
        tty.wait("east", "SSH [UNAVAILABLE]", keys=b"[r")
        tty.wait("west", "State       ready", keys=b"]")
        online()
        tty.wait("local", "[1 Overview]", keys=b"]")
        tty.wait("east", "[ASLEEP]", keys=b"]r")
        tty.wait("west", "State       ready", keys=b"]")
        tty.quit()
    print("PASS independent navigation and recovery", size)


def long_aliases(binary, env, size, aliases):
    flags = ("--host", aliases[0], "--host", aliases[1])
    with terminal(binary, size, fixture=None, flags=flags, **env) as tty:
        for host, keys in zip(aliases, (b"3", b"]3")):
            tty.wait(host, "[3 Services]", "cache", keys=keys)
            tty.wait(host, "/ cache_", keys=b"/cache")
            screen = tty.wait(host, "Filter / cache", keys=ENTER)
            assert aliases[1 - aliases.index(host)] not in screen
            tty.wait(host, "SERVICES / INSPECT", keys=ENTER)
            tty.wait(host, "HELP / Services", keys=b"?")
            tty.wait(host, "SERVICES / INSPECT", keys=b"\x1b")
        tty.quit()
    print("PASS long target labels", size)


def recording(root, binary):
    from jsonschema import Draft202012Validator
    schema = Path(__file__).resolve().parents[1] / "docs/schema-v1.json"
    validator = Draft202012Validator(json.loads(schema.read_text()))
    env = dict(PATH=str(root), HOME=str(root), TMPDIR=str(root), TMP=str(root), TEMP=str(root))
    log = root / "calls"
    log.touch()
    remote = root / "ssh"
    remote.write_text(f"#!{sys.executable} -I\n" + """
import json, os, sys, time
from pathlib import Path
root = Path.home()
with (root / 'calls').open('a') as stream:
    print(json.dumps(sys.argv[1:]), file=stream)
host, _, command, _ = sys.argv[-4:]
if host == "down" or host=="east" and (root / "down").exists(): sys.exit(255)
if host == "slow": time.sleep(30)
if host == "bad": print("log"); sys.exit(0)
if host == "huge": print("x"*1100000); sys.exit(0)
out = json.loads((root / host).read_text())
out["command"] = command
print(json.dumps(out))
sys.exit({"ok":0, "partial":3, "unavailable":4}[out["outcome"]])
""")
    remote.chmod(0o700)
    demo = cli(binary, env, 0, "status", "--fixture", "demo")
    demo["mode"] = "live"
    demo["future"] = 1
    demo["sources"]["sleepi"]["actions"] = ["wake"]
    for host, state in (("east","asleep"),("west","ready")):
        demo["data"]["services"][0]["state"] = state
        (root / host).write_text(json.dumps(demo))
    for host, update in [
        ("skew", {"schema_version":2}), ("foreign",{"host":"other"}),
        ("replay",{"mode":"replay"}), ("invalid",{"data":{"services":[None]}}),
        ("partial",{"outcome":"partial"}), ("none",{"outcome":"unavailable"}),
    ]:
        (root / host).write_text(json.dumps({**demo, **update}))
    cli(binary, env, 0, "doctor")
    for alias in ("-bad", "a b", "host;echo", "a/b", "local", "x"*64, "x@y"):
        cli(binary, env, 2, "status", "--host", alias)
    for args in (("wake", "--controls", "--id","cache", "--confirm"),
                 ("cancel","--id","cache"), ("tui","--controls"),
                 ("status","--fixture","demo"), ("events","--export"),
                 ("status","--host","west"), ("events","--replay","somefile")):
        cli(binary, env, 2, *args, "--host", "east")
    assert not log.read_bytes()
    expected = []

    def read(host, cmd="status", code=0, *args):
        expected.append((host,cmd))
        report = cli(binary, env, code, cmd, "--host", host, *args)
        validator.validate(report)
        assert report["host"] == host and report["command"] == cmd
        return report

    for command in ("status", "resources"):
        good = read("east", command)
        assert good["data"]["resources"] == demo["data"]["resources"]
        for bad in (123, None, []):
            malformed = {**demo, "data": {"resources": bad}}
            assert not validator.is_valid(malformed)
            (root / "malformed").write_text(json.dumps(malformed))
            result = read("malformed", command, 4)
            assert result["errors"][0]["code"] == result["sources"]["ssh"]["state"] == "malformed"
            assert "resources" not in result["data"]
    print("PASS schema validation for remote resources")
    reports = [read(host) for host in ("east","west")]
    services = [r["data"]["services"][0] for r in reports]
    assert [s["state"] for s in services] == ["asleep","ready"]
    assert not any(s["can_wake"] for s in services)
    events = [r["data"]["events"][0] for r in reports]
    for rows in [services,events]:
        distinct(rows)
        rejects("unscoped join", distinct, [{**r, "host": "local"} for r in rows])
    clocks(events)
    rejects("clock ordering", clocks, [dict(events[0], clock_uncertain=False)])
    assert read("east","capabilities")["data"]["action_commands"] == []
    assert read("east","services",0,"--id","cache")["data"]["services"] == services[:1]
    assert len(read("west","events",0,"--source","sleepi")["data"]["events"]) == 1
    for code,host in [(3,"partial"),(4,"none")]:
        read(host,"status",code)
    for host, fault in [("bad","malformed"), ("foreign","malformed"), ("huge","oversized"),
                        ("skew","unsupported"), ("invalid","malformed"), ("replay","malformed"),
                        ("down","unavailable"), ("slow","timed_out")]:
        result = read(host, "status", 4)
        assert result["errors"][0]["code"] == result["sources"]["ssh"]["state"] == fault
    history = [json.loads(line) for line in log.read_text().splitlines()]
    calls(history, expected)
    rejects("retry", calls, history+[history[0]], expected)
    for label, argv in [("discovery", ["ssh","-G","east"]),("write",["--","east","ops-man","wake","--json"])]:
        rejects(label, calls, [argv, *history[1:]], expected)
    aliases = ("a" * 62 + "1", "a" * 62 + "2")
    for alias in aliases:
        (root / alias).write_text(json.dumps(demo))
    mark = root / "down"
    for size in [(80,24),(120,40)]:
        journey(binary, env, size, mark.touch, mark.unlink)
        long_aliases(binary, env, size, aliases)
    with terminal(binary, fixture=None, flags=("--host","slow","--host","west"), **env) as tty:
        tty.wait("slow", "Collecting")
        start=time.monotonic()
        tty.wait("west", "[READY]", keys=b"]3",timeout=1)
        tty.wait("local", "[UNAVAILABLE]", keys=b"]",timeout=1)
        fast(time.monotonic()-start)
        rejects("blocked navigation",fast,2)
        tty.wait("SSH [TIMEDOUT]", keys=b"]", timeout=6)
        tty.quit()
    for line in log.read_text().splitlines()[len(history):]:
        argv=json.loads(line)
        assert argv[-4] in {"slow","east","west",*aliases}
        calls([argv],[(argv[-4],"status")])
    print("PASS isolated transport")


if __name__ == "__main__":
    with TemporaryDirectory() as folder:
        recording(Path(folder), Path(sys.argv[1]).resolve(strict=True))
