#!/usr/bin/env python3
"""Verify packaged meshd with isolated sockets and a wall-clock impairment relay."""

import argparse
import concurrent.futures
import copy
import hashlib
import json
import os
import socket
import subprocess
import sys
import threading
import time
from collections import Counter
from contextlib import ExitStack, contextmanager
from pathlib import Path

from decode import MAX_FRAME_BYTES, decode_summary_frame
from fake_peer import compute_backoff_sequence, load_limits
from impairment import (
    CADENCE_MS, DIRECTIONS, PACKET_BYTES, PROFILES, encoded, load_profiles, loss_generator,
    percentiles, require, scenario_profile, strict_json,
)
from packaged_fleet import wait_for

ROOT = Path(__file__).resolve().parent
OBSERVATION_S = 225
PROVIDERS = {
    "ops-mon": {"age_ms": 0, "cpu_percent": 17.0},
    "resource-cop": {"age_ms": 0, "pressure": "normal"},
    "sleepi": {"age_ms": 0, "awake": 2, "asleep": 3},
}


def ms(seconds):
    return round(seconds * 1000)


class Relay:
    """Forward shaped payload chunks through actual UDP loopback sockets."""

    def __init__(self, context, path, direction, settings, seed):
        self.settings = settings
        self.loss = loss_generator(seed, path, direction)
        self.send = context.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
        self.receive = context.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
        self.receive.bind(("127.0.0.1", 0))
        self.receive.settimeout(2)
        self.send.connect(self.receive.getsockname())
        self.counters = Counter()

    def packet(self, chunk):
        start = time.monotonic()
        self.send.send(chunk)
        arrived = self.receive.recv(PACKET_BYTES)
        time.sleep(max(0, start + len(chunk) * 8 / (1000 * self.settings["rate_kbit_s"]) - time.monotonic()))
        require(arrived == chunk, "relay packet contents changed")
        self.counters["attempted_bytes"] += len(chunk)
        return arrived

    def transfer(self, raw):
        result = []
        for offset in range(0, len(raw), PACKET_BYTES):
            chunk = raw[offset:offset + PACKET_BYTES]
            arrived = self.packet(chunk)
            self.counters["original_packets"] += 1
            selected = next(self.loss)
            if self.settings["loss_percent"] and selected:
                self.counters["dropped_packets"] += 1
                time.sleep(self.settings["rtt_ms"] / 1000)
                arrived = self.packet(chunk)
                self.counters["retry_bytes"] += len(chunk)
            result.append(arrived)
        time.sleep(self.settings["rtt_ms"] / 2000)
        self.counters["forwarded_bytes"] += len(raw)
        return b"".join(result)


def process_snapshot(pid):
    stat = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    status = Path(f"/proc/{pid}/status").read_text().splitlines()
    return int(stat[11]) + int(stat[12]), int(next(line.split()[1] for line in status if line.startswith("VmRSS:")))


def interfaces():
    output = {}
    for line in Path("/proc/net/dev").read_text().splitlines()[2:]:
        name, raw = line.split(":", 1)
        values = raw.split()
        output[name.strip()] = (int(values[0]), int(values[8]))
    return output


def delta(old, new):
    return {name: {"rx": values[0] - old[name][0], "tx": values[1] - old[name][1]}
            for name, values in new.items() if name in old}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


@contextmanager
def watch_discovery():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("0.0.0.0", 5353))
        listener.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP,
                            socket.inet_aton("224.0.0.251") + socket.inet_aton("127.0.0.1"))
        listener.settimeout(0.1)
        stop = threading.Event()
        counts = Counter()

        def capture():
            while not stop.is_set():
                try:
                    raw, _ = listener.recvfrom(65_536)
                except TimeoutError:
                    continue
                counts["udp_payload_bytes"] += len(raw)
                counts["datagrams"] += 1

        worker = threading.Thread(target=capture)
        worker.start()
        try:
            yield counts
        finally:
            stop.set()
            worker.join(timeout=2)
            require(not worker.is_alive(), "discovery reader survived cleanup")


