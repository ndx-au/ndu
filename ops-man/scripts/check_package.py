"""Verify a locally built candidate in a Linux runtime with only its linked libraries."""
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile

from terminal import ENTER, terminal


def verify(path, digest):
    assert hashlib.sha256(path.read_bytes()).hexdigest() == digest, "checksum mismatch"


def rejects(label, check):
    try:
        check()
    except AssertionError:
        print("Rejected", label)
    else:
        raise AssertionError(f"Missed {label}")


def launcher(root, home, binary):
    # The host harness owns the PTY. No shell, package manager, build tools,
    # checkout, real HOME, provider executables or network appear inside it.
    args = ["bwrap", "--unshare-all", "--die-with-parent", "--new-session",
            "--clearenv", "--setenv", "HOME", "/operator", "--setenv", "PATH", "/operator/bin",
            "--setenv", "LANG", "C.UTF-8", "--setenv", "TERM", "xterm-256color",
            "--setenv", "NO_COLOR", "1", "--bind", str(home), "/operator",
            "--chdir", "/operator", "--dev", "/dev", "--proc", "/proc"]
    libraries = subprocess.check_output(["ldd", binary], text=True)
    for lib in re.findall(r"(/[^\s]+) \(0x", libraries):
        args.extend(["--ro-bind", lib, lib])
    wrapper = root / "run"
    wrapper.write_text("#!/bin/sh\nexec " + shlex.join(args) + ' /operator/bin/ops-man "$@"\n')
    wrapper.chmod(0o700)
    return wrapper


def exercise(run, version):
    def cli(command, code=0, *flags):
        out = subprocess.run([run, command, "--json", *flags], capture_output=True,
                             stdin=subprocess.DEVNULL, timeout=6)
        assert out.returncode == code and not out.stderr, (command, out.returncode, out.stderr)
        report = json.loads(out.stdout)
        assert report["schema_version"] == 1 and report["command"] == command
        return report

    assert cli("version")["data"]["version"] == version
    assert "ops-man" in cli("help")["data"]["help"]
    assert "status" in cli("capabilities")["data"]["commands"]
    assert cli("doctor")["data"]["read_only"]
    assert cli("status", 4)["outcome"] == "unavailable"
    assert cli("status", 3, "--fixture", "partial")["mode"] == "replay"
    with terminal(run) as tty:
        tty.wait("[1 Overview]", "[REPLAY]", "indexer")
        tty.wait("SERVICES / INSPECT", "Waiting for build capacity", keys=ENTER)
        tty.quit()
        assert not re.search(rb"\x1b\[[;\d]*(?:3[0-7]|4[0-7]|38|48)m", tty.raw)


def check(archive, root):
    digest, name = Path(str(archive) + ".sha256").read_text().strip().split()
    assert name == archive.name
    verify(archive, digest)
    corrupt = root / "corrupt"
    corrupt.write_bytes(archive.read_bytes() + b"!")
    rejects("corrupt package", lambda: verify(corrupt, digest))
    with tarfile.open(archive) as bundle:
        assert bundle.getnames() == ["ops-man"]
        member = bundle.getmember("ops-man")
        assert member.isfile() and member.mode == 0o755
        payload = bundle.extractfile(member).read()
    version = archive.name.removeprefix("ops-man-").removesuffix("-x86_64-unknown-linux-gnu.tar.gz")
    print("Archive", digest, "binary bytes", len(payload), "SHA256", hashlib.sha256(payload).hexdigest())
    home = root / "operator"
    binary = home / "bin/ops-man"
    binary.parent.mkdir(parents=True)
    for path, data in [(".profile", "export NO_COLOR=1"), (".sleepi/config.json", "fixture"),
                       (".local/state/resource-cop/leases", "0"), ("service-starts", "0")]:
        marker = home / path
        marker.parent.mkdir(parents=True, exist_ok=True)
        marker.write_text(data)

    def state():
        return {p: (p.read_bytes(), p.stat().st_mtime_ns) for p in home.rglob("*")
                if p.is_file() and p != binary}

    before = state()

    def unchanged():
        assert state() == before, "unexpected change in operator files"

    for stage in ("fresh install", "atomic reinstall"):
        candidate = binary.with_suffix(".new")
        candidate.write_bytes(payload)
        candidate.chmod(0o755)
        previous = binary.stat().st_ino if binary.exists() else None
        candidate.replace(binary)
        assert previous != binary.stat().st_ino
        unchanged()
        exercise(launcher(root, home, binary), version)
        unchanged()
        print("Passed", stage)
    binary.unlink()
    assert not binary.exists()
    unchanged()
    print("Passed removal")
    for path, (data, mtime) in before.items():
        path.write_bytes(b"changed")
        rejects(path.name, unchanged)
        path.write_bytes(data)
        os.utime(path, ns=(mtime, mtime))
        unchanged()


if __name__ == "__main__":
    if not __debug__ or not shutil.which("bwrap"):
        raise SystemExit("Requires Python assertions and bubblewrap with user namespaces")
    with tempfile.TemporaryDirectory() as folder:
        check(Path(sys.argv[1]).resolve(strict=True), Path(folder))
