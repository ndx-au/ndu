"""Run the four pinned-client combinations over a disposable SSH endpoint.

Linux dependencies: OpenSSH client, iproute2, util-linux and Python 3.12.
Use private temporary paths, absolute executable paths, a clean Sleepi export
(including its tests), and the offline rcop client from docs/contracts.md.
Tested with Sleepi 4ad68a3244da6ed8166d295cb6328a076e5dd56b and
Resource Cop 5b6b34cb1c9522c06599aeb0aae36d9882e986a8.

    export VENV="$TMPDIR/ssh-check"
    python3.12 -m venv "$VENV"
    "$VENV/bin/python" -m pip install "$SLEEPI_EXPORT" pyte==0.8.2 asyncssh==2.24.2
    export OPS_MAN RCOP TMPDIR VENV
    PYTHONPATH="$SLEEPI_EXPORT" unshare -Urn sh -ec '
      ip link set lo up
      exec "$VENV/bin/python" scripts/check_pinned_ssh.py "$OPS_MAN" "$RCOP" --seconds 600
    '

This exercises installed Ops Man through an OpenSSH command and interactive
PTY with an offline one-record journal and disposable services. Use --resource-copd for a live passive snapshot in place of offline history.
The optional profile reads the server dashboard via /proc, includes SSH in key latency and
reports provider processes separately. It cannot establish the separate synthetic R7 cardinalities or
lease behavior across a nonempty expiry boundary.
"""

import argparse
import asyncio
import json
import os
import pty
import shlex
import signal
import socket
import subprocess
import sys
import termios
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic, sleep
from unittest.mock import patch

import asyncssh
import check_pinned as pinned
from benchmark import budgets, console, latency, rejects
from qualify_remote import TestServer