@contextmanager
def publish_fixtures(directory):
    stop = threading.Event()
    failures = []

    def publish():
        try:
            while not stop.wait(1):
                for tool, record in PROVIDERS.items():
                    pending = directory / f".{tool}.new"
                    pending.write_bytes(encoded(record))
                    pending.replace(directory / f"{tool}.json")
        except OSError as error:
            failures.append(error)

    worker = threading.Thread(target=publish)
    worker.start()
    try:
        yield
    finally:
        stop.set()
        worker.join(timeout=2)
        require(not worker.is_alive(), "fixture provider survived cleanup")
        if failures:
            raise failures[0]


class Viewer:
    def __init__(self, stack, tool, path, settings, seed, address):
        self.tool, self.path, self.settings, self.seed, self.address = tool, path, settings, seed, address
        self.stream = None
        self.reader = None
        self.relays = {direction: Relay(stack, path, direction, settings, seed) for direction in DIRECTIONS}
        self.samples = []
        self.retries = []
        self.last = -1
        stack.callback(self.close)

    def close(self):
        if self.reader is not None:
            self.reader.close()
            self.reader = None
        if self.stream is not None:
            self.stream.close()
            self.stream = None

    def sample(self, seek, start):
        if self.stream is None:
            self.stream = socket.create_connection(self.address, timeout=3)
            self.reader = self.stream.makefile("rb")
        self.stream.sendall(self.relays["request"].transfer(b"next\n"))
        raw = self.reader.readline(MAX_FRAME_BYTES + 2)
        received = time.monotonic()
        require(raw.endswith(b"\n"), "incomplete packaged summary")
        raw = self.relays["response"].transfer(raw)
        decoded, meta = decode_summary_frame(raw)
        frame = strict_json(raw)
        require(meta["seq"] > self.last, "packaged stream delivered stale or duplicate data")
        self.last = meta["seq"]
        frame_input = {"local": frame, "mesh": frame, "viewer_mesh_allowed": {self.tool: True}}
        payload = subprocess.check_output(
            [sys.executable, "-B", ROOT / "fleet_fixture.py", "view", self.tool],
            input=encoded(frame_input), timeout=2,
        )
        view = strict_json(payload)
        require(view["origin"] == "mesh" and view["viewer"] == self.tool and view["summary"] == decoded
                and set(decoded["values"]) == set(PROVIDERS), "viewer failed to inspect the full mesh snapshot")
        if seek:
            observed = time.monotonic()
            relay_age = ms(observed - received)
            provider_ages = {
                name: record["age_ms"] + relay_age for name, record in frame["providers"].items()
            }
            self.samples.append({
                "tick": seek, "received_ms": ms(observed - start), "sequence": meta["seq"],
                "session": meta["session"], "age_ms": max(provider_ages.values()),
                "provider_ages_ms": provider_ages,
            })

    def run(self, start):
        outage = self.settings["outage"]
        step = CADENCE_MS / 1000
        for tick in range(1, round(OBSERVATION_S / step)):
            if self.samples and self.samples[-1]["tick"] >= tick:
                continue
            time.sleep(max(0, start + tick * step - time.monotonic()))
            if outage is not None and self.path == outage["path"] and tick * CADENCE_MS == outage["start_ms"]:
                self.close()
                restored = start + (outage["start_ms"] + outage["duration_ms"]) / 1000
                for delay in compute_backoff_sequence(self.seed, 16):
                    time.sleep(delay / 1000)
                    now = time.monotonic()
                    self.retries.append({"delay_ms": delay, "attempt_ms": ms(now - start), "suppressed": now < restored})
                    if now >= restored:
                        self.sample(int((now - start) / step), start)
                        break
            else:
                self.sample(tick, start)

    def counters(self):
        return {direction: dict(relay.counters) for direction, relay in self.relays.items()}


