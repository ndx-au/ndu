"""Measure a release ops-man on Linux through the normal local CLI and TUI.

Run python3 scripts/benchmark.py /path/to/ops-man with pyte installed. Use
--seconds 12 for a smoke test. The ten-minute window includes 100 keypresses
and normal automatic refreshes. Separate stalled and blocked probes are outside
this window. Run in a disposable environment, with TMPDIR on the test volume.

CPU percentages use one core as 100%. Combined CPU includes waited child ticks,
while individual providers self-sample through the end of stdout (before writing
the measurement log). RSS is each process's VmHWM. The sum of peaks is an
upper bound, not a concurrent resident set measurement. Idle counts use the
minimum in each complete second after startup. Latency runs from sending a key
to seeing the changed view and expected row in pyte, including parser cost.
"""
import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import platform
import pty
import signal
import subprocess
import sys
import tempfile
import termios
import time
import tomllib
from contextlib import contextmanager
from statistics import median

from terminal import Session

SIZE = (120, 40)
CLOCK = time.monotonic
TICKS = os.sysconf("SC_CLK_TCK")
ROOT = Path(__file__).resolve().parents[1]


def check(condition, reason):
    if not condition:
        raise AssertionError(reason)


def rejects(label, test, *args):
    try:
        test(*args)
    except AssertionError as exc:
        check(label in str(exc), f"wrong failure for {label}: {exc}")
    else:
        raise AssertionError(f"undetected regression: {label}")


def cardinality(data):
    for key, count in (("services", 100), ("workloads", 100), ("events", 1000)):
        rows = data[key]
        check(len(rows) == count == len({r["id"] for r in rows}), key)


def budgets(metrics):
    check(metrics["console_cpu_pct"] < 2, "CPU")
    check(metrics["console_peak_kib"] < 65536, "RSS")
    check(metrics["idle_fd_min"] == metrics["idle_fd_max"], "descriptors")
    check(metrics["idle_children_max"] == 0, "children")
    check(metrics["p95_ms"] < 100, "key latency")


def duration(elapsed):
    check(elapsed >= 600, "duration")


def controls(data):
    ok = dict(console_cpu_pct=0.5, console_peak_kib=1000, idle_fd_min=3,
              idle_fd_max=3, idle_children_max=0, p95_ms=30)
    budgets(ok)
    for key, value, failure in [
        ("console_cpu_pct", 2, "CPU"), ("console_peak_kib", 65536, "RSS"),
        ("idle_fd_max", 4, "descriptors"), ("idle_children_max", 1, "children"),
        ("p95_ms", 100, "key latency"),
    ]:
        rejects(failure, budgets, {**ok, key: value})
    rejects("duration", duration, 599.9)
    for key in ("services", "workloads", "events"):
        rejects(key, cardinality, {**data, key: data[key][:-1]})


@contextmanager
def console(binary, env):
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, SIZE[::-1])
        with subprocess.Popen([binary, "tui"], env=env, stdin=slave, stdout=slave,
                              stderr=slave, start_new_session=True) as process:
            try:
                yield Session(master, process, *SIZE)
            finally:
                if process.poll() is None:
                    process.send_signal(signal.SIGCONT)
                    process.terminate()
                    try:
                        process.wait(timeout=4)
                    except subprocess.TimeoutExpired:
                        process.kill()
    finally:
        os.close(master)
        os.close(slave)


def first_frame(seconds):
    check(seconds < 1, "first frame")


def stalled(binary, env, provider, healthy):
    start = CLOCK()
    with console(binary, {**env, "STALL": provider}) as tty:
        tty.wait("[1 Overview]", healthy)
        first = CLOCK() - start
        first_frame(first)
        tty.wait("TIMED", healthy)
        deadline = CLOCK() - start
        check(1.9 <= deadline < 2.75, f"timeout {deadline}")
        tty.quit()
    return dict(first_ms=first*1000, timeout_ms=deadline*1000)


