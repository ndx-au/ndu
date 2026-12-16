#!/usr/bin/env python3
"""Exercise installed Ops Man, meshd and Resource Cop together under private Linux Unix IPC."""

import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import socket
import subprocess
import tempfile
import termios
import time

from terminal import terminal


def until(operation, message, seconds=5):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = operation()
        if value:
            return value
        time.sleep(0.025)
    raise AssertionError(message)


def stop(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            assert proc.wait(timeout=3) == 0, "daemon exit failed"
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def owned_fds(proc):
    return len(list(Path(f"/proc/{proc.pid}/fd").iterdir()))


def display_reading(tty):
    screen = tty.wait("resource-cop[FRESH]", "Transport   local_ipc", keys=b"r", timeout=8)
    return parse_reading(screen)


def parse_reading(screen):
    session, seq = re.search(r"Session (\S+)\s+Seq (\d+)", screen).groups()
    age = int(re.search(r"resource-cop\[FRESH\] age=(\d+)ms", screen)[1])
    assert age <= 15_000
    return session, int(seq), age


def exit_viewer(tty, stalled=False):
    if stalled:
        # The slave controls viewer output. Stopping the master instead
        # can block the test driver's input write.
        slave = os.open(f"/proc/{tty.process.pid}/fd/0", os.O_NOCTTY | os.O_NONBLOCK)
        try:
            termios.tcflow(slave, termios.TCOOFF)
        finally:
            os.close(slave)
        tty.send(b"?")
        time.sleep(0.075)
        assert tty.process.poll() is None
    started = time.monotonic()
    if stalled:
        tty.process.send_signal(signal.SIGTERM)
        assert tty.process.wait(timeout=2) in (0, 1)
    else:
        tty.quit()
    elapsed = time.monotonic() - started
    assert elapsed < 2, "viewer exceeded two-second shutdown bound"
    return round(1000 * elapsed, 2)


def trial(args, root):
    producer = root / "producer.sock"
    passive = root / "rcop.sock"
    observer = root / "ndu/meshd.sock"
    env = dict(os.environ, HOME=str(root), XDG_RUNTIME_DIR=str(root),
               XDG_DATA_HOME=str(root / "data"), XDG_CONFIG_HOME=str(root / "config"),
               XDG_STATE_HOME=str(root / "state"), NDU_MESHD_SOCKET=str(observer))

    def cli(*options, binary=args.ops_man, **override):
        return subprocess.run([binary, *options], env=env | override,
                              capture_output=True, timeout=5)

    def sample(binary=args.ops_man):
        result = cli("--mesh", "--json", binary=binary)
        report = json.loads(result.stdout)
        peers = report["data"].get("peers", [])
        if result.returncode == 0 and peers:
            row = peers[0]
            if row["providers"]["resource-cop"]["availability"] == "fresh":
                return row

    def snapshot():
        command = [args.rcop, "--socket", passive, "snapshot", "--json"]
        return json.loads(subprocess.check_output(command, env=env, timeout=5))

    with ExitStack() as stack:
        logfile = stack.enter_context((root / "daemons.log").open("wb"))

        def start(*command):
            proc = subprocess.Popen(command, env=env, stdout=logfile, stderr=logfile)
            stack.callback(stop, proc)
            return proc

        absent = cli("--mesh", "--json")
        assert absent.returncode == 4 and json.loads(absent.stdout)["sources"]["mesh"]["state"] == "unavailable"
        # The same observer path is monitored while using the ordinary no-opt-in entry point.
        with socket.socket(socket.AF_UNIX) as trap:
            observer.parent.mkdir(mode=0o700)
            trap.bind(str(observer))
            try:
                trap.listen()
                trap.settimeout(0.10)
                ordinary = cli("status", "--json", PATH=str(root / "no-provider-bin"))
                assert ordinary.returncode in (0, 4)
                assert "mesh" not in json.loads(ordinary.stdout)["sources"]
                try:
                    connection, _ = trap.accept()
                except TimeoutError:
                    pass
                else:
                    connection.close()
                    raise AssertionError("default invocation opened an observer connection")
            finally:
                observer.unlink()

        def start_mesh():
            proc = start(args.meshd, "run", "--persistent", "--resource-cop-ingress", producer)
            until(observer.exists, "meshd observer socket missing")
            return proc

        mesh = start_mesh()
        daemon = start(args.resource_copd, "--disable-governor", "--socket", passive,
                       "--incidents-dir", root / "incidents", "--sample-interval-ms", "5000",
                       "--mesh", "--mesh-socket", producer)
        until(passive.exists, "Resource Cop socket missing")
        before = snapshot()["capacity"]["lease_count"]
        idle = owned_fds(mesh)
        first = until(sample, "installed JSON entry point received no live data", seconds=9)
        assert first["providers"]["resource-cop"]["age_ms"] <= 15_000
        if args.old_ops_man:
            try:
                assert sample(args.old_ops_man), "installed JSON entry point received no live data"
            except AssertionError as error:
                assert str(error) == "installed JSON entry point received no live data"
            else:
                raise AssertionError("read-first binary passed the live check")

        with terminal(args.ops_man, (220, 40), fixture=None, flags=("--mesh",), **env) as a:
            a.wait("rc:OK", timeout=8)
            a.send(b"\r")
            with terminal(args.ops_man, (220, 40), fixture=None, flags=("--mesh",), **env) as b:
                b.wait("rc:OK", timeout=8)
                b.send(b"\r")
                until(lambda: owned_fds(mesh) == idle + 2, "two real viewer streams missing")
                a_reading = display_reading(a)
                b_reading = display_reading(b)
                assert a_reading[0] == b_reading[0] == first["session"]
                assert abs(a_reading[1] - b_reading[1]) <= 1, "different sampler sequences"
                dual_fds = owned_fds(mesh)
                a_ms = exit_viewer(a, stalled=True)
                until(lambda: owned_fds(mesh) == idle + 1, "first viewer left a stream")
                # The cleanup assertion must reject a live viewer still holding a stream.
                try:
                    assert owned_fds(mesh) == idle, "viewer stream leaked"
                except AssertionError as error:
                    assert str(error) == "viewer stream leaked"
                else:
                    raise AssertionError("skipped cleanup control passed")
                def advanced():
                    current = display_reading(b)
                    return current if current[1] > b_reading[1] else None

                latest = until(advanced, "surviving viewer stopped receiving samples", seconds=8)
                b_ms = exit_viewer(b)
                until(lambda: owned_fds(mesh) == idle, "last viewer left a stream")
        time.sleep(11)
        resumed = until(sample, "sampling did not resume")
        assert 0 < resumed["seq"] - latest[1] <= 2, "sampler advanced without viewers"
        until(lambda: owned_fds(mesh) == idle, "JSON snapshot left a stream")

        # Observe EOF and the new sampler identity using the same still-running viewer.
        with terminal(args.ops_man, (220, 40), fixture=None, flags=("--mesh",), **env) as tty:
            tty.wait("rc:OK", timeout=8)
            tty.send(b"\r")
            old_session, _, _ = display_reading(tty)
            restart_at = time.monotonic()
            stop(mesh)
            assert tty.process.poll() is None, "viewer exited on observer EOF"
            mesh = start_mesh()
            replacement = until(sample, "replacement daemon did not become fresh", seconds=30)
            assert replacement["session"] != old_session
            # The view can temporarily hold both peers. Select the new daemon's row.
            peer = replacement["peer"][:12]

            def replacement_visible():
                tty.send(b"r")
                tty.drain(0.04)
                return any(peer in line and "rc:OK" in line for line in tty.screen.display)

            until(replacement_visible, "existing viewer did not reconnect", seconds=10)
            recovery_ms = round(1000 * (time.monotonic() - restart_at), 2)
            reconnect_ms = exit_viewer(tty)
            until(lambda: owned_fds(mesh) == idle, "reconnected viewer left a stream")

        after = snapshot()["capacity"]["lease_count"]
        assert before == after == 0, "Resource Cop admission changed during mesh reads"
        stop(daemon)
        stop(mesh)
        assert not any(p.exists() for p in [producer, passive, observer]), "owned socket leaked"
        return {
            "viewer_sample_sequence_and_age_ms": [a_reading[1:], b_reading[1:], latest[1:]],
            "resume_sequence": resumed["seq"],
            "meshd_fd_counts_idle_and_dual": [idle, dual_fds],
            "viewer_exit_ms_paused_quit_reconnect": [a_ms, b_ms, reconnect_ms],
            "recovery_after_daemon_restart_ms": recovery_ms,
            "resource_cop_leases_before_after": [before, after],
            "old_binary_control": bool(args.old_ops_man),
            "skipped_cleanup_rejected": True,
        }


def main():
    def interrupted(_signal, _frame):
        raise TimeoutError("live mesh trial interrupted")

    signal.signal(signal.SIGTERM, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    binaries = ("ops_man", "meshd", "resource_copd", "rcop")
    for name in binaries:
        parser.add_argument(name, type=Path)
    parser.add_argument("--old-ops-man", type=Path)
    args = parser.parse_args()
    for name in (*binaries, "old_ops_man"):
        path = getattr(args, name)
        if path is not None:
            setattr(args, name, path.resolve(strict=True))

    def hashes():
        return {name: hashlib.sha256(getattr(args, name).read_bytes()).hexdigest()
                for name in binaries}

    digests = hashes()
    with tempfile.TemporaryDirectory(prefix="p14-") as directory:
        result = trial(args, Path(directory))
    assert hashes() == digests, "binary changed during trial"
    print(json.dumps(dict(result, sha256=digests), indent=2))


if __name__ == "__main__":
    main()
