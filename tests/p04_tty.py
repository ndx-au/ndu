"""Exercise the package bootstrap with piped stdin and a controlling terminal."""

import errno
import os
import pty
import select
import signal
import sys
import time
from pathlib import Path


def run(home, flags, answers):
    home.mkdir(exist_ok=True)
    (home / ".claude").mkdir(exist_ok=True)
    pid, terminal = pty.fork()
    if pid == 0:
        os.environ["HOME"] = str(home)
        os.environ["XDG_CONFIG_HOME"] = str(home / ".config")
        os.execl(
            "/bin/sh", "sh", "-ec",
            'bootstrap=$1; shift; cat "$bootstrap" | sh -s -- --manifest manifest.json --pinned-key "$NDU_TEST_PIN" "$@"',
            "sh", *flags,
        )
    expected = list(answers)
    transcript = b""
    deadline = time.monotonic() + 25
    try:
        while select.select([terminal], [], [], max(0, deadline - time.monotonic()))[0]:
            try:
                chunk = os.read(terminal, 8192)
            except OSError as error:
                if error.errno == errno.EIO:
                    break
                raise
            if not chunk:
                break
            transcript += chunk
            if expected and expected[0][0] in transcript:
                _, answer = expected.pop(0)
                os.write(terminal, answer + b"\n")
        else:
            os.killpg(pid, signal.SIGKILL)
            raise AssertionError(f"Timed out waiting for the bootstrap: {transcript!r}")
    finally:
        os.close(terminal)
        _, status = os.waitpid(pid, 0)
    assert status == 0 and not expected, transcript
    return transcript


home = Path(os.environ["HOME"])
bootstrap = sys.argv[1]
prompt_path = (b"to PATH in", b"no")
prompt_skills = (b"Install optional NDU agent skills", b"yes")
prompt_mesh = (b"Enable and start meshd", b"yes")
for flag in ("--quiet", "--binaries-only"):
    other = home.parent / flag.removeprefix("--")
    transcript = run(other, [bootstrap, flag], [])
    assert b"[y/N]" not in transcript, transcript
    assert not (other / ".claude/skills/ndu").exists()
    assert not (other / ".config/systemd/user/ndu-meshd.service").exists()
transcript = run(home, [bootstrap], [prompt_path, prompt_skills, prompt_mesh])
assert b"enabled and active" in transcript, transcript
assert b"Mesh degraded" in transcript, transcript  # The fake manager never starts a process.
repeat = run(home, [bootstrap], [prompt_path])
assert b"already active" in repeat and b"Install optional" not in repeat, repeat