def concurrent_deadlines(binary, env):
    start = CLOCK()
    result = subprocess.run([binary, "status", "--json"], env={**env, "STALL": "both"},
                            capture_output=True, timeout=5)
    elapsed = CLOCK() - start
    states = json.loads(result.stdout)["sources"]
    check(result.returncode == 4 and 1.9 <= elapsed < 2.75, "serial deadlines")
    check(all(states[p]["state"] == "timed_out" for p in ("rcop", "sleepi")),
          "wrong timeout state")
    return elapsed*1000


def key_frame(tty, i, block=False):
    # Alternating distinct rows ensure the previous screen cannot pass.
    key, view, row = [(b"3", "[3 Services]", "svc-000"),
                      (b"4", "[4 Workloads]", "build-000")][i % 2]
    if block:
        tty.process.send_signal(signal.SIGSTOP)
        os.waitpid(tty.process.pid, os.WUNTRACED)
    start = CLOCK()
    tty.send(key)
    if block:
        time.sleep(0.15)
        tty.process.send_signal(signal.SIGCONT)
    tty.wait(view, row)
    return (CLOCK() - start) * 1000


def latency(samples):
    check(len(samples) == 100, "input count")
    return sorted(samples)[94]


def blocked_renderer(binary, env):
    with console(binary, env) as tty:
        tty.wait("svc-000", "build-000")
        samples = [key_frame(tty, i, block=i < 6) for i in range(100)]
        tty.quit()
    p95 = latency(samples)
    rejects("key latency", budgets, dict(console_cpu_pct=0, console_peak_kib=0,
            idle_fd_min=3, idle_fd_max=3, idle_children_max=0, p95_ms=p95))
    return p95


def proc_sample(pid):
    root = Path(f"/proc/{pid}")
    status = (root / "status").read_text().splitlines()
    peak = next(int(s.split()[1]) for s in status if s.startswith("VmHWM:"))
    fds = len(list((root / "fd").iterdir()))
    children = []
    for path in (root / "task").glob("*/children"):
        try:
            children.extend(path.read_text().split())
        except FileNotFoundError:
            pass  # A collection thread exited.
    # Linux /proc/[pid]/stat fields 14–17 count process and waited child ticks.
    fields = (root / "stat").read_text().rsplit(")", 1)[1].split()
    u, s, cu, cs = map(int, fields[11:15])
    return dict(time=CLOCK(), peak=peak, fds=fds, children=len(children),
                cpu_s=(u+s)/TICKS, child_cpu_s=(cu+cs)/TICKS)


def provider_metrics(name, elapsed):
    rows = [json.loads(line) for line in Path(name+".jsonl").read_text().splitlines()]
    intervals = [b["time"]-a["time"] for a, b in zip(rows, rows[1:])]
    check(len(rows) >= elapsed/5*0.95, f"{name} missed refreshes")
    check(intervals and 4.9 <= median(intervals) <= 5.5, f"{name} cadence")
    check(max(r["children"] for r in rows) == 0, f"{name} child")
    return dict(calls=len(rows), interval_s=median(intervals),
                cpu_pct=100*sum(r["cpu_s"] for r in rows)/elapsed,
                peak_kib=max(r["rss_kib"] for r in rows),
                fd_max=max(r["fds"] for r in rows), children_max=0)