async def isolated(binary, root, env, seconds):
    key = asyncssh.generate_private_key("ssh-ed25519")
    # The worker runs one process at a time and uses only the fixture PATH.
    current = {}
    cmds = []
    dashboard_pids = []

    async def handle(channel):
        cmd = channel.command
        child_env = dict(current)
        cmds.append(cmd)
        if cmd == "status --json":
            child = await asyncio.create_subprocess_exec(
                binary,
                "status",
                "--json",
                cwd=root,
                env=child_env,
                stdout=asyncio.subprocess.PIPE,
            )
            out, _ = await child.communicate()
            channel.stdout.write(out)
            channel.exit(child.returncode)
            return
        if cmd != "tui":
            channel.exit(2)
            return
        m, s = pty.openpty()
        try:
            termios.tcsetwinsize(s, (40, 120))
            child = await asyncio.create_subprocess_exec(
                binary,
                "tui",
                stdin=s,
                stdout=s,
                stderr=s,
                start_new_session=True,
                cwd=root,
                env=child_env,
            )
            dashboard_pids.append(child.pid)
            loop = asyncio.get_running_loop()

            def forward():
                msg = os.read(m, 65536)
                if msg:
                    channel.stdout.write(msg)

            loop.add_reader(m, forward)

            async def receive():
                while msg := await channel.stdin.read(4096):
                    os.write(m, msg)

            task = asyncio.create_task(receive())
            try:
                await asyncio.wait_for(child.wait(), seconds + 20 if seconds else 15)
                await asyncio.sleep(0.05)
                channel.exit(child.returncode)
            finally:
                loop.remove_reader(m)
                task.cancel()
                await asyncio.gather(task, return_exceptions=True)
                if child.returncode is None:
                    child.terminate()
                    try:
                        await asyncio.wait_for(child.wait(), 2)
                    except TimeoutError:
                        child.kill()
                        await child.wait()
        finally:
            os.close(m)
            os.close(s)

    server = await asyncssh.create_server(
        TestServer,
        "127.0.0.1",
        0,
        server_host_keys=[key],
        process_factory=handle,
        encoding=None,
        line_editor=False,
    )
    try:
        port = server.get_port()
        known = root / "known"
        known.write_text(f"[127.0.0.1]:{port} " + key.export_public_key().decode())
        cfg = root / "sshconfig"
        cfg.write_text(f"""Host test
 HostName 127.0.0.1
 Port {port}
 User test
 UserKnownHostsFile "{known}"
 GlobalKnownHostsFile /dev/null
 BatchMode yes
 StrictHostKeyChecking yes
 LogLevel QUIET
 UpdateHostKeys no
 IdentityFile none
 IdentityAgent none
""")
        wrapper = root / "session"
        config = shlex.quote(str(cfg))
        wrapper.write_text(f"""#!/bin/sh
case "$1" in
tui) exec /usr/bin/ssh -F {config} -tt test tui;;
status) exec /usr/bin/ssh -F {config} -T test status --json;;
esac
exit 2
""")
        wrapper.chmod(0o700)

        def exercise():
            for rcop, sleepi in (
                (False, False),
                (True, False),
                (False, True),
                (True, True),
            ):
                for name, enabled in (("rcop", rcop), ("sleepi", sleepi)):
                    path = root / name
                    path.unlink(missing_ok=True)
                    if enabled:
                        path.write_text(f"#!{sys.executable} -I\n" + pinned.WRAPPER)
                        path.chmod(0o700)
                current.update(env)
                proc = subprocess.run(
                    [wrapper, "status", "--json"],
                    check=False,
                    env=env,
                    capture_output=True,
                    timeout=5,
                )
                assert not proc.stderr
                rcop_state = pinned.rcop_label(env)
                expected = 0 if rcop and sleepi and rcop_state == "fresh" else (
                    3 if rcop or sleepi else 4)
                assert proc.returncode == expected, (proc.returncode, proc.stdout, proc.stderr)
                payload = json.loads(proc.stdout)
                tags = [
                    rcop_state if rcop else "unavailable",
                    "fresh" if sleepi else "unavailable",
                ]
                assert [
                    payload["sources"][s]["state"] for s in ("rcop", "sleepi")
                ] == tags
                with console(wrapper, env) as tty:
                    tty.wait(
                        "#1",
                        f"Resource Cop [{tags[0].upper()}]",
                        f"Sleepi [{tags[1].upper()}]",
                    )
                    tty.wait("[2 Resources]", keys=b"2")
                    tty.wait("[3 Services]", keys=b"3")
                    tty.quit()
                print("PASS SSH CLI+TUI", tags)
            for name, other in (
                ("rcop", "Sleepi [FRESH]"),
                ("sleepi", f"Resource Cop [{pinned.rcop_label(env).upper()}]"),
            ):
                current["STALL"] = name
                start = monotonic()
                with console(wrapper, env) as tty:
                    tty.wait(other)
                    elapsed = monotonic() - start
                    tty.wait("[TIMEDOUT]")
                    tty.quit()
                assert elapsed < 1, (name, "unusable first frame", elapsed)
                print("SSH", name, "stalled healthy sibling in ms", round(elapsed * 1000))
            current.pop("STALL", None)
            if seconds:
                print("SSH profile: console costs sampled on server, key latency over SSH", flush=True)
                pinned.profile(wrapper, env, seconds, console_pid=lambda: dashboard_pids[-1])

                # Pause the server-side dashboard for six inputs. With 100
                # inputs p95 must include at least one delayed frame.
                with console(wrapper, env) as tty:
                    tty.wait("Sleepi [FRESH]", f"Resource Cop [{pinned.rcop_label(env).upper()}]")
                    pid = dashboard_pids[-1]
                    keys = []
                    for i in range(100):
                        key, view = [(b"3", "[3 Services]"), (b"4", "[4 Workloads]")][i % 2]
                        start = monotonic()
                        if i < 6:
                            os.kill(pid, signal.SIGSTOP)
                            try:
                                tty.send(key)
                                sleep(0.15)
                            finally:
                                os.kill(pid, signal.SIGCONT)
                            tty.wait(view)
                        else:
                            tty.wait(view, keys=key)
                        keys.append((monotonic() - start) * 1000)
                    tty.quit()
                delayed = latency(keys)
                rejects("key latency", budgets, dict(
                    console_cpu_pct=0, console_peak_kib=0, idle_fd_min=3,
                    idle_fd_max=3, idle_children_max=0, p95_ms=delayed))
                print("Rejected blocked renderer p95 ms", delayed, flush=True)


            # Challenge the allowlist with an injected call record only.
            def passive(calls):
                assert set(calls) == {"status --json", "tui"}

            passive(cmds)
            try:
                passive([*cmds, "wake test"])
            except AssertionError:
                print("Rejected injected write")
            else:
                raise AssertionError("Unexpected write missed")

        await asyncio.to_thread(exercise)
    finally:
        server.close()
        await server.wait_closed()


if __name__ == "__main__":
    if not __debug__ or sys.prefix == sys.base_prefix or not pinned.CLI.is_file():
        raise SystemExit("Use a disposable Sleepi venv with assertions enabled")
    if {name for _, name in socket.if_nameindex()} != {"lo"}:
        raise SystemExit("Run in a private loopback-only network namespace")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("rcop", type=Path)
    parser.add_argument("--seconds", type=int, default=0,
                        help="measure for this many seconds over SSH (600 for R7 duration)")
    parser.add_argument("--resource-copd", type=Path,
                        help="use a live passive snapshot from this disposable daemon")
    args = parser.parse_args()
    if args.seconds and args.seconds < 12:
        parser.error("requires at least 12 seconds for a profile")

    def matrix(binary, root, env):
        # Sleepi remains active on the outer loop during the SSH run.
        asyncio.run(isolated(binary, root, env, args.seconds))

    with TemporaryDirectory() as tmp, patch.object(pinned, "matrix", matrix):
        asyncio.run(pinned.run(Path(tmp), args.binary.resolve(strict=True),
                               args.rcop.resolve(strict=True),
                               args.resource_copd.resolve(strict=True)
                               if args.resource_copd else None))
