"""Measure pinned offline clients in a disposable Linux network namespace.

Use the Sleepi venv with pyte and Sleepi's tests on PYTHONPATH. The tiny ring
and two synthetic applications cannot establish full-scale R7 compliance.
"""
import asyncio
from contextlib import asynccontextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic
from unittest.mock import patch

from sleepi.config import load_config
from tests.support import CLI
from tests.test_operator import wait_state
from tests.wake_support import WakeFixture, wake_fixture

from benchmark import budgets, check, console, latency, proc_sample, rejects
from journal_fixture import slot

# Log only synthetic test invocation data. Permit just the two documented reads.
WRAPPER = """
import json, os, sys, time
name = os.path.basename(sys.argv[0])
rcop_args = (["snapshot", "--json"] if os.environ.get("OPS_MAN_RCOP_MODE") == "snapshot"
             else ["incidents", "--history", "--last", "10", "--json"])
expected = {"sleepi": ["status"], "rcop": rcop_args}
with open(os.environ["LOG"], "a") as log:
    print(name, *sys.argv[1:], file=log)
if sys.argv[1:] != expected[name]:
    sys.exit(88)
if os.environ.get("STALL") == name:
    time.sleep(4)
client = os.environ[name.upper()]
pid = os.fork()
if not pid:
    os.execv(client, [client, *sys.argv[1:]])
proc = f"/proc/{pid}"
fd_peak = child_peak = 0
while True:
    waited, status, usage = os.wait4(pid, os.WNOHANG)
    if waited:
        break
    try:
        fd_peak = max(fd_peak, len(os.listdir(proc + "/fd")))
        children = set()
        for task in os.listdir(proc + "/task"):
            try:
                with open(f"{proc}/task/{task}/children") as handle:
                    children.update(handle.read().split())
            except (FileNotFoundError, PermissionError):
                pass
        child_peak = max(child_peak, len(children))
    except (FileNotFoundError, PermissionError):
        pass
    time.sleep(0.01)
with open(os.environ["COST"], "a") as log:
    print(json.dumps([name, usage.ru_utime + usage.ru_stime, usage.ru_maxrss,
                      fd_peak or None, child_peak if fd_peak else None]), file=log)
sys.exit(os.waitstatus_to_exitcode(status))
"""


def rcop_label(env):
    return "fresh" if env.get("OPS_MAN_RCOP_MODE") == "snapshot" else "stale"


def profile(binary, env, seconds, *, console_pid=None):
    """Report costs for the console host, including when the PTY client is SSH."""

    cost = Path(env["COST"])
    cost.write_bytes(b"")
    start = monotonic()
    with console(binary, env) as tty:
        try:
            tty.wait("[1 Overview]", "Sleepi [FRESH]", f"Resource Cop [{rcop_label(env).upper()}]")
            pid = console_pid() if console_pid else tty.process.pid
        except (OSError, TimeoutError) as exc:
            raise AssertionError("pinned console failed to become ready") from exc
        samples = [proc_sample(pid)]
        keys = []
        while monotonic() - start < seconds:
            if len(keys) < 100 and monotonic() - start >= len(keys) * seconds / 100:
                key, view = [(b"3", "[3 Services]"), (b"4", "[4 Workloads]")][len(keys) % 2]
                sent = monotonic()
                tty.wait(view, keys=key)
                keys.append((monotonic() - sent) * 1000)
            else:
                tty.drain(0.05)
            samples.append(proc_sample(pid))
            tty.raw.clear()
        elapsed = monotonic() - start
        tty.quit()
    check(elapsed >= seconds, "duration")
    cpu = samples[-1]["cpu_s"]
    windows = {}
    for sample in samples:
        second = int(sample["time"] - start)
        if 0 < second < int(elapsed):
            windows.setdefault(second, []).append(sample)
    check(len(windows) == int(elapsed) - 1, "incomplete sampling")
    idle = [min(s["fds"] for s in window) for window in windows.values()]
    metrics = dict(seconds=elapsed, samples=len(samples), p95_ms=latency(keys),
               console_cpu_pct=100 * cpu / elapsed, console_peak_kib=max(s["peak"] for s in samples),
               combined_cpu_pct=100 * (cpu + samples[-1]["child_cpu_s"]) / elapsed,
               children_peak=max(s["children"] for s in samples),
               idle_fd_min=min(idle), idle_fd_max=max(idle),
               idle_children_max=max(min(s["children"] for s in w) for w in windows.values()),
               fd_peak=max(s["fds"] for s in samples))
    print(json.dumps(metrics), flush=True)
    budgets(metrics)

    data = [json.loads(line) for line in cost.read_text().splitlines()]
    for name in ("rcop", "sleepi"):
        rows = [r for r in data if r[0] == name]
        assert len(rows) >= seconds // 6
        print(name, dict(calls=len(rows), cpu_pct=100 * sum(r[1] for r in rows) / elapsed,
                         peak_kib=max(r[2] for r in rows),
                         sampled_calls=sum(r[3] is not None for r in rows),
                         sampled_fd_peak=max((r[3] for r in rows if r[3] is not None), default=None),
                         sampled_direct_children_peak=max(
                             (r[4] for r in rows if r[4] is not None), default=None)))


