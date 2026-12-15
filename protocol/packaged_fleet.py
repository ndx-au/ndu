#!/usr/bin/env python3
"""Exercise an installed meshd with loopback peers and independent viewer processes."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import socket
import socketserver
import subprocess
import sys
import threading
import time
from contextlib import ExitStack, contextmanager
from pathlib import Path

import decode
from fleet_compatibility import fixture_candidates, load_matrix, read_fixture, resolve

CAPABILITIES = ("ops-mon.sample", "resource-cop.pressure", "sleepi.aggregate")
SECRET = "p04-private-fixture"


def line(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode() + b"\n"


class PeerServer(socketserver.ThreadingTCPServer):
    daemon_threads = True


@contextmanager
def server(reply):
    class Handler(socketserver.StreamRequestHandler):
        def handle(self):
            self.connection.settimeout(2)
            try:
                response = reply(self.rfile.readline(decode.MAX_FRAME_BYTES + 1))
                if response is not None:
                    self.wfile.write(response)
            except OSError:
                pass

    with PeerServer(("127.0.0.1", 0), Handler) as instance:
        thread = threading.Thread(target=instance.serve_forever, kwargs={"poll_interval": 0.025})
        thread.start()
        try:
            yield f"127.0.0.1:{instance.server_address[1]}"
        finally:
            instance.shutdown()
            thread.join()


class Source:
    def __init__(self, index, kind, role, provider):
        self.peer = f"00000000-0000-4000-a000-{index:012x}"
        self.session = "00000000-0000-4000-b000-000000000001"
        self.kind = kind
        self.role = role
        self.provider = provider
        self.sequence = 0
        self.delivered = 0
        self.lock = threading.Lock()

    def reply(self, request):
        if request != b"next\n":
            return None
        with self.lock:
            mode, session = self.kind, self.session
            self.sequence += 1
            seq = self.sequence
        if mode == "stalled":
            time.sleep(1.3)
            return None
        frame = {"version": 1, "peer": self.peer, "session": session, "seq": seq,
                 "providers": {self.role: self.provider.copy()}}
        if mode == "wrong-major":
            frame["version"] = 2
        elif mode == "private":
            frame["providers"][self.role]["hostname"] = SECRET
        elif mode == "malformed":
            return b'{"version":1\n'
        else:
            with self.lock:
                self.delivered += 1
        return line(frame)


def wait_for(check, label, timeout=9):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = check()
        if result:
            return result
        time.sleep(0.03)
    raise AssertionError(label)


def read_summary(reader):
    raw = reader.readline(decode.MAX_FRAME_BYTES + 2)
    frame = json.loads(raw)
    result, _ = decode.decode_summary_frame(raw)
    if SECRET.encode() in raw or "resource-cop" in frame["providers"]:
        raise AssertionError("protected or missing provider crossed the installed daemon output")
    if result["freshness"]["ops-mon"] != "fresh" or frame["providers"]["ops-mon"]["cpu_percent"] != 17.0:
        raise AssertionError("healthy provider did not remain fresh")
    return frame


def reader_main(args):
    caps = CAPABILITIES if args.tool == "ops-mon" else (*CAPABILITIES, "ops-man.inspect")
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(3)
        connection.connect(str(args.socket))
        with connection.makefile("rb") as reader:
            request = {"version": 1, "op": "subscribe", "client": args.client,
                       "capabilities": caps}
            connection.sendall(line(request))
            ack = json.loads(reader.readline())
            if ack["op"] != "subscribed":
                raise AssertionError(f"{args.tool} subscription was refused")
            frames = [read_summary(reader) for _ in range(args.frames)]
            seqs = [frame["seq"] for frame in frames]
            if any(right <= left for left, right in zip(seqs, seqs[1:])):
                raise AssertionError(f"{args.tool} observed replay in its delivered frames")
            print(json.dumps({"tool": args.tool, "frames": frames}))


def viewer(command, tool, path, ordinal, frames):
    return subprocess.Popen([sys.executable, "-B", __file__, "view", tool, str(path),
                             f"00000000-0000-4000-c000-{ordinal:012x}", str(frames)],
                            env=command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def receive(process):
    try:
        stdout, stderr = process.communicate(timeout=8)
    except BaseException:
        process.kill()
        process.communicate()
        raise
    if process.returncode:
        raise AssertionError(stderr.decode(errors="replace"))
    return json.loads(stdout)


def fleet_main(args):
    matrix = load_matrix()
    decisions = resolve(matrix, fixture_candidates(matrix), 1)
    versions = sorted({entry["version"] for entry in decisions.values() if entry["mesh_allowed"]})
    if len(versions) < 2:
        raise AssertionError("mixed compatible fixture selection missing")
    fixtures = args.runtime / "fixtures"
    fixtures.mkdir()
    (fixtures / "ops-mon.json").write_bytes(line({"age_ms": 30, "cpu_percent": 17.0}))
    (fixtures / "sleepi.json").write_bytes(line({"age_ms": 30, "awake": 2, "asleep": 3}))
    (fixtures / "resource-cop.json").write_bytes(line({"age_ms": 30, "pressure": "normal", "token": SECRET}))
    env = os.environ | {"XDG_RUNTIME_DIR": str(args.runtime)}
    socket_path = args.runtime / "ndu/meshd.sock"
    interface = "lo0" if sys.platform == "darwin" else "lo"
    roles = ("ops-mon-producer", "resource-cop-provider")
    peer_profiles = {
        role: (matrix["roles"][role]["tool"], json.loads(read_fixture(matrix["roles"][role]["fixture"])))
        for role in roles
    }
    for role in roles:
        if not decisions[role]["mesh_allowed"]:
            raise AssertionError(f"incompatible simulated peer selected: {role}")
    peers = [Source(index, "healthy", *peer_profiles[roles[index % 2]]) for index in range(1, 7)]
    stalled = Source(7, "stalled", *peer_profiles["ops-mon-producer"])
    malformed = Source(8, "malformed", *peer_profiles["resource-cop-provider"])
    peers.extend([stalled, malformed])
    observations = {}

    def management(verb):
        return json.loads(subprocess.check_output([args.meshd, verb, "--json"], env=env, timeout=2))

    with ExitStack() as stack:
        endpoints = [stack.enter_context(server(peer.reply)) for peer in peers]
        directory = line({"version": 1, "participants": [
            {"peer": peer.peer, "instance": peer.session, "endpoint": endpoint,
             "reachable": True, "ttl_seconds": 15}
            for peer, endpoint in zip(peers, endpoints)
        ]})

        def advertise(request):
            body = json.loads(request)
            return directory if body["version"] == 1 and body["op"] == "participants" else None

        address = stack.enter_context(server(advertise))
        daemon = subprocess.Popen([args.meshd, "run", "--persistent", "--listen",
                                  f"{interface}=127.0.0.1:0", "--tailnet-directory", address,
                                  "--fixture-dir", fixtures, "--fixture-interval-ms", "60"],
                                 env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)

        def cleanup():
            if daemon.poll() is None:
                daemon.kill()
            daemon.communicate(timeout=3)

        stack.callback(cleanup)

        def start_viewer(tool, ordinal, frames):
            process = viewer(env, tool, socket_path, ordinal, frames)

            def cleanup_viewer():
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=3)

            stack.callback(cleanup_viewer)
            return process

        wait_for(socket_path.exists, "installed meshd did not publish owner-only IPC")
        listen = management("status")["listen"].rsplit(":", 1)
        tcp = stack.enter_context(socket.create_connection((listen[0], int(listen[1])), timeout=2))
        stream = stack.enter_context(tcp.makefile("rb"))
        tcp.sendall(b"next\n")
        before = read_summary(stream)
        ops_mon = start_viewer("ops-mon", 1, 4)
        ops_man = start_viewer("ops-man", 2, 10)
        left, right = receive(ops_mon), receive(ops_man)
        left_frames, right_frames = left["frames"], right["frames"]
        observations["viewer_deliveries"] = {"ops-mon": len(left_frames), "ops-man": len(right_frames)}
        if left_frames[0]["session"] != right_frames[0]["session"]:
            raise AssertionError("viewers did not share the producer sampler session")
        if right_frames[-1]["seq"] <= left_frames[-1]["seq"]:
            raise AssertionError("second viewer stopped advancing after first viewer exit")

        tcp.sendall(b"next\n")
        resumed = read_summary(stream)
        current_seq = right_frames[-1]["seq"]
        if resumed["seq"] < current_seq or resumed["seq"] <= before["seq"]:
            raise AssertionError("stalled TCP reader replayed a queued snapshot")
        reconnect = receive(start_viewer("ops-mon", 3, 2))
        if reconnect["frames"][0]["seq"] < resumed["seq"]:
            raise AssertionError("reconnecting viewer replayed a prior snapshot")
        observations["publisher_skipped_sequences"] = resumed["seq"] - before["seq"] - 1

        def peer_states():
            return {entry["peer"]: entry.get("telemetry") for entry in management("peers")["peers"]}

        def expected(stalled_state, malformed_state):
            states = peer_states()
            if len(states) == 8 and all(states.get(peer.peer) == "validated" for peer in peers[:6]):
                if states.get(stalled.peer) == stalled_state and states.get(malformed.peer) == malformed_state:
                    return states
            return None

        wait_for(lambda: expected("unavailable", "rejected"), "six healthy peers, unavailable stall and malformed rejection not observed")
        with stalled.lock:
            stalled.kind = "healthy"
            stalled.session = "00000000-0000-4000-b000-000000000002"
        with malformed.lock:
            malformed.kind = "healthy"
        wait_for(lambda: expected("validated", "validated"), "stalled or malformed fixture did not recover")
        for hostile in ("wrong-major", "private"):
            with malformed.lock:
                malformed.kind = hostile
            wait_for(lambda: expected("validated", "rejected"),
                     f"{hostile} rejection not observed on the real stream")
            with malformed.lock:
                malformed.kind = "healthy"
            wait_for(lambda: expected("validated", "validated"), "fixture did not recover after rejection")
        observations["peer_telemetry"] = {"healthy": 6, "recovered": 1, "rejected": 1}
        observations["fixture_versions"] = versions
        observations["healthy_peer_revisions"] = {
            decisions[role]["version"]: sum(peer.role == tool for peer in peers[:6])
            for role, (tool, _) in peer_profiles.items()
        }
        observations["peer_reply_counts"] = [peer.delivered for peer in peers]
        observations["meshd_sha256"] = hashlib.sha256(args.meshd.read_bytes()).hexdigest()
        observations["fixture_sha256"] = {
            fixture.name: hashlib.sha256(fixture.read_bytes()).hexdigest()
            for fixture in sorted(fixtures.iterdir())
        }

        with socket.create_connection((listen[0], int(listen[1])), timeout=2) as invalid:
            invalid.sendall(b"stop\n")
            with invalid.makefile("rb") as rejection:
                if rejection.readline() != b"reason=malformed\n":
                    raise AssertionError("network request reached the local command path")
        subprocess.run([args.meshd, "stop"], env=env, check=True, timeout=3)
        if daemon.wait(timeout=3) != 0 or socket_path.exists():
            raise AssertionError("explicitly stopped fixture meshd left an active listener")
    print(json.dumps(observations, sort_keys=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    fleet = sub.add_parser("run")
    fleet.add_argument("--meshd", type=Path, required=True)
    fleet.add_argument("--runtime", type=Path, required=True)
    reader = sub.add_parser("view")
    reader.add_argument("tool", choices=("ops-mon", "ops-man"))
    reader.add_argument("socket", type=Path)
    reader.add_argument("client")
    reader.add_argument("frames", type=int)
    args = parser.parse_args()
    if args.command == "view":
        reader_main(args)
    else:
        fleet_main(args)


if __name__ == "__main__":
    main()
