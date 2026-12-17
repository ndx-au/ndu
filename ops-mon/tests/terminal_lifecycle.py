"""Run bounded PTY lifecycle tests against an already built Ops Mon binary."""

import argparse
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

TIMEOUT = 2.0


def gone(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    return False


def kill(pid):
    if pid and not gone(pid):
        os.kill(pid, signal.SIGKILL)


def dashboard(binary, root, slave, mesh):
    command = [binary, "--config", "profile.json"]
    env = dict(os.environ, PATH=str(root), NO_COLOR="1", NDU_MESH_DISABLED="1")
    if mesh:
        env.pop("NDU_MESH_DISABLED")
        command.append("--mesh")
        env["OPS_MON_MESH_FIXTURE"] = str(mesh)
        env["OPS_MON_MESH_STATE_DIR"] = str(root / "mesh")
    return subprocess.Popen(
        command,
        cwd=root, stdin=slave, stdout=slave, stderr=slave,
        env=env,
        start_new_session=True,
    )


def owner_dashboard(binary, root, master, slave, mesh):
    """The dashboard's parent is the only process retaining the PTY master."""
    reader, writer = os.pipe()
    owner = os.fork()
    if owner == 0:
        os.close(reader)
        try:
            process = dashboard(binary, root, slave, mesh)
            os.write(writer, str(process.pid).encode())
            os.close(writer)
            os.close(slave)
            os.set_blocking(master, False)
            while process.poll() is None:
                try:
                    os.read(master, 65536)
                except BlockingIOError:
                    pass
                time.sleep(0.02)
        finally:
            os._exit(0)
    os.close(writer)
    os.close(master)
    try:
        ready, _, _ = select.select([reader], [], [], TIMEOUT)
        if not ready:
            raise AssertionError("PTY owner did not create its dashboard")
        return owner, int(os.read(reader, 64))
    except BaseException:
        kill(owner)
        os.waitpid(owner, 0)
        raise
    finally:
        os.close(reader)


def reap_adopted(pid):
    # On Linux the test is a subreaper so watchdog cleanup includes the
    # dashboard that lost its parent and any orphaned fixture collector.
    try:
        os.waitpid(pid, os.WNOHANG)
    except ChildProcessError:
        pass


def wait_gone(pid, deadline):
    while time.monotonic() < deadline:
        reap_adopted(pid)
        if gone(pid):
            return
        time.sleep(0.01)
    raise AssertionError(f"process {pid} survived the shutdown deadline")


def drain(master, wait):
    if master is None:
        time.sleep(wait)
    elif select.select([master], [], [], wait)[0]:
        os.read(master, 65536)


def wait_dashboard(proc, deadline, master):
    # Some PTYs hold less than one dashboard frame. A terminal emulator
    # would drain the frame while the dashboard is still running.
    while proc.poll() is None and time.monotonic() < deadline:
        drain(master, 0.01)
    return proc.wait(max(0, deadline - time.monotonic()))


def read_cpu_ticks(pid):
    try:
        fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    except FileNotFoundError:
        return None
    return int(fields[11]) + int(fields[12])


def trial(binary, case, check_group, mesh, ssh_reuse):
    with tempfile.TemporaryDirectory(prefix="om-pty-") as directory:
        root = Path(directory)
        ssh = root / "ssh"
        ssh.write_text(
            f"#!{sys.executable}\n"
            "from pathlib import Path\n"
            "import os, sys, time\n"
            "if '-O' in sys.argv:\n"
            "    Path('control-exit').write_text(' '.join(sys.argv[1:]))\n"
            "    sys.exit(0)\n"
            "control = next((arg.split('=', 1)[1] for arg in sys.argv "
            "if arg.startswith('-oControlPath=')), 'none')\n"
            "if control != 'none':\n"
            "    Path(control).touch()\n"
            "    Path('control-path').write_text(control)\n"
            + (
                "child = os.fork()\n"
                "if child == 0:\n"
                "    time.sleep(30)\n"
                "    os._exit(0)\n"
                "Path('descendant').write_text(str(child))\n"
                if check_group else ""
            )
            + "Path('collector').write_text(str(os.getpid()))\n"
            + "time.sleep(30)\n"
        )
        ssh.chmod(0o700)
        (root / "profile.json").write_text(json.dumps({
            "version": 1, "refreshSeconds": 15, "timeoutSeconds": 12, "staleSeconds": 30,
            "hosts": [{"id": "fixture", "label": "Fixture", "ssh": "fixture"}],
            **({"collection": {"sshReuse": True}} if ssh_reuse else {}),
        }))
        master, slave = pty.openpty()
        original = termios.tcgetattr(slave)
        flags = fcntl.fcntl(slave, fcntl.F_GETFL)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        owner = proc = pid = collector = descendant = None
        try:
            if case == "owner-death":
                owner, pid = owner_dashboard(binary, root, master, slave, mesh)
                master = None
            else:
                proc = dashboard(binary, root, slave, mesh)
                pid = proc.pid
            deadline = time.monotonic() + TIMEOUT
            while collector is None and time.monotonic() < deadline:
                try:
                    collector = int((root / "collector").read_text())
                except (FileNotFoundError, ValueError):
                    drain(master, 0.01)
            assert collector and not gone(collector), "collector did not start"
            if check_group:
                descendant = int((root / "descendant").read_text())
                assert not gone(descendant), "fixture group member did not start"
            if mesh:
                assert (root / "mesh" / "lease").is_file()
            if ssh_reuse:
                control = Path((root / "control-path").read_text())
                assert control.is_file()
            before = read_cpu_ticks(pid)
            idle_end = time.monotonic() + 0.20
            while (remaining := idle_end - time.monotonic()) > 0:
                drain(master, min(remaining, 0.01))
            after = read_cpu_ticks(pid)
            if before is not None and after is not None:
                assert after - before <= max(5, os.sysconf("SC_CLK_TCK") // 10)
            t0 = time.monotonic()
            if case == "quit":
                os.write(master, b"q")
            elif case == "term-stalled-output":
                termios.tcflow(slave, termios.TCOOFF)
                os.write(master, b"?")
                time.sleep(0.075)
                assert proc.poll() is None, "dashboard exited before SIGTERM"
                t0 = time.monotonic()
                os.kill(pid, signal.SIGTERM)
            elif case == "quit-stalled-output":
                termios.tcflow(slave, termios.TCOOFF)
                os.write(master, b"q")
            elif case == "term-incomplete-input":
                os.write(master, b"\x1b[")
                time.sleep(0.05)
                os.kill(pid, signal.SIGTERM)
            elif case == "hup":
                os.kill(pid, signal.SIGHUP)
            elif case == "owner-death":
                kill(owner)
                os.waitpid(owner, 0)
                owner = None
            else:
                os.close(master)
                master = None
            deadline = t0 + TIMEOUT
            if proc:
                result = wait_dashboard(proc, deadline, master)
                assert result == 0 or case in ("terminal-loss", "term-stalled-output") and result == 2, result
            else:
                wait_gone(pid, deadline)
            wait_gone(collector, deadline)
            if descendant:
                wait_gone(descendant, deadline)
            if mesh:
                assert not (root / "mesh" / "lease").exists()
            if ssh_reuse:
                assert f"-oControlPath={control} -O exit -- fixture" in (
                    root / "control-exit"
                ).read_text()
                assert not control.parent.exists()
            if master is not None:
                assert termios.tcgetattr(slave) == original
                # The lifecycle guard changes only O_NONBLOCK. On Darwin
                # F_GETFL can expose other kernel flags after PTY I/O.
                restored = fcntl.fcntl(slave, fcntl.F_GETFL)
                assert restored & os.O_NONBLOCK == flags & os.O_NONBLOCK, (flags, restored)
            ticks = None if before is None or after is None else after - before
            print(f"{case}: exit and collector reaped in {time.monotonic() - t0:.3f}s,"
                  f" CPU ticks during 0.20s idle window={ticks}", flush=True)
        finally:
            if case in ("term-stalled-output", "quit-stalled-output"):
                termios.tcflow(slave, termios.TCOON)
            kill(owner)
            if owner:
                os.waitpid(owner, 0)
            kill(pid)
            if proc:
                proc.wait(TIMEOUT)
            elif pid:
                wait_gone(pid, time.monotonic() + TIMEOUT)
            # A failed assertion may precede complete publication of the PID.
            if collector is None and (root / "collector").is_file():
                recorded = (root / "collector").read_text()
                collector = int(recorded) if recorded.isdigit() else None
            if descendant is None and (root / "descendant").is_file():
                recorded = (root / "descendant").read_text()
                descendant = int(recorded) if recorded.isdigit() else None
            kill(collector)
            kill(descendant)
            if collector:
                wait_gone(collector, time.monotonic() + TIMEOUT)
            if descendant:
                wait_gone(descendant, time.monotonic() + TIMEOUT)
            if master is not None:
                os.close(master)
            os.close(slave)


def interrupt_watchdog(signum, frame):
    raise InterruptedError(f"watchdog interrupted by signal {signum}")


def main():
    signal.signal(signal.SIGTERM, interrupt_watchdog)
    signal.signal(signal.SIGINT, interrupt_watchdog)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda p: str(Path(p).resolve()))
    parser.add_argument("--case", choices=(
        "quit", "term-incomplete-input", "hup", "terminal-loss", "owner-death",
        "term-stalled-output", "quit-stalled-output",
    ))
    parser.add_argument("--mesh-fixture", type=lambda p: Path(p).resolve())
    parser.add_argument("--ssh-reuse", action="store_true")
    args = parser.parse_args()
    linux = sys.platform.startswith("linux")
    if linux:
        import ctypes

        libc = ctypes.CDLL(None, use_errno=True)
        if libc.prctl(36, 1, 0, 0, 0) != 0:  # PR_SET_CHILD_SUBREAPER
            raise OSError(ctypes.get_errno(), "cannot make watchdog a child subreaper")
    cases = ("quit", "term-incomplete-input", "hup", "terminal-loss",
             "term-stalled-output", "quit-stalled-output")
    if linux:
        cases += ("owner-death",)
    for case in (args.case,) if args.case else cases:
        trial(args.binary, case, linux, args.mesh_fixture, args.ssh_reuse)
    status = subprocess.run(
        [args.binary], stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=TIMEOUT,
    )
    assert status.returncode != 0 and b"terminal is required" in status.stderr
    print("detached input rejected")


if __name__ == "__main__":
    main()
