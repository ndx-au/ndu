"""Mixed Linux/macOS fleet PTY stress test: reconnect, resize, and pause under packet loss."""
import argparse
import fcntl
import json
import math
import os
from pathlib import Path
import select
import signal
import struct
import sys
import tempfile
import termios
import time
from time import monotonic

import pyte
from collection import Dashboard, host
from performance import snapshot


MIXED_FAKE_SSH = r'''
import json, os, sys, time
args = sys.argv[1:]
if "-O" in args and "exit" in args:
    sys.exit(0)

alias, query = args[-2], args[-1]
state_file = f"count_{alias}"
n = int(open(state_file).read()) + 1 if os.path.exists(state_file) else 1
with open(state_file, "w") as f:
    f.write(str(n))

started = time.monotonic()
with open("calls", "a") as log:
    print(json.dumps([started, os.getpid(), alias, n]), file=log)

# Simulate packet loss / link timeout on lossy-mac during calls 2 and 3, then recover.
if alias == "lossy-mac" and n in (2, 3):
    time.sleep(0.05)
    sys.exit(255)

is_mac = alias.startswith("mac-") or alias == "lossy-mac"
# macOS-shaped hosts have no Linux PSI (empty) and no net_dev counters (empty).
psi_io = "" if is_mac else "some avg10=1.25 avg60=0.80"
psi_mem = "" if is_mac else "some avg10=0.40 avg60=0.20"
net_dev = "" if is_mac else f"eth0: {n * 1000} 0 0 0 0 0 0 0 {n * 500}"

# Advance CPU ticks monotonically on each poll so second+ intervals compute a valid delta.
tick = n * 100
fields = [
    f"cpu {tick} 0 {tick // 4} {tick * 2} 0 0 0 0",
    "MemTotal:       16384000 kB\nMemAvailable:    8192000 kB\nSwapTotal:             0 kB\nSwapFree:              0 kB",
    psi_io,
    psi_mem,
    "0.75",
    f"{100 + n * 2}.00",
    net_dev,
    f"boot-{alias}",
    "dev 10000000 4000000 6000000 40% /",
]
time.sleep(0.02)
sys.stdout.buffer.write(("\0".join(fields) + "\0").encode())
'''


def percentile(values, q):
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, math.ceil(q * len(ordered)) - 1)]


def assert_no_fabricated_zero(screen_text: str):
    assert " 0.00%" not in screen_text, f"fabricated 0.00% detected:\n{screen_text}"
    assert " 0B/s" not in screen_text, f"fabricated 0B/s detected:\n{screen_text}"


def assert_key_budget(p95_ms: float, limit_ms: float = 100.0):
    assert p95_ms < limit_ms, f"p95 key latency {p95_ms:.2f} ms >= {limit_ms:.2f} ms"


def resize_pty(ui: Dashboard, cols: int, rows: int):
    fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
    ui.screen.resize(rows, cols)
    os.kill(ui.process.pid, signal.SIGWINCH)


