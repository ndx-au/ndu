"""Constrained-link timeout replay and 10-minute cold-poll vs persistent release trial."""
import argparse
import json
import math
import os
from pathlib import Path
import select
import statistics
import subprocess
import sys
import tempfile
import time
from time import monotonic
import zlib

import pyte
from collection import Dashboard, host
from performance import NAMES, snapshot

# Realistic Linux /proc + df payload fragments matching real QUERY vs COMPACT_QUERY sizes.
MEMINFO_FULL = "\n".join(
    [
        "MemTotal:       16384000 kB",
        "MemFree:         4096000 kB",
        "MemAvailable:    8192000 kB",
        "Buffers:          512000 kB",
        "Cached:          3072000 kB",
        "SwapCached:            0 kB",
        "Active:          6144000 kB",
        "Inactive:        2048000 kB",
        "SwapTotal:             0 kB",
        "SwapFree:              0 kB",
    ]
    + [f"ExtraField{i:02d}:      1024 kB" for i in range(45)]
)
MEMINFO_COMPACT = "\n".join(
    [
        "MemTotal:       16384000 kB",
        "MemAvailable:    8192000 kB",
        "SwapTotal:             0 kB",
        "SwapFree:              0 kB",
    ]
)
DF_FULL = "\n".join(
    ["Filesystem     1024-blocks    Used Available Capacity Mounted on"]
    + [f"tmpfs{i:02d}                  0       0         0        - /sys/fs/cgroup/slice{i}" for i in range(45)]
    + ["dev              10000000 4000000   6000000      40% /"]
)
DF_COMPACT = "\n".join(
    [
        "Filesystem     1024-blocks    Used Available Capacity Mounted on",
        "dev              10000000 4000000   6000000      40% /",
    ]
)

FAKE_SSH = r'''
import json, os, sys, time, zlib
args = sys.argv[1:]
if "-O" in args and "exit" in args:
    sys.exit(0)

alias, query = args[-2], args[-1]
started = time.monotonic()
n = int(started)
compact = "df -Pk" in query
compressed = "-oCompression=yes" in args
reused = any(a.startswith("-oControlPath=") and a != "-oControlPath=none" for a in args)
if reused:
    for a in args:
        if a.startswith("-oControlPath="):
            cp = a.split("=", 1)[1].replace("%C", "fakehash")
            os.makedirs(os.path.dirname(cp), exist_ok=True)
            open(cp, "w").close()

mem = __MEM_COMPACT__ if compact else __MEM_FULL__
df_out = __DF_COMPACT__ if compact else __DF_FULL__
fields = [
    f"cpu {n} 0 0 {n} 0 0 0 0",
    mem,
    "some avg10=0.02 avg60=0.01 avg300=0.00 total=10",
    "some avg10=0.01 avg60=0.00 avg300=0.00 total=5",
    "0.50" if compact else "0.50 0.40 0.30 1/200 1234",
    str(n) if compact else f"{n}.00 {n}.00",
    f"eth0: {n} 0 0 0 0 0 0 0 {n}",
    "00000000-0000-0000-0000-000000000001",
    df_out,
]
data = ("\0".join(fields) + "\0").encode()
if alias == "stall":
    data = b""

# Measure effective wire bytes: compression=yes compresses payload; persistent skips cold SSH handshake overhead.
wire_reply = len(zlib.compress(data, 6)) if (compressed and data) else len(data)
wire_query = len(zlib.compress(query.encode(), 6)) if compressed else len(query.encode())
handshake_overhead = 0 if reused else 2400

delay = float(os.environ.get("FAKE_SSH_DELAY", "0.05"))
if alias == "stall":
    time.sleep(60)
else:
    time.sleep(delay)

with open("calls", "a") as log:
    print(json.dumps([started, os.getpid(), alias, len(query.encode()), len(data), wire_query + wire_reply + handshake_overhead, reused, compact, compressed]), file=log)
sys.stdout.buffer.write(data)
'''


