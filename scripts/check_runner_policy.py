#!/usr/bin/env python3
"""Reject workflow definitions and inconsistent private-build policy."""
import argparse
from pathlib import Path
import subprocess
import sys

GUIDES = ("AGENTS.md", "ops-man/AGENTS.md", "ops-mon/AGENTS.md",
          "resource-cop/AGENTS.md", "sleepi/AGENTS.md")
WARNING = "**This is a public repository. Do not leak private or protected information into it.**"


def git(*args):
    return subprocess.check_output(["git", *args], text=True)


def validate(commit=None):
    if commit:
        files = git("ls-tree", "-rz", "--name-only", commit, "--", ".github/workflows").split("\0")
    else:
        root = Path(".github/workflows")
        files = [str(path) for path in root.rglob("*")]
    if any(path.lower().endswith((".yml", ".yaml")) for path in files):
        raise ValueError(f"workflow present in {commit or 'working tree'}")
    for name in GUIDES:
        body = git("show", f"{commit}:{name}") if commit else Path(name).read_text()
        if not body.startswith(WARNING + "\n") or any(rule not in body for rule in (
                "Never use GitHub-hosted runners", "Never compile on the coordinator",
                "Keep GitHub workflows disabled", "docs/private-builds.md")):
            raise ValueError(f"inconsistent build policy in {name} at {commit or 'working tree'}")


def pre_push(lines):
    checked = set()
    for line in lines:
        _, local, _, remote = line.split()
        if not local.strip("0"):
            continue
        tip = git("rev-parse", "--verify", local + "^{commit}").strip()
        exclusions = ["--not", "--remotes=origin"] if not remote.strip("0") else ["^" + remote]
        for commit in [tip, *git("rev-list", tip, *exclusions).splitlines()]:
            if commit not in checked:
                validate(commit)
                checked.add(commit)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pre-push", action="store_true")
    args = parser.parse_args()
    try:
        if args.pre_push:
            pre_push(sys.stdin)
        else:
            validate()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Private build policy blocked publication. {error}")


if __name__ == "__main__":
    main()
