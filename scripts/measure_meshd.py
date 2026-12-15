#!/usr/bin/env python3
"""Measure meshd's scoped TCP publisher inside an isolated Linux network namespace."""

import argparse
import json
import os
import socket
import struct
import subprocess
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path


def counters(pid):
    stat = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    status = Path(f"/proc/{pid}/status").read_text().splitlines()
    rss = int(next(line for line in status if line.startswith("VmRSS:")).split()[1])
    network = Path("/proc/net/dev").read_text().splitlines()
    loopback = int(next(line.split(":", 1)[1].split()[0]
                        for line in network if line.split(":", 1)[0].strip() == "lo"))
    return int(stat[11]) + int(stat[12]), rss, loopback


def cli(binary, env, *args):
    return subprocess.run([binary, *args], env=env, check=True, capture_output=True, timeout=2)


def wait_listening(binary, env, worker, expected):
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        if worker.poll() is not None:
            raise RuntimeError("meshd exited before accepting clients")
        state = json.loads(cli(binary, env, "status", "--json").stdout)
        if state["state"] == "running" and ("listen" in state) == expected:
            return state.get("listen")
        time.sleep(0.02)
    raise RuntimeError("meshd never entered the expected listening state")


def exchange(stream, channel):
    request = b"next\n"
    stream.sendall(request)
    response = channel.readline(16_386)
    if not response.endswith(b"\n"):
        raise RuntimeError("meshd did not return a bounded complete snapshot")
    frame = json.loads(response)
    if frame.get("version") != 1 or frame["providers"]["ops-mon"]["cpu_percent"] != 30:
        raise RuntimeError("unexpected fixture snapshot")
    return len(request), len(response), frame["seq"]


