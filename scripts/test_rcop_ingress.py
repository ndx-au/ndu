#!/usr/bin/env python3
"""Linux smoke of real Resource Cop and meshd with two protocol test clients.

Pass exact-revision meshd, resource-copd and rcop paths. This smoke checks
source projection and recovery. Ops Man still needs separate qualification.
"""
import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import uuid

REQUEST = {"version": 1, "op": "subscribe", "capabilities": ["ops-man.inspect"]}


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise


def ready(path, process):
    deadline = time.monotonic() + 10
    while not path.exists():
        assert process.poll() is None, f"process stopped: {process.returncode}"
        assert time.monotonic() < deadline, f"{path.name} never appeared"
        time.sleep(0.02)


def subscribe(stack, path):
    client = stack.enter_context(socket.socket(socket.AF_UNIX))
    client.settimeout(8)
    client.connect(str(path))
    identity = str(uuid.uuid4())
    client.sendall((json.dumps(dict(REQUEST, client=identity)) + "\n").encode())
    reader = stack.enter_context(client.makefile("rb"))
    ack = json.loads(reader.readline(16385))
    assert ack["op"] == "subscribed" and ack["client"] == identity
    assert ack["results"]["ops-man.inspect"] == "supported"
    return reader


def samples(readers):
    raw = [reader.readline(16385) for reader in readers]
    assert all(0 < len(line) < 16385 and line.endswith(b"\n") for line in raw)
    frames = [json.loads(line) for line in raw]
    assert frames[0] == frames[1], "viewers got different sampler frames"
    return frames[0], sum(map(len, raw))


def proc_cost(process):
    stat = Path(f"/proc/{process.pid}/stat").read_text().rsplit(")", 1)[1].split()
    fields = dict(line.split(":", 1) for line in Path(f"/proc/{process.pid}/status").read_text().splitlines())
    return {"cpu_ticks": int(stat[11]) + int(stat[12]),
            "rss_kib": int(fields["VmRSS"].split()[0]),
            "fds": len(list(Path(f"/proc/{process.pid}/fd").iterdir()))}


def trial(args, root):
    env = dict(os.environ, XDG_RUNTIME_DIR=str(root), XDG_DATA_HOME=str(root / "data"),
               XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state"))
    producer = root / "producer.sock"
    passive = root / "rcop.sock"
    viewer = root / "ndu/meshd.sock"

    with ExitStack() as stack:
        logs = stack.enter_context((root / "trial.log").open("wb"))

        def start(argv):
            process = subprocess.Popen(argv, env=env, stdout=logs, stderr=logs)
            stack.callback(stop, process)
            return process

        def start_rcop(export):
            command = [str(args.resource_copd), "--disable-governor", "--socket", str(passive),
                       "--incidents-dir", str(root / "incidents"), "--sample-interval-ms", "5000"]
            if export:
                command += ["--mesh", "--mesh-socket", str(viewer if args.old_socket else producer)]
            process = start(command)
            ready(passive, process)
            return process

        def snapshot():
            return json.loads(subprocess.check_output([
                str(args.rcop), "--socket", str(passive), "snapshot", "--json"
            ], env=env, timeout=5))

        base = start_rcop(False)
        assert snapshot()["capacity"]["lease_count"] == 0
        start_cost = proc_cost(base)
        time.sleep(6)
        baseline = [start_cost, proc_cost(base)]
        stop(base)
        assert not passive.exists()

        mesh = start([str(args.meshd), "run", "--persistent", "--resource-cop-ingress", str(producer)])
        ready(viewer, mesh)
        rcop = start_rcop(True)
        time.sleep(6)
        costs = {"resource_cop_baseline": baseline, "resource_cop_enabled_idle": proc_cost(rcop),
                 "meshd_enabled_idle": proc_cost(mesh)}
        readers = [subscribe(stack, viewer), subscribe(stack, viewer)]
        received = []
        for _ in range(4):
            frame, wire = samples(readers)
            provider = frame["providers"].get("resource-cop")
            if provider is not None:
                assert set(provider) <= {"age_ms", "pressure"}
                assert provider["age_ms"] <= 15_000
                received.append([frame["seq"], provider["age_ms"], wire])
        assert len(received) >= 3, "live Resource Cop readings missing"
        assert all(b[0] == a[0] + 1 for a, b in zip(received, received[1:]))
        assert snapshot()["capacity"]["lease_count"] == 0
        costs.update(resource_cop_two_viewers=proc_cost(rcop), meshd_two_viewers=proc_cost(mesh))
        # After the real producer stops, its last age must increase and expire.
        stop(rcop)
        last = None
        expired = False
        for _ in range(15):
            frame, _ = samples(readers)
            provider = frame["providers"].get("resource-cop")
            if provider is None:
                expired = True
                break
            age = provider["age_ms"]
            assert last is None or age > last, "disconnected producer refreshed"
            last = age
        assert expired, "stale producer never expired"
        rcop = start_rcop(True)
        for _ in range(5):
            frame, _ = samples(readers)
            if frame["providers"].get("resource-cop", {}).get("age_ms", 60_001) < 15_000:
                break
        else:
            raise AssertionError("new producer session did not recover")
        assert snapshot()["capacity"]["lease_count"] == 0
        costs.update(resource_cop_recovery=proc_cost(rcop), meshd_recovery=proc_cost(mesh))
        stop(rcop)
        stop(mesh)
        assert not any(path.exists() for path in [producer, passive, viewer]), "owned socket leaked"
        return {"cpu_clock_ticks_per_second": os.sysconf("SC_CLK_TCK"), "costs": costs,
                "two_viewer_frames_seq_age_ms_bytes": received, "expiry": expired}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["meshd", "resource_copd", "rcop"]:
        parser.add_argument(name, type=Path)
    parser.add_argument("--old-socket", action="store_true", help="known-bad destination control")
    args = parser.parse_args()
    for name in ["meshd", "resource_copd", "rcop"]:
        setattr(args, name, getattr(args, name).resolve(strict=True))
    def digests():
        return {
            name: hashlib.sha256(getattr(args, name).read_bytes()).hexdigest()
            for name in ["meshd", "resource_copd", "rcop"]
        }

    pinned = digests()
    with tempfile.TemporaryDirectory(prefix="p11-") as directory:
        evidence = trial(args, Path(directory))
    assert digests() == pinned, "a pinned executable changed during the trial"
    evidence["sha256"] = pinned
    print(json.dumps(evidence, indent=2))


if __name__ == "__main__":
    main()