def check(report):
    profile = report["profile"]
    settings = scenario_profile(load_profiles(PROFILES), profile)
    require(report["settings"] == settings and report["cadence_ms"] == CADENCE_MS
            and report["evidence"] == "isolated-packaged-process"
            and report["elapsed_ms"] >= OBSERVATION_S * 1000 - 150, "packaged workload mismatch")
    require(report["pending_workers"] == 0 and not report["residual_endpoints"], "owned worker or endpoint remained")
    require(report["unrelated_worker_preserved"] is True, "unrelated worker was stopped")
    require(report["fixture_before"] == report["fixture_after"], "provider fixture changed")
    require(not any(report["steady_interfaces"]["p08-unused"].values()), "traffic on unselected interface")
    if profile == "disabled":
        require(not report["viewers"] and not any(report["steady_interfaces"]["lo"].values())
                and not report["discovery"].get("datagrams"), "disabled daemon emitted traffic")
        return
    require(report["discovery"].get("datagrams", 0) > 0, "opted-in discovery produced no measured packets")
    require(set(report["viewers"]) == {"ops-mon", "ops-man"}, "independent fixture viewer missing")
    for viewer in report["viewers"].values():
        rows = viewer["samples"]
        require(rows and all(right["sequence"] > left["sequence"]
                             for left, right in zip(rows, rows[1:])), "packaged stream delivered stale or duplicate data")
        stale_after = load_limits()["stale_after_ms"]
        for row in rows:
            ages = row["provider_ages_ms"]
            require(set(ages) == set(PROVIDERS), "packaged stream missing provider age evidence")
            require(all(type(age) is int and 0 <= age <= stale_after for age in ages.values()),
                    "packaged stream delivered stale provider data")
            require(row["age_ms"] == max(ages.values()), "packaged stream provider age summary mismatch")
        for direction in DIRECTIONS:
            data = viewer["steady_relay"][direction]
            require(data.get("forwarded_bytes", 0) > 0 and
                    data["attempted_bytes"] == data["forwarded_bytes"] + data.get("retry_bytes", 0),
                    "relay byte accounting mismatch")
    if profile == "constrained":
        outage = settings["outage"]
        down, restored = outage["start_ms"], outage["start_ms"] + outage["duration_ms"]
        impaired = report["viewers"]["ops-man"]
        healthy = report["viewers"]["ops-mon"]
        prior = [row for row in impaired["samples"] if row["received_ms"] < down]
        after = [row for row in impaired["samples"] if row["received_ms"] >= restored]
        require(prior and after and not any(down + 1000 <= row["received_ms"] < restored for row in impaired["samples"]),
                "missing packaged recovery or impaired delivery during outage")
        limit = load_limits()["reconnect_cap_ms"] + 2 * CADENCE_MS
        recovery = after[0]["received_ms"] - restored
        require(recovery <= limit and report["recovery_ms"] == recovery,
                "packaged recovery exceeded reconnect bound or report mismatch")
        elapsed_samples = (after[0]["received_ms"] - prior[-1]["received_ms"]) // CADENCE_MS
        require(after[0]["sequence"] - prior[-1]["sequence"] >= elapsed_samples - 2,
                "packaged recovery replayed an older snapshot")
        during = [row["received_ms"] for row in healthy["samples"] if down <= row["received_ms"] < restored]
        require(during and max(b - a for a, b in zip([down, *during], [*during, restored])) <= 15_000,
                "healthy packaged viewer stopped advancing")
        attempts = impaired["reconnect_attempts"]
        expected = compute_backoff_sequence(report["seed"], len(attempts))
        require(len(attempts) > 1 and all(item["suppressed"] for item in attempts[:-1])
                and not attempts[-1]["suppressed"] and [item["delay_ms"] for item in attempts] == expected,
                "packaged reconnect schedule mismatch")


