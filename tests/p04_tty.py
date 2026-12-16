"""Exercise the package bootstrap with piped stdin and a controlling terminal."""

import errno
import json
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
    lan_answered = False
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
            if not lan_answered and b"Share read-only CPU, memory, resource pressure and service counts" in transcript:
                os.write(terminal, b"no\n")
                lan_answered = True
            elif expected and expected[0][0] in transcript:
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
def check_handoff(transcript):
    for command in (b"~/.local/bin/ndu doctor", b"~/.local/bin/ops-man tui --fixture demo", b"~/.local/bin/ndu update"):
        assert command in transcript, transcript
    assert transcript.count(b"Mesh networking") == 1, transcript
    advisory = transcript.split(b"~/.local/bin/ndu update", 1)[1]
    for text in (
        b"Mesh networking", b"TCP 43111", b"UDP 5353", b"LAN discovery (mDNS)",
        b"firewall may require permission for meshd", b"trusted networks",
        b"~/.local/bin/ndu mesh status", b"~/.local/bin/ndu doctor",
    ):
        assert text in advisory, transcript


for flag, unit_expected in (("--quiet", True), ("--binaries-only", False)):
    other = home.parent / flag.removeprefix("--")
    transcript = run(other, [bootstrap, flag], [])
    assert b"[y/N]" not in transcript, transcript
    if flag == "--binaries-only":
        check_handoff(transcript)
    else:
        assert b"Mesh networking" not in transcript, transcript
    assert not (other / ".claude/skills/ndu").exists()
    assert (other / ".config/systemd/user/ndu-meshd.service").exists() == unit_expected
transcript = run(home, [bootstrap], [prompt_path, prompt_skills])
check_handoff(transcript)
assert b"Mesh user service is active" in transcript, transcript
if b"Share read-only CPU" in transcript:
    decisions = json.loads((home / ".config/ndu/mesh-lan.json").read_text())
    assert list(decisions.values()) == ["deny"], decisions
repeat = run(home, [bootstrap], [prompt_path])
assert b"Mesh user service is active" in repeat and b"Install optional" not in repeat, repeat