def measure(binary, env, seconds):
    for provider in ["sleepi", "rcop"]:
        Path(provider+".jsonl").unlink(missing_ok=True)
    start = CLOCK()
    with console(binary, env) as tty:
        tty.wait("[1 Overview]", "svc-000", "build-000")
        pid = tty.process.pid
        samples = [proc_sample(pid)]
        keys = []
        while CLOCK() - start < seconds:
            elapsed = CLOCK() - start
            if len(keys) < 100 and elapsed >= len(keys)*seconds/100:
                keys.append(key_frame(tty, len(keys)))
            else:
                tty.drain(0.05)
            samples.append(proc_sample(pid))
            tty.raw.clear()
        elapsed = CLOCK() - start
        if seconds >= 600:
            duration(elapsed)
        tty.quit()
    # Allow short-lived descriptors during refreshes. Every second must
    # return to the same idle counts, including after the last refresh.
    latest = samples[-1]
    providers = {n: provider_metrics(n, elapsed) for n in ["rcop", "sleepi"]}
    metrics = dict(seconds=elapsed, samples=len(samples), inputs=len(keys),
                   p95_ms=latency(keys), console_cpu_pct=100*latest["cpu_s"]/elapsed,
                   combined_cpu_pct=100*(latest["cpu_s"]+latest["child_cpu_s"])/elapsed,
                   console_peak_kib=max(r["peak"] for r in samples),
                   fd_peak=max(r["fds"] for r in samples),
                   children_peak=max(r["children"] for r in samples),
                   providers=providers)
    windows = {}
    for sample in samples:
        second = int(sample["time"] - start)
        if 0 < second < int(elapsed):
            windows.setdefault(second, []).append(sample)
    check(len(windows) == int(elapsed)-1, "incomplete sampling")
    idle_fds = [min(r["fds"] for r in w) for w in windows.values()]
    metrics.update(idle_fd_min=min(idle_fds), idle_fd_max=max(idle_fds),
                   idle_children_max=max(min(r["children"] for r in w)
                                         for w in windows.values()))
    metrics["combined_peak_upper_kib"] = (
        metrics["console_peak_kib"] + sum(p["peak_kib"] for p in providers.values()))
    metrics["combined_fd_upper"] = metrics["fd_peak"] + sum(
        p["fd_max"] for p in providers.values())
    return metrics


def environment(binary):
    workspace_manifest = subprocess.check_output(
        ["cargo", "locate-project", "--workspace", "--message-format", "plain"],
        cwd=ROOT, text=True, timeout=5,
    ).strip()
    lock = tomllib.loads(Path(workspace_manifest).with_name("Cargo.lock").read_text())
    crates = {r["name"]: r["version"] for r in lock["package"]
              if r["name"] in {"ratatui", "crossterm"}}
    model = next((s.split(":", 1)[1].strip() for s in Path("/proc/cpuinfo")
                  .read_text().splitlines() if s.startswith("model name")), "unknown")
    return dict(platform=platform.system(), architecture=platform.machine(),
                kernel=platform.release(), cpu=model, logical_cpus=len(os.sched_getaffinity(0)),
                cols=SIZE[0], rows=SIZE[1], python=platform.python_version(),
                pyte=importlib.metadata.version("pyte"), checkout_backend=crates,
                binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest())


def run(binary, seconds, root):
    fixture = Path(__file__).with_name("benchmark_provider.py").read_bytes()
    for name in ("rcop", "sleepi"):
        provider = root / name
        provider.write_bytes(f"#!{sys.executable} -I\n".encode() + fixture)
        provider.chmod(0o700)
    env = dict(TERM="xterm-256color", HOME=str(root), PATH=str(root), LANG="C.UTF-8",
               TMPDIR=str(root), TMP=str(root), TEMP=str(root), OPS_MAN_HISTORY_LIMIT="1000")
    cli = subprocess.run([binary, "status", "--json"], env=env,
                         capture_output=True, check=True, timeout=5)
    report = json.loads(cli.stdout)
    cardinality(report["data"])
    controls(report["data"])
    rejects("first frame", first_frame, 1)
    result = dict(environment=environment(binary), fixture="v1", services=100,
                  workloads=100, events=1000, both_stalled_ms=concurrent_deadlines(binary, env),
                  blocked_p95_ms=blocked_renderer(binary, env),
                  stalled={p: stalled(binary, env, p, marker) for p, marker in
                           [("rcop", "svc-000"), ("sleepi", "build-000")]})
    result["window"] = measure(binary, env, seconds)
    print(json.dumps(result, indent=2), flush=True)
    budgets(result["window"])
    print("FULL FIXTURE CHECK PASSED" if seconds >= 600 else "SMOKE ONLY (under 600 seconds)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seconds", type=int, default=600)
    args = parser.parse_args()
    if args.seconds < 12 or sys.platform != "linux" or not __debug__:
        parser.error("Requires Linux, assertions enabled and at least 12 seconds")
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory() as path:
        original = Path.cwd()
        try:
            os.chdir(path)
            run(binary, args.seconds, Path.cwd())
        finally:
            os.chdir(original)


if __name__ == "__main__":
    main()
