#!/usr/bin/env python3
"""Repeat the Linux handoff with pinned Ops Man trial helpers and real binaries."""

import argparse
from contextlib import ExitStack
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import signal
import socket
import uuid
import subprocess
import sys
import tempfile
import time


def main():
    def interrupted(_signal, _frame):
        raise TimeoutError("handoff trial interrupted")

    signal.signal(signal.SIGTERM, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ops_man_checkout", type=Path)
    for name in ("ops_man", "meshd", "resource_copd", "rcop", "old_ops_man"):
        parser.add_argument(name, type=lambda path: Path(path).resolve(strict=True))
    args = parser.parse_args()
    scripts = args.ops_man_checkout.resolve(strict=True) / "scripts"
    sys.path.insert(0, str(scripts))
    spec = importlib.util.spec_from_file_location("pinned_p14", scripts / "check_p14_live.py")
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    paths = ("ops_man", "meshd", "resource_copd", "rcop", "old_ops_man")
    digests = {name: hashlib.sha256(getattr(args, name).read_bytes()).hexdigest() for name in paths}
    with tempfile.TemporaryDirectory(prefix="handoff-") as tmp:
        base = Path(tmp)
        viewer_root = base / "view"
        viewer_root.mkdir(mode=0o700)
        viewer = helper.trial(args, viewer_root)
        cost_root = base / "cost"
        cost_root.mkdir(mode=0o700)
        cost = measure(args, helper, cost_root)
    assert digests == {
        name: hashlib.sha256(getattr(args, name).read_bytes()).hexdigest() for name in paths
    }, "trial binaries changed"
    print(json.dumps({"binaries": digests, "viewers": viewer, "cost": cost}, indent=2))


def process_cost(proc):
    root = Path(f"/proc/{proc.pid}")
    parts = (root / "stat").read_text().rsplit(")", 1)[1].split()
    return {
        "cpu_ticks": int(parts[11]) + int(parts[12]),
        "rss_bytes": int(parts[21]) * os.sysconf("SC_PAGE_SIZE"),
        "fds": len(list((root / "fd").iterdir())),
        "children": len((root / "task" / str(proc.pid) / "children").read_text().split()),
    }


def measure(args, helper, root):
    passive = root / "rcop.sock"
    producer = root / "producer.sock"
    observer = root / "ndu/meshd.sock"
    env = dict(os.environ, HOME=str(root), XDG_RUNTIME_DIR=str(root),
               XDG_DATA_HOME=str(root / "data"), XDG_CONFIG_HOME=str(root / "config"),
               XDG_STATE_HOME=str(root / "state"), NDU_MESHD_SOCKET=str(observer))

    def rpc(command):
        return json.loads(subprocess.check_output(
            [args.rcop, command, "--socket", passive, "--json"], env=env, timeout=4))

    with ExitStack() as stack:
        log = stack.enter_context((root / "daemons.log").open("wb"))

        def start(*argv):
            proc = subprocess.Popen(argv, env=env, stdout=log, stderr=log)
            stack.callback(helper.stop, proc)
            return proc

        def start_rcop(endpoint=None):
            flags = [] if endpoint is None else ["--mesh", "--mesh-socket", endpoint]
            daemon = start(args.resource_copd, "--disable-governor", "--socket", passive,
                           "--incidents-dir", root / "incidents", "--sample-interval-ms", "5000",
                           *flags)
            helper.until(passive.exists, "Resource Cop socket missing")
            return daemon

        mesh = start(args.meshd, "run", "--persistent", "--resource-cop-ingress", producer)
        helper.until(observer.exists, "observer socket missing")
        observations = {}

        def readiness():
            output = subprocess.run([args.ops_man, "--mesh", "--json"], env=env,
                                    capture_output=True, timeout=5)
            result = json.loads(output.stdout)
            for row in result.get("data", {}).get("peers", []):
                if row["providers"]["resource-cop"]["availability"] == "fresh":
                    return row
            return None

        def measurement(label, seconds=15):
            times = []
            readings = []
            for index in range(seconds + 1):
                due = time.monotonic() if index == 0 else times[0] + index
                time.sleep(max(0, due - time.monotonic()))
                times.append(time.monotonic())
                info = rpc("status")
                sample = info["cost_telemetry"]
                assert sample["daemon"]["upstream_sampler_count"] == 1
                assert sample["exporter"]["worker_count"] <= 1
                assert sample["exporter"]["queue_depth"] <= 1
                assert info["governor_level"] == "L0_HEALTHY"
                assert not info["active_leases"]
                assert rpc("snapshot")["capacity"]["lease_count"] == 0
                readings.append((sample, process_cost(mesh)))
            print(f"{label} cost window complete", file=sys.stderr, flush=True)
            observations[label] = {
                "elapsed_s": round(times[-1] - times[0], 3),
                "samples": len(times),
                "first": readings[0],
                "last": readings[-1],
                "exporter_max_queue_depth": max(row[0]["exporter"]["queue_depth"] for row in readings),
                "max_mesh_rss_bytes": max(row[1]["rss_bytes"] for row in readings),
            }

        baseline = start_rcop()
        assert readiness() is None, "disabled provider appeared fresh"
        measurement("disabled")
        helper.stop(baseline)

        old_endpoint = start_rcop(observer)
        assert readiness() is None, "old viewer endpoint fed the sampler"
        helper.stop(old_endpoint)

        daemon = start_rcop(producer)
        helper.until(readiness, "actual exporter was unavailable", seconds=20)
        measurement("enabled_idle")
        # Count raw payload bytes, independent of the viewer's parsed reports.
        with socket.socket(socket.AF_UNIX) as wire:
            wire.settimeout(12)
            wire.connect(str(observer))
            client = str(uuid.uuid4())
            request = {"version": 1, "op": "subscribe", "client": client,
                       "capabilities": ["ops-man.inspect"]}
            wire.sendall(json.dumps(request).encode() + b"\n")
            with wire.makefile("rb") as reader:
                ack = json.loads(reader.readline(16385))
                assert ack["decision"] == "accept" and ack["client"] == client
                frames = [reader.readline(16385) for _ in range(3)]
        decoded = [json.loads(frame) for frame in frames]
        assert all("resource-cop" in row["providers"] for row in decoded)
        assert [row["seq"] for row in decoded] == list(
            range(decoded[0]["seq"], decoded[0]["seq"] + len(decoded))
        )
        observations["wire"] = {"bytes": [len(frame) for frame in frames],
                                "seq": [row["seq"] for row in decoded],
                                "age_ms": [row["providers"]["resource-cop"]["age_ms"]
                                           for row in decoded]}
        with helper.terminal(args.ops_man, (220, 40), fixture=None, flags=("--mesh",), **env) as first:
            first.wait("rc:OK", timeout=12)
            with helper.terminal(args.ops_man, (220, 40), fixture=None, flags=("--mesh",), **env) as second:
                second.wait("rc:OK", timeout=12)
                measurement("dual_viewers")
                helper.stop(mesh)
                assert first.process.poll() is None and second.process.poll() is None
                for _ in range(19):
                    assert rpc("snapshot")["capacity"]["lease_count"] == 0
                    time.sleep(5)
                outage = rpc("status")["cost_telemetry"]
                assert outage["exporter"]["exported_frames"] >= 1
                assert outage["exporter"]["connect_failures"] >= 1
                assert outage["exporter"]["queue_depth"] <= 1
                observations["observer_outage"] = outage
                mesh = start(args.meshd, "run", "--persistent", "--resource-cop-ingress", producer)
                helper.until(readiness, "exporter did not reconnect", seconds=60)
                first.wait("rc:OK", timeout=12)
                second.wait("rc:OK", timeout=12)
                measurement("recovery")
                helper.exit_viewer(second)
            helper.exit_viewer(first)
        helper.stop(daemon)
        # meshd and independent IPC stay live while the provider record expires.
        helper.until(lambda: readiness() is None, "provider remained fresh", seconds=80)
        daemon = start_rcop(producer)
        helper.until(readiness, "replacement Resource Cop failed to publish", seconds=30)
        measurement("producer_restart")
        helper.stop(daemon)
        helper.stop(mesh)
        assert all(not path.exists() for path in (passive, producer, observer))
    return {"proc_ticks_per_s": os.sysconf("SC_CLK_TCK"), "windows": observations}


if __name__ == "__main__":
    main()