def measure(binary, count, samples, cadence_ms, extra, challenge):
    with tempfile.TemporaryDirectory(prefix="mesh-measure-") as directory, ExitStack() as cleanup:
        root = Path(directory)
        fixture = root / "ops-mon.json"
        fixture.write_text('{"age_ms":0,"cpu_percent":30}\n')
        env = os.environ | {"XDG_RUNTIME_DIR": directory}
        command = [
            binary, "run", "--fixture-dir", directory, "--fixture-interval-ms", str(cadence_ms),
        ]
        if count:
            command += ["--listen", "lo=127.0.0.1:0"]
        if challenge:
            command += ["--listen", "mesh-load=198.18.0.1:0"]
        with subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL) as worker:
            try:
                listening = wait_listening(binary, env, worker, bool(count))
                initial = counters(worker.pid)
                peers = []
                latest = []
                totals = [[0, 0] for _ in range(count)]
                startup = []
                if listening:
                    host, port = listening.rsplit(":", 1)
                    for _ in range(count):
                        stream = cleanup.enter_context(socket.create_connection((host, int(port)), timeout=2))
                        channel = cleanup.enter_context(stream.makefile("rb"))
                        peers.append((stream, channel))
                        sent, received, sequence = exchange(stream, channel)
                        startup.append({"request_bytes": sent, "response_bytes": received})
                        latest.append(sequence)
                slow = None
                if challenge:
                    slow = cleanup.enter_context(socket.create_connection((host, int(port)), timeout=2))
                    slow.sendall(b"next\n")
                removed = False
                before = counters(worker.pid)
                peak_rss = before[1]
                start = time.monotonic()
                for index in range(samples):
                    deadline = start + (index + 1) * cadence_ms / 1000
                    time.sleep(max(0, deadline - time.monotonic()))
                    if challenge and index == samples // 2:
                        slow.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
                        slow.close()
                        subprocess.run(
                            ["ip", "address", "del", "198.18.0.1/24", "dev", "mesh-load"],
                            check=True, timeout=2,
                        )
                        removed = True
                    for stream, _ in peers:
                        stream.sendall(b"next\n")
                    for i, (_, channel) in enumerate(peers):
                        response = channel.readline(16_386)
                        if not response.endswith(b"\n"):
                            raise RuntimeError("healthy peer stalled")
                        frame = json.loads(response)
                        if frame["seq"] <= latest[i] or frame["providers"]["ops-mon"]["cpu_percent"] != 30:
                            raise RuntimeError("healthy peer did not receive a current fixture sample")
                        latest[i] = frame["seq"]
                        totals[i][0] += 5
                        totals[i][1] += len(response)
                    peak_rss = max(peak_rss, counters(worker.pid)[1])
                load = counters(worker.pid)
                duration = time.monotonic() - start
                if extra and peers:
                    with socket.create_connection((host, int(port)), timeout=2) as control:
                        control.sendall(b"x" * extra + b"\n")
                        control.recv(128)
                after = counters(worker.pid)
                if extra and peers and after[2] - load[2] < extra:
                    raise RuntimeError("loopback counter missed injected application traffic")
                if not peers and after[2] != before[2]:
                    raise RuntimeError("an inactive daemon produced unexpected loopback traffic")
                if removed:
                    deadline = time.monotonic() + 2
                    while time.monotonic() < deadline:
                        state = json.loads(cli(binary, env, "status", "--json").stdout)
                        listeners = {item["interface"]: item["listening"] for item in state["listeners"]}
                        if listeners == {"lo": True, "mesh-load": False} and state["state"] == "degraded":
                            break
                        time.sleep(0.02)
                    else:
                        raise RuntimeError("meshd retained the removed publisher")
                cli(binary, env, "stop")
                worker.wait(timeout=2)
                if (root / "ndu" / "meshd.sock").exists() or (root / "ndu" / "meshd-control.sock").exists():
                    raise RuntimeError("meshd left a process endpoint behind")
            finally:
                if worker.poll() is None:
                    worker.kill()
                    worker.wait(timeout=2)
    return {
        "peers": count,
        "fixture_samples_per_peer": samples if count else 0,
        "fixture_period_ms": cadence_ms,
        "observed_seconds": round(duration, 3),
        "slow_reader_abort_and_interface_removal": removed,
        "daemon_cpu_seconds": round((load[0] - before[0]) / os.sysconf("SC_CLK_TCK"), 4),
        "daemon_peak_rss_kib": peak_rss,
        "startup_application_bytes": startup,
        "startup_loopback_rx_bytes": before[2] - initial[2],
        "steady_application_bytes_per_peer": [
            {"request": sent, "response": received} for sent, received in totals
        ],
        "steady_loopback_rx_bytes": load[2] - before[2],
        "extra_application_bytes": extra if count else 0,
        "extra_observed_loopback_rx_bytes": after[2] - load[2],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda value: str(Path(value).resolve()))
    parser.add_argument("--samples", type=int, default=20)
    parser.add_argument("--cadence-ms", type=int, default=100)
    parser.add_argument("--known-extra-bytes", type=int, default=0)
    parser.add_argument("--challenge", action="store_true",
                        help="stall and reset an extra reader, then remove the fixture link")
    args = parser.parse_args()
    if args.challenge:
        original = os.environ.get("NDU_MESHD_BASE_NET_NS")
        current = str(Path("/proc/self/ns/net").readlink())
        if not original or original == current:
            parser.error("--challenge requires the disposable namespace and baseline marker in docs/meshd.md")
    if not 2 <= args.samples <= 1000 or not 20 <= args.cadence_ms <= 5000:
        parser.error("samples or cadence outside supported bounds")
    if not 0 <= args.known_extra_bytes <= 4096:
        parser.error("extra traffic outside supported bounds")
    print(json.dumps([
        measure(args.binary, count, args.samples, args.cadence_ms, args.known_extra_bytes,
                args.challenge and count == 4)
        for count in (0, 1, 4)
    ], indent=2))


if __name__ == "__main__":
    main()
