"""Test the pinned Resource Cop CLI against an isolated synthetic v1 ring.

No daemon is started. This does not qualify RPC status or lease behavior.
"""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from journal_fixture import slot

if not __debug__:
    raise SystemExit("Assertions required")
ops, rcop = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])


with TemporaryDirectory() as work:
    root = Path(work)
    (root / "rcop").symlink_to(rcop)
    env = dict(HOME=work, PATH=work, XDG_STATE_HOME=work, XDG_RUNTIME_DIR=work, TMPDIR=work)

    def run(code, *args):
        proc = subprocess.run([*args, "--json"], env=env, cwd=work,
                              timeout=4, capture_output=True)
        assert proc.returncode == code, proc
        return json.loads(proc.stdout)

    def unchanged(reference):
        current = {file: (file.read_bytes(), file.stat().st_mtime_ns)
                   for file in root.rglob("*") if file.is_file() and not file.is_symlink()}
        assert current == reference

    run(4, ops, "resources")
    unchanged({})
    journal = root / "resource-cop/incidents/history-v1.ring"
    journal.parent.mkdir(parents=True)
    journal.write_bytes(slot())
    journal.chmod(0o600)
    before = {journal: (journal.read_bytes(), journal.stat().st_mtime_ns)}
    raw = run(0, rcop, "incidents", "--history", "--last", "10")["records"][0]["frame"]
    for _ in range(100):
        report = run(3, ops, "status")
        assert report["sources"]["rcop"]["state"] == "stale"
        assert report["sources"]["rcop"]["observed_ms"] == raw["timestamp_unix_ms"]
        assert report["data"]["resources"]["available_bytes"] == raw["available_bytes"] == 2048
        assert report["data"]["workloads"][0]["memory_bytes"] == raw["workloads"][0]["memory_bytes"] == 1024
        unchanged(before)
    assert run(3, ops, "resources")["data"]["resources"]["historical"]
    assert run(3, ops, "workloads")["data"]["workloads"][0]["id"] == "stage"
    (root / "synthetic-lease-change").touch()
    try:
        unchanged(before)
    except AssertionError:
        print("100 passive offline reads passed, synthetic state change detected")
    else:
        raise AssertionError("missed state change")