def run_mixed_fleet_loss(binary: Path, seconds: int = 12):
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as tmp:
        root = Path(tmp)
        fake = root / "ssh"
        fake.write_text(f"#!{sys.executable} -S\n" + MIXED_FAKE_SSH)
        fake.chmod(0o700)

        hosts = [
            {"id": "local-linux", "label": "local-linux", "local": True},
            host("mac-alpha"),
            host("lossy-mac"),
            host("linux-beta"),
        ]
        collection = {
            "profile": "constrained",
            "retryBaseSeconds": 1,
            "retryMaxSeconds": 4,
            "retryMaxAttempts": 3,
            "sshReuse": True,
            "compact": True,
            "compression": True,
        }
        ui = Dashboard(
            binary,
            root,
            hosts,
            env={"TMPDIR": str(root)},
            mode="grid",
            columns=2,
            parallelism=2,
            refreshSeconds=1,
            timeoutSeconds=1,
            staleSeconds=6,
            slideSeconds=2,
            collection=collection,
        )
        proc = Path(f"/proc/{ui.process.pid}")
        key_latencies = []
        samples = []

        traffic = 0

        def drain(timeout=0.05, predicate=None):
            nonlocal traffic
            end = monotonic() + timeout
            if predicate:
                text = "\n".join(ui.screen.display)
                if predicate(text):
                    return monotonic(), text
            while monotonic() < end:
                if select.select([ui.master], [], [], max(0.0, end - monotonic()))[0]:
                    data = os.read(ui.master, 65536)
                    traffic += len(data)
                    ui.stream.feed(data)
                    text = "\n".join(ui.screen.display)
                    if predicate and predicate(text):
                        return monotonic(), text
            return None, "\n".join(ui.screen.display)

        def send_key_timed(key: bytes, predicate):
            sent = monotonic()
            os.write(ui.master, key)
            hit, text = drain(1.0, predicate)
            assert hit is not None, f"key {key!r} timed out; screen:\n{text}"
            key_latencies.append((hit - sent) * 1000.0)
            return text

        try:
            # 1. Initial Grid frame + warm-up.
            hit, text = drain(3.0, lambda t: "GRID 1/4" in t and "mac-alpha" in t)
            assert hit is not None, f"initial grid missing:\n{text}"
            # The right half holds the simulated hosts. The real local panel
            # can legitimately report zero pressure or network traffic.
            assert_no_fabricated_zero("\n".join(line[40:] for line in text.splitlines()))
            samples.append(dict(snapshot(proc), time=monotonic(), traffic=traffic))

            # Wait for 2nd poll so macOS & Linux hosts warm up, while lossy-mac drops and recovers.
            drain(3.5)
            samples.append(dict(snapshot(proc), time=monotonic(), traffic=traffic))

            # 2. Switch to Slideshow ('s'), navigate ('l'), pause (' '), unpause (' ').
            send_key_timed(b"s", lambda t: "SLIDE 1/4" in t and ">1 local-linux" in t)

            text = send_key_timed(b"l", lambda t: "SLIDE 2/4" in t and ">2 mac-alpha" in t)
            assert "io stall10s" in text and "--" in text, text
            assert_no_fabricated_zero(text)

            text = send_key_timed(b" ", lambda t: "SLIDE PAUSED 2/4" in t)
            drain(0.6)
            assert "SLIDE PAUSED 2/4" in "\n".join(ui.screen.display)
            text = send_key_timed(b" ", lambda t: "SLIDE 2/4" in t and "PAUSED" not in t)

            # 3. Resize stress across 120x40, 40x12, 32x16, <24x8, and back to 80x24.
            for cols, rows, expect in [
                (120, 40, "SLIDE 2/4"),
                (40, 12, "SLIDE 2/4"),
                (32, 16, "SLIDE 2/4"),
                (20, 6, "Resize 24x8  q quit"),
                (80, 24, "SLIDE 2/4"),
            ]:
                resize_pty(ui, cols, rows)
                drain(0.08)
                hit, text = drain(1.0, lambda t, e=expect: e in t)
                assert hit is not None, f"resize {cols}x{rows} failed; screen:\n{text}"

            # 4. Return to Grid ('g'), step through remaining hosts, and collect steady-state samples.
            send_key_timed(b"g", lambda t: "GRID 2/4" in t)
            end = monotonic() + seconds
            idx = 2
            while monotonic() < end:
                idx = (idx % 4) + 1
                send_key_timed(b"l", lambda t, i=idx: f"GRID {i}/4" in t)
                samples.append(dict(snapshot(proc), time=monotonic(), traffic=traffic))
                drain(0.4)

            # Verify lossy-mac reconnected and recovered after calls 2 and 3 failed.
            send_key_timed(b"s", lambda t: f"SLIDE {idx}/4" in t)
            while idx != 3:
                idx = (idx % 4) + 1
                send_key_timed(b"l", lambda t, i=idx: f"SLIDE {i}/4" in t)
            hit, text = drain(4.0, lambda t: ">3 lossy-mac" in t and ("OK" in t or "BACK" in t))
            assert hit is not None, f"lossy-mac did not recover:\n{text}"
            assert_no_fabricated_zero(text)
            samples.append(dict(snapshot(proc), time=monotonic(), traffic=traffic))
        finally:
            ui.close()

        calls = ui.calls()
        lossy_calls = [c for c in calls if c[2] == "lossy-mac"]
        assert len(lossy_calls) >= 4, f"expected >=4 calls for lossy-mac reconnect, got {len(lossy_calls)}"

        # Verify no catch-up poll bursts on healthy hosts (refresh=1s -> spacing >= 0.8s).
        for alias in ("mac-alpha", "linux-beta"):
            ts = [c[0] for c in calls if c[2] == alias]
            for a, b in zip(ts, ts[1:]):
                assert b - a >= 0.8, f"catch-up burst on {alias}: {b - a:.3f}s"

        p95_key_ms = percentile(key_latencies, 0.95)
        peak_rss_kib = max(s["peak"] for s in samples)
        max_children = max(s["children"] for s in samples)
        clk_tck = os.sysconf("SC_CLK_TCK")
        total_cpu_s = (samples[-1]["cpu"] - samples[0]["cpu"]) / clk_tck
        elapsed = samples[-1]["time"] - samples[0]["time"]
        cpu_core_pct = 100.0 * total_cpu_s / elapsed
        print("COUNTERS=" + json.dumps(dict(elapsed=elapsed, cpu_core_pct=100.0 * total_cpu_s / elapsed,
              traffic_bytes=samples[-1]["traffic"]-samples[0]["traffic"],
              p95_key_ms=p95_key_ms, peak_rss_kib=peak_rss_kib, max_children=max_children,
              child_cpu_seconds=(samples[-1]["child_cpu"] - samples[0]["child_cpu"]) / clk_tck,
              lossy_mac_calls=len(lossy_calls), key_samples=len(key_latencies))), flush=True)
        assert_key_budget(p95_key_ms, 100.0)
        assert peak_rss_kib < 32768, f"peak RSS {peak_rss_kib} KiB >= 32768 KiB"
        assert max_children <= 2, f"max_children {max_children} > 2"
        assert cpu_core_pct < 1.0, f"cpu_core_pct {cpu_core_pct:.2f}% >= 1.0%"


        return {
            "key_samples": len(key_latencies),
            "p95_key_ms": round(p95_key_ms, 2),
            "peak_rss_kib": peak_rss_kib,
            "cpu_core_pct": round(cpu_core_pct, 3),
            "max_children": max_children,
            "lossy_mac_calls": len(lossy_calls),
            "resizes_verified": ["120x40", "40x12", "32x16", "20x6", "80x24"],
        }


def run_known_bad_controls():
    controls = {}
    try:
        assert_no_fabricated_zero("  cpu           0.00% ")
    except AssertionError as exc:
        controls["fabricated_zero_control"] = str(exc).splitlines()[0]
    else:
        raise AssertionError("known-bad fabricated zero control did not fail")

    try:
        assert_key_budget(142.5, 100.0)
    except AssertionError as exc:
        controls["key_budget_control"] = str(exc)
    else:
        raise AssertionError("known-bad key budget control did not fail")
    return controls


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--seconds", type=int, default=12)
    args = parser.parse_args()

    result = run_mixed_fleet_loss(Path(args.binary), args.seconds)
    controls = run_known_bad_controls()
    print("MIXED_FLEET_LOSS=" + json.dumps(result), flush=True)
    print("KNOWN_BAD_CONTROLS=" + json.dumps(controls), flush=True)


if __name__ == "__main__":
    main()