def install_fake_ssh(root: Path):
    script = (
        FAKE_SSH.replace("__MEM_FULL__", repr(MEMINFO_FULL))
        .replace("__MEM_COMPACT__", repr(MEMINFO_COMPACT))
        .replace("__DF_FULL__", repr(DF_FULL))
        .replace("__DF_COMPACT__", repr(DF_COMPACT))
    )
    fake = root / "ssh"
    fake.write_text(f"#!{sys.executable} -S\n" + script)
    fake.chmod(0o700)


def percentile(values, q):
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, math.ceil(q * len(ordered)) - 1)]


def run_link_timeout_replay(binary: Path):
    results = {}
    for label, timeout_s, refresh_s, stale_s, collection in [
        ("short_poll_timeout", 1, 2, 5, {"profile": "default"}),
        (
            "constrained_profile",
            3,
            3,
            10,
            {
                "profile": "constrained",
                "retryBaseSeconds": 3,
                "retryMaxSeconds": 12,
                "retryMaxAttempts": 3,
                "sshReuse": True,
                "compact": True,
                "compression": True,
            },
        ),
    ]:
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
            root = Path(tmp)
            install_fake_ssh(root)
            ui = Dashboard(
                binary,
                root,
                [host("slow-link")],
                env={"FAKE_SSH_DELAY": "1.35"},
                refreshSeconds=refresh_s,
                timeoutSeconds=timeout_s,
                staleSeconds=stale_s,
                collection=collection,
            )
            try:
                until = monotonic() + 4.2
                while monotonic() < until:
                    if select.select([ui.master], [], [], 0.05)[0]:
                        ui.stream.feed(os.read(ui.master, 65536))
            finally:
                ui.close()
            calls = ui.calls()
            screen = "\n".join(ui.screen.display)
            results[label] = {
                "calls": len(calls),
                "screen_has_offline": "OFFLINE" in screen,
                "screen_has_cpu_or_mem": ("FRESH" in screen or "MEM" in screen.upper()) and "OFFLINE" not in screen,
            }
    assert results["short_poll_timeout"]["calls"] == 0, results
    assert results["short_poll_timeout"]["screen_has_offline"], results
    assert results["constrained_profile"]["calls"] >= 1, results
    assert results["constrained_profile"]["screen_has_cpu_or_mem"], results
    return results


def start_trial_dashboard(binary: Path, root: Path, collection: dict):
    install_fake_ssh(root)
    return Dashboard(
        binary,
        root,
        list(map(host, NAMES)),
        env={"FAKE_SSH_DELAY": "0.05", "TMPDIR": str(root)},
        parallelism=4,
        refreshSeconds=5,
        timeoutSeconds=3,
        staleSeconds=20,
        collection=collection,
    )