def observe(args):
    baseline = os.environ.get("NDU_P08_BASE_NET_NS")
    require(baseline and str(Path("/proc/self/ns/net").readlink()) != baseline,
            "packaged run requires a disposable network namespace")
    require({"lo", "p08-unused"} <= set(interfaces()), "missing isolated fixture interfaces")
    settings = scenario_profile(load_profiles(PROFILES), args.profile)
    manifest = strict_json(args.manifest.read_bytes())
    daemon_hash = digest(args.meshd)
    target = "linux-" + os.uname().machine
    require(bool(manifest["signature"]) and manifest["meshd"]["targets"][target]["sha256"] == f"sha256:{daemon_hash}",
            "installed meshd does not match the signed fixture manifest pin")
    args.runtime.mkdir(mode=0o700)
    data = args.runtime / "provider-fixtures"
    data.mkdir()
    for tool, record in PROVIDERS.items():
        (data / f"{tool}.json").write_bytes(encoded(record))
    hashes = {path.name: digest(path) for path in data.iterdir()}
    private = {name: args.runtime / name for name in ("home", "config", "data", "state", "cache")}
    for path in private.values():
        path.mkdir()
    env = os.environ | {
        "HOME": str(private["home"]), "XDG_CONFIG_HOME": str(private["config"]),
        "XDG_DATA_HOME": str(private["data"]), "XDG_STATE_HOME": str(private["state"]),
        "XDG_CACHE_HOME": str(private["cache"]), "XDG_RUNTIME_DIR": str(args.runtime),
    }
    initial = interfaces()
    active = args.profile != "disabled"
    report_viewers = {}
    with ExitStack() as stack:
        def manage(action):
            return subprocess.check_output([args.meshd, action, "--json"], env=env, timeout=3)

        sentinel = stack.enter_context(subprocess.Popen(["sleep", str(OBSERVATION_S + 60)]))
        stack.callback(lambda: sentinel.poll() is None and sentinel.terminate())
        initial_status = strict_json(manage("status"))
        require(initial_status["state"] != "running" and "listen" not in initial_status,
                "installed meshd activated on a status query")
        viewers = {}
        discovery = Counter()
        daemon = None
        if active:
            stack.enter_context(publish_fixtures(data))
            discovery = stack.enter_context(watch_discovery())
            command = [args.meshd, "run", "--persistent", "--fixture-dir", data,
                       "--fixture-interval-ms", str(CADENCE_MS), "--listen", "lo=127.0.0.1:0", "--lan"]
            daemon = stack.enter_context(subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL))

            def cleanup():
                if daemon.poll() is None:
                    daemon.kill()
                    daemon.wait(timeout=3)

            stack.callback(cleanup)
            address = wait_for(lambda: strict_json(manage("status")).get("listen"), "installed daemon did not publish TCP")
            host, port = address.rsplit(":", 1)
            for tool, path in (("ops-mon", "healthy"), ("ops-man", "impaired")):
                viewers[tool] = Viewer(stack, tool, path, settings, args.seed, (host, int(port)))
                viewers[tool].sample(0, 0)
        startup = {tool: viewer.counters() for tool, viewer in viewers.items()}
        startup_discovery = dict(discovery)
        iface_start = interfaces()
        cpu_initial, peak_rss = process_snapshot(daemon.pid) if active else (None, None)
        start = time.monotonic()
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            tasks = [pool.submit(viewer.run, start) for viewer in viewers.values()]
            while time.monotonic() - start < OBSERVATION_S:
                for task in tasks:
                    if task.done():
                        task.result()
                if active:
                    _, rss = process_snapshot(daemon.pid)
                    peak_rss = max(peak_rss, rss)
                time.sleep(0.25)
            for task in tasks:
                task.result(timeout=5)
        elapsed = ms(time.monotonic() - start)
        iface_end = interfaces()
        steady_discovery = dict(discovery - Counter(startup_discovery))
        cpu_end = process_snapshot(daemon.pid)[0] if active else None
        if active:
            subprocess.run([args.meshd, "stop"], env=env, timeout=3, check=True, capture_output=True)
            require(daemon.wait(timeout=5) == 0, "installed daemon failed to stop")
        unrelated_preserved = sentinel.poll() is None
        for tool, viewer in viewers.items():
            samples = viewer.samples
            steady = {
                direction: {key: amount - startup[tool][direction].get(key, 0) for key, amount in current.items()}
                for direction, current in viewer.counters().items()
            }
            report_viewers[tool] = {
                "samples": samples, "missed_samples": OBSERVATION_S * 1000 // CADENCE_MS - 1 - len(samples),
                "age_percentiles_ms": percentiles(row["age_ms"] for row in samples),
                "startup_relay": startup[tool], "steady_relay": steady,
                "reconnect_attempts": viewer.retries,
            }
    report = {
        "evidence": "isolated-packaged-process", "profile": args.profile, "settings": settings,
        "seed": args.seed, "elapsed_ms": elapsed, "cadence_ms": CADENCE_MS,
        "meshd_sha256": daemon_hash, "signed_manifest_sha256": digest(args.manifest),
        "meshd_version": manifest["meshd"]["version"], "release_tag": manifest["tag"],
        "viewer_sha256": digest(ROOT / "fleet_fixture.py"), "fixture_before": hashes,
        "fixture_after": {path.name: digest(path) for path in data.iterdir()},
        "startup_interfaces": delta(initial, iface_start), "steady_interfaces": delta(iface_start, iface_end),
        "daemon_cpu_seconds": round((cpu_end - cpu_initial) / os.sysconf("SC_CLK_TCK"), 4) if active else None,
        "daemon_sampled_peak_rss_kib": peak_rss,
        "startup_discovery": startup_discovery, "discovery": steady_discovery, "viewers": report_viewers,
        "pending_workers": int(active and daemon.poll() is None),
        "unrelated_worker_preserved": unrelated_preserved,
        "residual_endpoints": sorted(str(path.relative_to(args.runtime)) for path in args.runtime.glob("ndu/*.sock")),
    }
    if args.profile == "constrained":
        outage = settings["outage"]
        restored = outage["start_ms"] + outage["duration_ms"]
        first = next((row["received_ms"] for row in report_viewers["ops-man"]["samples"]
                      if row["received_ms"] >= restored), None)
        report["recovery_ms"] = None if first is None else first - restored
    check(report)
    return report