def matrix(binary, root, env):
    for rcop, sleepi in [(False, False), (True, False), (False, True), (True, True)]:
        for name, enabled in [("rcop", rcop), ("sleepi", sleepi)]:
            path = root / name
            path.unlink(missing_ok=True)
            if enabled:
                path.write_text(f"#!{sys.executable} -I\n" + WRAPPER)
                path.chmod(0o700)
        cmd = subprocess.run([binary, "status", "--json"], env=env, cwd=root,
                             capture_output=True, timeout=5)
        assert cmd.returncode == (0 if rcop and sleepi and rcop_label(env) == "fresh"
                                  else 3 if rcop or sleepi else 4)
        report = json.loads(cmd.stdout)
        tags = [rcop_label(env) if rcop else "unavailable", "fresh" if sleepi else "unavailable"]
        assert [report["sources"][s]["state"] for s in ("rcop", "sleepi")] == tags
        with console(binary, env) as tty:
            tty.wait("#1", f"Resource Cop [{tags[0].upper()}]", f"Sleepi [{tags[1].upper()}]")
            tty.quit()
        print("CLI and PTY", tags)
    for name, other in [("rcop", "Sleepi [FRESH]"), ("sleepi", f"Resource Cop [{rcop_label(env).upper()}]")]:
        start = monotonic()
        with console(binary, dict(env, STALL=name)) as tty:
            tty.wait(other)
            first = monotonic() - start
            tty.wait("[TIMEDOUT]")
            assert first < 1
            print(name, "stalled, healthy frame ms", round(first * 1000))
            tty.quit()
    profile(binary, env, 60)


@asynccontextmanager
async def rcop_service(executable, root, env):
    if not executable:
        yield None
        return
    runtime = Path(env["XDG_RUNTIME_DIR"])
    (runtime / "resource-cop").mkdir(parents=True)
    sock = runtime / "resource-cop/daemon.sock"
    env["OPS_MAN_RCOP_MODE"] = "snapshot"
    incidents = root / "daemon-incidents"
    incidents.mkdir()
    with (root / "rcopd.log").open("wb") as log:
        child = await asyncio.create_subprocess_exec(
            executable, "--socket", sock, "--incidents-dir", incidents,
            "--disable-governor", env=env, stdout=log, stderr=log,
        )
        try:
            deadline = monotonic() + 5
            while not sock.exists() and child.returncode is None and monotonic() < deadline:
                await asyncio.sleep(.05)
            assert sock.exists() and child.returncode is None, "Resource Cop failed to start"
            yield child
        finally:
            if child.returncode is None:
                child.terminate()
                try:
                    await asyncio.wait_for(child.wait(), 2)
                except TimeoutError:
                    child.kill()
                    await child.wait()


def leases(rcop, env):
    snapshot = subprocess.run([rcop, "snapshot", "--json"], env=env, capture_output=True,
                              check=True, timeout=3)
    capacity = json.loads(snapshot.stdout)["capacity"]
    return capacity["lease_count"], capacity["reserved_bytes"]


def same_state(before, after):
    assert before == after, "passive state changed"


def daemon_cost(before, after):
    return dict(seconds=after["time"] - before["time"],
                cpu_s=after["cpu_s"] - before["cpu_s"], peak_kib=after["peak"],
                fds=(before["fds"], after["fds"]), children=after["children"])


async def run(root, binary, rcop, resource_copd=None):
    home = root / "home"
    config = home / ".sleepi/config.json"
    journal = home / "resource-cop/incidents/history-v1.ring"
    config.parent.mkdir(parents=True)
    journal.parent.mkdir(parents=True)
    journal.write_bytes(slot())
    journal.chmod(0o600)
    log = root / "commands"
    os.environ.update(HOME=str(home), XDG_RUNTIME_DIR=str(root))
    env = dict(PATH=str(root), HOME=str(home), XDG_STATE_HOME=str(home),
               XDG_RUNTIME_DIR=str(root), TMPDIR=str(root), TERM="xterm-256color",
               RCOP=str(rcop), SLEEPI=str(CLI), LOG=str(log), COST=str(root / "cost"))
    traffic = []
    upstream = WakeFixture.app_b

    async def track(self, request):
        traffic.append(request.path)
        return await upstream(self, request)

    with patch.object(WakeFixture, "app_b", track):
        async with wake_fixture() as f, rcop_service(resource_copd, root, env) as daemon:
            config.write_bytes((f.root / "sleepi.json").read_bytes())
            a, b = load_config(config)
            await wait_state(a, "asleep")
            await wait_state(b, "ready")

            def counters():
                return (f.counts(), list(traffic), list(f.app_requests),
                        [(p.read_bytes(), p.stat().st_mtime_ns) for p in (config, journal)],
                        leases(rcop, env) if daemon else None)

            before = counters()
            processes = {"sleepi": f.process.pid}
            if daemon:
                processes["resource-copd"] = daemon.pid

            def process_samples():
                return {name: proc_sample(pid) for name, pid in processes.items()}

            idle_begin = process_samples()
            await asyncio.sleep(10 if daemon else 1)
            same_state(before, counters())
            active_begin = process_samples()
            await asyncio.to_thread(matrix, binary, root, env)
            active_end = process_samples()
            same_state(before, counters())
            print("Background services", json.dumps({
                name: {"idle": daemon_cost(idle_begin[name], active_begin[name]),
                       "active": daemon_cost(active_begin[name], active_end[name])}
                for name in processes
            }), flush=True)
            if daemon:
                assert before[-1] == (0, 0)
                rejects("passive state changed", same_state, before, (*before[:-1], (1, 1)))
                print("Rejected injected lease mutation", flush=True)
            rcop_command = ("rcop snapshot --json" if daemon
                            else "rcop incidents --history --last 10 --json")
            assert set(log.read_text().splitlines()) == {"sleepi status", rcop_command}
            print("Stable service counters, configuration and offline history")


if __name__ == "__main__":
    if not __debug__ or sys.prefix == sys.base_prefix or not CLI.is_file():
        raise SystemExit("Use a disposable Sleepi venv with assertions enabled")
    with TemporaryDirectory() as folder:
        asyncio.run(run(Path(folder), *(Path(p).resolve(strict=True) for p in sys.argv[1:])))