def run_equal_cadence_trial(binary: Path, seconds: int, keys: int):
    configs = {
        "cold_poll": {
            "profile": "default",
            "sshReuse": False,
            "compact": False,
            "compression": False,
        },
        "persistent_uncompressed": {
            "profile": "constrained",
            "retryBaseSeconds": 5,
            "retryMaxSeconds": 30,
            "retryMaxAttempts": 4,
            "sshReuse": True,
            "controlPersistSeconds": 60,
            "compact": True,
            "compression": False,
        },
        "persistent_compressed": {
            "profile": "constrained",
            "retryBaseSeconds": 5,
            "retryMaxSeconds": 30,
            "retryMaxAttempts": 4,
            "sshReuse": True,
            "controlPersistSeconds": 60,
            "compact": True,
            "compression": True,
        },
    }

    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
        base = Path(tmp)
        uis = {}
        procs = {}
        delays = {k: [] for k in configs}
        samples = {k: [] for k in configs}
        for name, col in configs.items():
            r = base / name
            r.mkdir()
            uis[name] = start_trial_dashboard(binary, r, col)
            procs[name] = Path(f"/proc/{uis[name].process.pid}")

        start = monotonic()
        next_sample = start + 0.5
        try:
            # Wait for initial frame on all 3 dashboards.
            for name, ui in uis.items():
                until = monotonic() + 3.0
                while monotonic() < until:
                    if select.select([ui.master], [], [], 0.05)[0]:
                        ui.stream.feed(os.read(ui.master, 65536))
                        if "GRID 1/8" in "\n".join(ui.screen.display):
                            break
            start = monotonic()
            print(f"Running {seconds}s equal-cadence 3-way trial...", flush=True)
            while monotonic() < start + seconds:
                now = monotonic()
                for name, ui in uis.items():
                    while select.select([ui.master], [], [], 0)[0]:
                        ui.stream.feed(os.read(ui.master, 65536))
                    key_at = start + (len(delays[name]) + 0.5) * seconds / keys
                    if now >= key_at and len(delays[name]) < keys:
                        position = (len(delays[name]) + 1) % len(NAMES) + 1
                        target = f">{position} {NAMES[position - 1]}"
                        sent = monotonic()
                        os.write(ui.master, b"l")
                        until = sent + 1.0
                        while monotonic() < until:
                            if select.select([ui.master], [], [], max(0, until - monotonic()))[0]:
                                ui.stream.feed(os.read(ui.master, 65536))
                                text = "\n".join(ui.screen.display)
                                if f"GRID {position}/8" in text and target in text:
                                    delays[name].append((monotonic() - sent) * 1000.0)
                                    break
                if now >= next_sample:
                    for name, proc in procs.items():
                        samples[name].append(snapshot(proc))
                    next_sample += 0.5
                time.sleep(0.02)
            end = monotonic()
        finally:
            for name, ui in uis.items():
                ui.close()
                leftover = [p for p in (base / name).iterdir() if p.name.startswith("om-ssh-")]
                assert not leftover, f"leftover control dir in {name}: {leftover}"

        report = {"seconds": round(end - start, 2), "modes": {}}
        for name, ui in uis.items():
            calls = [c for c in ui.calls() if start <= c[0] < end]
            healthy = [c for c in calls if c[2] != "stall"]
            by_host = {}
            for c in healthy:
                by_host.setdefault(c[2], []).append(c[0])
            ages = []
            for ts in by_host.values():
                for a, b in zip(ts, ts[1:]):
                    ages.append(b - a)
                    assert b - a >= 4.5, f"catch-up burst detected in {name}: {b - a:.2f}s"
            delivered = len(healthy)
            expected_healthy = 7 * max(1, int((end - start) / 5.0))
            total_wire = sum(c[5] for c in calls)
            total_raw = sum(c[3] + c[4] for c in calls)
            report["modes"][name] = {
                "delivered_samples": delivered,
                "healthy_success_rate": round(min(1.0, delivered / expected_healthy), 4),
                "p95_age_s": round(percentile(ages, 0.95), 3) if ages else None,
                "bytes_per_delivered_sample": round(total_wire / delivered, 1),
                "raw_bytes_per_delivered_sample": round(total_raw / delivered, 1),
                "max_children": max(s["children"] for s in samples[name]),
                "peak_rss_kib": max(s["peak"] for s in samples[name]),
                "max_descriptors": max(s["descriptors"] for s in samples[name]),
                "p95_key_ms": round(percentile(delays[name], 0.95), 2),
                "key_samples": len(delays[name]),
                "leftover_control_dirs": 0,
            }
        return report


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--seconds", type=int, default=600)
    parser.add_argument("--keys", type=int, default=100)
    args = parser.parse_args()
    binary = Path(args.binary)

    replay = run_link_timeout_replay(binary)
    print("LINK_TIMEOUT_REPLAY=" + json.dumps(replay), flush=True)
    trial = run_equal_cadence_trial(binary, args.seconds, args.keys)
    print("EQUAL_CADENCE_TRIAL=" + json.dumps(trial), flush=True)

    modes = trial["modes"]
    assert modes["persistent_uncompressed"]["bytes_per_delivered_sample"] < modes["cold_poll"]["bytes_per_delivered_sample"]
    assert modes["persistent_compressed"]["bytes_per_delivered_sample"] < modes["persistent_uncompressed"]["bytes_per_delivered_sample"]
    for name, m in modes.items():
        assert m["p95_key_ms"] < 100.0, f"{name} p95_key_ms={m['p95_key_ms']}"
        assert m["max_children"] <= 4, f"{name} max_children={m['max_children']}"


if __name__ == "__main__":
    main()