def challenge(report):
    require(report["profile"] == "constrained", "controls require a passing constrained process report")
    def stale(mutated):
        rows = mutated["viewers"]["ops-mon"]["samples"]
        rows[1]["sequence"] = rows[0]["sequence"]

    def stale_provider(mutated):
        row = mutated["viewers"]["ops-man"]["samples"][0]
        # Leave Ops Mon and the frame sequence unchanged to challenge provider coverage.
        row["provider_ages_ms"]["resource-cop"] = load_limits()["stale_after_ms"] + 1
        row["age_ms"] = max(row["provider_ages_ms"].values())

    def missing_provider(mutated):
        del mutated["viewers"]["ops-mon"]["samples"][0]["provider_ages_ms"]["sleepi"]

    def no_recovery(mutated):
        rows = mutated["viewers"]["ops-man"]["samples"]
        rows[:] = [row for row in rows if row["received_ms"] < 150_000]

    def leak(mutated):
        mutated["steady_interfaces"]["p08-unused"]["rx"] = 1

    def worker(mutated):
        mutated["pending_workers"] = 1

    def collateral_stop(mutated):
        mutated["unrelated_worker_preserved"] = False

    results = {}
    for inject, expected in (
        (stale, "packaged stream delivered stale or duplicate data"),
        (stale_provider, "packaged stream delivered stale provider data"),
        (missing_provider, "packaged stream missing provider age evidence"),
        (leak, "traffic on unselected interface"),
        (no_recovery, "missing packaged recovery"),
        (worker, "owned worker or endpoint remained"),
        (collateral_stop, "unrelated worker was stopped"),
    ):
        mutated = copy.deepcopy(report)
        inject(mutated)
        try:
            check(mutated)
        except ValueError as error:
            require(expected in str(error), f"unexpected {inject.__name__} control failure: {error}")
            results[inject.__name__] = str(error)
        else:
            raise ValueError(f"{inject.__name__} control was falsely accepted")
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    run = sub.add_parser("run")
    run.add_argument("profile", choices=("clean", "constrained", "disabled"))
    run.add_argument("--seed", type=int, default=42)
    run.add_argument("--meshd", type=Path, required=True)
    run.add_argument("--manifest", type=Path, required=True)
    run.add_argument("--runtime", type=Path, required=True)
    verify = sub.add_parser("check")
    verify.add_argument("report", type=Path)
    verify.add_argument("--controls", action="store_true", help="challenge the same checker using a real constrained report")
    args = parser.parse_args()
    try:
        if args.command == "run":
            sys.stdout.buffer.write(encoded(observe(args)))
        else:
            report = strict_json(args.report.read_bytes())
            check(report)
            if args.controls:
                sys.stdout.buffer.write(encoded(challenge(report)))
    except (AssertionError, OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        print(f"packaged impairment check failed: {exc}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
