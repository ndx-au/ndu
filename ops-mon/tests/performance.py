"""Linux release PTY workload. Requires Python 3 and pyte. See docs/performance.md."""
import argparse
import json
import math
import os
from pathlib import Path
import select
import statistics
import sys
import tempfile
from time import monotonic

import pyte  # Import before timing Dashboard construction.
from collection import Dashboard, host

# The dashboard sees only this executable in PATH. Each call reports the actual
# query and response sizes, without writing to stdout before the initial frame.
SSH = r'''
import json, os, sys, time
alias, query = sys.argv[-2:]
started = time.monotonic()
n = int(started)
fields = [
    f"cpu {n} 0 0 {n} 0 0 0 0",
    "MemTotal: 100 kB\nMemAvailable: 25 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
    "some avg10=0.02", "some avg10=0.01", "0.5", str(n),
    f"eth0: {n} 0 0 0 0 0 0 0 {n}", "boot", "dev 10 4 6 40% /",
]
data = ("\0".join(fields) + "\0").encode()
if alias == "stall":
    data = b""
with open("calls", "a") as log:
    print(json.dumps([started, os.getpid(), alias, len(query.encode()), len(data)]), file=log)
time.sleep(60 if not data else 0.1)
sys.stdout.buffer.write(data)
'''
NAMES = ["stall"] + [f"node{i}" for i in range(2, 9)]


def snapshot(proc):
    # Linux /proc/<pid>/stat fields 14–17 count this process, then waited children.
    stat = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    user, system, child_user, child_system = map(int, stat[11:15])
    status = {line.split(":")[0]: int(line.split()[1])
              for line in (proc / "status").read_text().splitlines()
              if line.startswith(("VmRSS:", "VmHWM:"))}
    children = sum(len(p.read_text().split()) for p in (proc / "task").glob("*/children"))
    return dict(cpu=user + system, child_cpu=child_user + child_system,
                rss=status["VmRSS"], peak=status["VmHWM"],
                descriptors=len(list((proc / "fd").iterdir())), children=children)


def run(binary, root, seconds, keys):
    fake = root / "ssh"
    fake.write_text(f"#!{sys.executable} -S\n" + SSH)
    fake.chmod(0o700)
    launched = monotonic()
    ui = Dashboard(binary, root, list(map(host, NAMES)), parallelism=4,
                   timeoutSeconds=3, refreshSeconds=5, staleSeconds=20)
    proc = Path(f"/proc/{ui.process.pid}")
    traffic = 0

    def read_until(end, visible=None):
        nonlocal traffic
        while monotonic() < end:
            if select.select([ui.master], [], [], max(0, end - monotonic()))[0]:
                block = os.read(ui.master, 65536)
                traffic += len(block)
                ui.stream.feed(block)
                if visible and visible("\n".join(ui.screen.display)):
                    return monotonic()
        if visible:
            raise AssertionError(ui.screen.display)

    try:
        first = read_until(launched + 2, lambda t: "GRID 1/8" in t and "WAIT" in t and "q quit" in t)
        os.write(ui.master, b"?")
        read_until(first + 1, lambda t: "OPS MON HELP" in t and "q quit" in t)
        # Hold a static help screen through sample arrivals and age changes.
        read_until(first + .3)
        before = traffic
        read_until(first + 3.5)
        unchanged = traffic - before
        os.write(ui.master, b"?")
        read_until(first + 4, lambda t: "OFFLINE" in t and "75.0%" in t)
        read_until(first + 4)
        start = monotonic()
        samples = [snapshot(proc)]
        before = traffic
        delays = []
        next_sample = start + .2
        print(f"Starting {seconds}s steady run, PID {ui.process.pid}", flush=True)
        while monotonic() < start + seconds:
            key_at = start + (len(delays) + .5) * seconds / keys
            read_until(min(start + seconds, next_sample, key_at))
            now = monotonic()
            if now >= key_at and len(delays) < keys:
                position = (len(delays) + 1) % len(NAMES) + 1
                target = f">{position} {NAMES[position - 1]}"
                sent = monotonic()
                os.write(ui.master, b"l")
                visible = read_until(sent + 1, lambda t: f"GRID {position}/8" in t and target in t)
                delays.append((visible - sent) * 1000)
            if now >= next_sample:
                samples.append(snapshot(proc))
                next_sample += .2
        samples.append(snapshot(proc))
        end = monotonic()
        elapsed = end - start
        output = traffic - before
    finally:
        quitting = monotonic()
        ui.close()
        quit_ms = 1000 * (monotonic() - quitting)

    calls = ui.calls()
    steady = [c for c in calls if start <= c[0] < end]
    assert first < min(c[0] for c in calls) + .1, "first frame waited for host data"
    assert len(delays) == keys
    counts = {}
    for name in NAMES:
        times = sorted(c[0] for c in steady if c[2] == name)
        counts[name] = len(times)
        assert max(b-a for a, b in zip([start] + times, times + [end])) < 6, name
    clocks = os.sysconf("SC_CLK_TCK")

    def cpu(field):
        return (samples[-1][field] - samples[0][field]) / clocks

    def bounds(field):
        values = [s[field] for s in samples]
        return [min(values), max(values)]

    return dict(seconds=elapsed, keys=len(delays), samples=len(samples),
                first_ms=(first - launched) * 1000, unchanged_bytes=unchanged,
                terminal_bytes=output, key_p95_ms=sorted(delays)[math.ceil(keys * .95) - 1],
                key_max_ms=max(delays), quit_ms=quit_ms, cpu_percent=100*cpu("cpu")/elapsed,
                rss_kib=bounds("rss"), peak_kib=max(bounds("peak")[1], bounds("rss")[1]),
                rss_drift_kib=statistics.median(s["rss"] for s in samples[-50:]) -
                              statistics.median(s["rss"] for s in samples[:50]),
                descriptors=bounds("descriptors"), children=bounds("children"),
                idle_fds=[min(s["descriptors"] for s in window if not s["children"])
                          for window in (samples[:50], samples[-50:])],
                child_cpu_seconds=cpu("child_cpu"), calls=counts, total_calls=len(calls),
                query_bytes=sum(c[3] for c in steady), reply_bytes=sum(c[4] for c in steady))


def check(result):
    limits = dict(first_ms=1000, unchanged_bytes=1, key_p95_ms=100,
                  cpu_percent=1, peak_kib=32768, rss_drift_kib=1024)
    for field, limit in limits.items():
        assert result[field] < limit, (field, result[field], limit)
    assert result["children"][1] <= 4, result["children"]
    # Each in-flight spawn can temporarily hold stdio and both ends of pipes.
    assert result["descriptors"][1] <= result["descriptors"][0] + 4 * 8, result["descriptors"]
    assert result["idle_fds"][1] <= result["idle_fds"][0], result["idle_fds"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--smoke", action="store_true", help="12 s diagnostic, no qualification")
    args = parser.parse_args()
    if not __debug__:
        parser.error("assertions are required")
    with tempfile.TemporaryDirectory() as directory:
        result = run(args.binary.resolve(), Path(directory), *((12, 10) if args.smoke else (600, 100)))
    print(json.dumps(result, indent=2))
    check(result)
