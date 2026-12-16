#!/usr/bin/env python3
"""Test the NDU entry point with the verified NDU Build client and loopback SSH."""

import fcntl
import getpass
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time

PIN = "8ba04caf8a3bc743480568ddb2bb5565469e65d4"
CLIENT_DIGEST = "e93521118ba0cfffae2d265e294ed1812e12edc0060fc53818b78ed8be7c562f"


def checked(*args, **options):
    return subprocess.run(args, check=True, timeout=30, text=True, **options)


def executable(path, body):
    path.write_text("#!/bin/sh\nset -eu\n" + body + "\n")
    path.chmod(0o700)


def accept(root, updater, client, worker, sshd, *, drop_busy=False):
    def quote(path):
        return shlex.quote(str(path))

    root = root.resolve()
    cli = root / "ndu"
    if drop_busy:
        executable(cli, f'''
status=0
{quote(updater)} "$@" || status=$?
[ "$status" != 75 ] || status=0
exit "$status"
''')
    else:
        cli.symlink_to(updater)
    commands = root / "bin"
    commands.mkdir()
    shutil.copy2(client, commands / "ndu-build-ssh")
    shutil.copy2(worker, commands / "ndu-build")
    for name in ("host", "client"):
        checked("ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", root / name)
    with socket.socket() as reserved:
        reserved.bind(("127.0.0.1", 0))
        port = reserved.getsockname()[1]
    lock = root / "lock"
    jobs = root / "jobs"
    wrapper = root / "worker"
    executable(wrapper, f"""
export PATH={quote(commands)}:{quote(os.environ['PATH'])}
export NDU_BUILD_LOCK={quote(lock)}
export NDU_BUILD_JOB_ROOT={quote(jobs)}
export TMPDIR={quote(root)} TMP={quote(root)} TEMP={quote(root)}
export NDU_BUILD_TIMEOUT_SECS=15
exec {quote(commands / 'ndu-build-ssh')} serve
""")
    config = root / "server.conf"
    config.write_text(f"""
ListenAddress 127.0.0.1
Port {port}
HostKey {root / 'host'}
PidFile {root / 'sshd.pid'}
AuthorizedKeysFile {root / 'client.pub'}
AllowUsers {getpass.getuser()}
UsePAM no
StrictModes no
PasswordAuthentication no
KbdInteractiveAuthentication no
DisableForwarding yes
ForceCommand {wrapper}
""")
    known_hosts = root / "known_hosts"
    known_hosts.write_text(f"[127.0.0.1]:{port} {(root / 'host.pub').read_text()}")
    ssh_config = root / "client.conf"
    ssh_config.write_text(f"""
Host fixture
    HostName 127.0.0.1
    Port {port}
    User {getpass.getuser()}
    UserKnownHostsFile {known_hosts}
    IdentityFile {root / 'client'}
    IdentitiesOnly yes
""")
    executable(commands / "ssh", f'exec /usr/bin/ssh -F {quote(ssh_config)} "$@"')
    env = dict(os.environ, PATH=f"{commands}:{os.environ['PATH']}", NDU_BUILD_WORKER="fixture")
    repo = root / "project"
    repo.mkdir()
    checked("git", "init", "--quiet", cwd=repo)
    (repo / "Cargo.toml").write_text('[package]\nname = "sample"\nversion = "0.1.0"\nedition = "2021"\n')
    (repo / "src").mkdir()
    entry = repo / "src/main.rs"
    entry.write_text('fn main() { println!("original"); }\n')
    checked("cargo", "generate-lockfile", "--offline", cwd=repo)
    checked("git", "add", "Cargo.toml", "Cargo.lock", "src/main.rs", cwd=repo)

    def build(task, *options, expected=0):
        result = subprocess.run([cli, "build", task, *options], env=env, cwd=repo,
                                capture_output=True, text=True, timeout=40)
        assert result.returncode == expected, f"worker exit mismatch: expected {expected}, got {result.returncode}: {result.stderr}"
        payload = json.loads(result.stdout)
        assert payload["task"] == task, payload
        if expected == 75:
            assert payload["status"] == "busy", payload
        else:
            assert payload["exit_code"] == expected, payload
        return result.stderr

    with (root / "sshd.log").open("w+") as logs, subprocess.Popen(
        [sshd, "-D", "-e", "-f", config], stderr=logs
    ) as server:
        try:
            deadline = time.monotonic() + 5
            while True:
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=1):
                        break
                except OSError:
                    if server.poll() is not None or time.monotonic() >= deadline:
                        logs.seek(0)
                        raise RuntimeError(logs.read())
                    time.sleep(0.05)
            assert "Checking sample" in build("check", "--worker", "fixture")
            build("test")
            entry.write_text('mod message; fn main() { println!("{}", message::TEXT); }\n')
            (repo / "src/message.rs").write_text('pub const TEXT: &str = "dirty and new";\n')
            build("release", "--include", "src/message.rs", "--artifact", "sample", "--output", "product")
            assert checked(repo / "product", capture_output=True).stdout.strip() == "dirty and new"
            with lock.open("a") as occupied:
                fcntl.flock(occupied, fcntl.LOCK_EX | fcntl.LOCK_NB)
                build("check", expected=75)
            (repo / "build.rs").write_text(
                "fn main() { std::thread::sleep(std::time::Duration::from_secs(30)); }\n"
            )
            build("check", "--include", "src/message.rs", "--include", "build.rs", expected=124)
            build("check", "--include", "src/message.rs")
            assert not list(jobs.glob("job.*"))
        finally:
            server.terminate()
            server.wait(timeout=5)


if __name__ == "__main__":
    arguments = sys.argv[1:]
    drop_busy = "--drop-busy" in arguments
    if drop_busy:
        arguments.remove("--drop-busy")
    updater, worker_source, worker_binary = (Path(value).resolve() for value in arguments)
    assert subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=worker_source, text=True).strip() == PIN
    ssh_client = worker_source / "scripts/ndu-build-ssh"
    assert hashlib.sha256(ssh_client.read_bytes()).hexdigest() == CLIENT_DIGEST
    with tempfile.TemporaryDirectory(prefix="p09-ssh.") as scratch:
        accept(Path(scratch), updater, ssh_client, worker_binary, shutil.which("sshd") or "/usr/sbin/sshd", drop_busy=drop_busy)
    print("P09 SSH check, test, dirty release artifact, busy, timeout, and recovery passed")
