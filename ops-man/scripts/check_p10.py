"""Verify P10 CLI alignment, terminal/branding fallbacks, legacy fallbacks, and doc accuracy."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from jsonschema import Draft202012Validator
from terminal import terminal

if not __debug__:
    raise SystemExit("Assertions required")

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(sys.argv[1]).resolve(strict=True)
SCHEMA = json.loads((ROOT / "docs/schema-v1.json").read_text())
VALIDATOR = Draft202012Validator(SCHEMA)
WIKI_URL = "https://github.com/ndx-au/ops-man/wiki"


def rejects(label, exc_type, fn, *args):
    try:
        fn(*args)
    except exc_type:
        print("REJECTED", label)
    else:
        raise AssertionError(f"Missed known-bad control: {label}")


def run_raw(args, env_dir, timeout=6):
    return subprocess.run(
        [BIN, *args],
        cwd=env_dir,
        timeout=timeout,
        capture_output=True,
        stdin=subprocess.DEVNULL,
        env={"PATH": str(env_dir), "HOME": str(env_dir), "TMPDIR": str(env_dir)},
    )


def parse_single_json(raw):
    text = raw.decode("utf-8")
    obj = json.loads(text)
    VALIDATOR.validate(obj)
    return obj


def check_human_usage(res, args):
    assert res.returncode == 2, (args, res.returncode, res.stderr)
    assert res.stdout == b"", (args, res.stdout)
    err = res.stderr.decode("utf-8")
    assert "Usage:" in err, (args, err)
    assert "Example:" in err, (args, err)
    assert WIKI_URL in err, (args, err)


def check_cli_alignment(scratch):
    # Unusable human invocations must exit 2, keep stdout empty, and print usage + example + wiki to stderr.
    for args in (
        ["--bogus-flag"],
        ["services", "--id"],
        ["bogus"],
        ["status", "--fixture", "bogus"],
        ["tui"],
        ["--replay", "nonexistent.json"],
    ):
        res = run_raw(args, scratch)
        check_human_usage(res, args)

    # Bare defaults must stay intact.
    for args in ([], ["--help"], ["-h"]):
        res = run_raw(args, scratch)
        assert res.returncode == 0, (args, res)
        assert res.stderr == b"", (args, res.stderr)
        out = res.stdout.decode("utf-8")
        assert "Usage:" in out and WIKI_URL in out, (args, out)

    ver = run_raw(["--version"], scratch)
    assert ver.returncode == 0 and ver.stderr == b""
    assert ver.stdout.decode("utf-8").startswith("ops-man ")

    # Bare --json and --mesh --fixture demo --json must emit exactly one valid JSON object.
    for args, expected_code in (
        (["--json"], 0),
        (["--mesh", "--fixture", "demo", "--json"], 0),
        (["--bogus-flag", "--json"], 2),
        (["services", "--id", "--json"], 2),
        (["bogus", "--json"], 2),
        (["tui", "--json"], 2),
        (["--replay", "nonexistent.json", "--json"], 2),
    ):
        res = run_raw(args, scratch)
        assert res.returncode == expected_code, (args, res.returncode, res.stderr)
        assert res.stderr == b"", (args, res.stderr)
        obj = parse_single_json(res.stdout)
        if expected_code == 2:
            assert obj["outcome"] == "invalid", (args, obj)

    print("CLI alignment and JSON isolation passed")


def check_branding_assets():
    f78 = ROOT / "docs/branding/ndx-ascii-78.txt"
    f80 = ROOT / "docs/branding/ndx-ascii-80.txt"
    assert f78.is_file() and f80.is_file()
    lines78 = f78.read_text().splitlines()
    lines80 = f80.read_text().splitlines()
    assert len(lines78) == 36 and max(len(l) for l in lines78) <= 78
    assert len(lines80) == 37 and max(len(l) for l in lines80) <= 81
    print("Branding asset dimensions passed")


def check_terminal_and_branding(scratch):
    env = {"PATH": str(scratch), "HOME": str(scratch), "TMPDIR": str(scratch)}

    # 80x24 Unicode
    with terminal(BIN, (80, 24), fixture="demo", **env) as tty:
        screen = tty.wait("NDX // OPS MAN", "[1 Overview]", "[REPLAY]", "[READ-ONLY]")
        assert "█" not in screen, "Full tall mark should not render at 80x24"
        tty.quit()

    # 80x24 ASCII + no-color fallback
    with terminal(BIN, (80, 24), fixture="demo", flags=("--ascii", "--no-color"), **env) as tty:
        screen = tty.wait("[NDX] OPS MAN", "[1 Overview]", "[REPLAY]")
        assert all(ord(c) < 128 for c in screen), f"Non-ASCII in --ascii mode: {screen}"
        tty.quit()

    # 120x40 Diagnostics with Wiki pointer and clean layout
    with terminal(BIN, (120, 40), fixture="demo", **env) as tty:
        tty.wait("NDX // OPS MAN", "[1 Overview]")
        diag = tty.wait("[6 Diagnostics]", "Wiki", WIKI_URL, keys=b"6")
        assert "█" not in diag, "Full tall mark should not render below 42 rows"
        tty.quit()

    # Tall terminal >= 80x42 body renders embedded NDX mark in Diagnostics
    with terminal(BIN, (90, 52), fixture="demo", **env) as tty:
        tty.wait("NDX // OPS MAN", "[1 Overview]")
        diag = tty.wait("[6 Diagnostics]", "Wiki", "████", keys=b"6")
        assert "████" in diag
        tty.quit()

    # Below-minimum narrow fallback
    with terminal(BIN, (31, 11), fixture="demo", **env) as tty:
        narrow = tty.wait("q quit | Resize to 80x24")
        tty.quit()

    print("Terminal sizes and NDU branding fallbacks passed")
    return narrow


def check_legacy_fallbacks(scratch):
    # Live with no providers -> exit 4, mode live, no silent demo fallback
    res = run_raw(["status", "--json"], scratch)
    assert res.returncode == 4 and res.stderr == b""
    live = parse_single_json(res.stdout)
    assert live["mode"] == "live" and not live["data"]
    assert all(s["state"] != "fresh" for s in live["sources"].values())

    # Legacy / incompatible provider fallbacks
    for fixture, expected_code, source, expected_state in (
        ("none", 4, "rcop", "unavailable"),
        ("partial", 3, "rcop", "unavailable"),
        ("rcop-unsupported", 3, "rcop", "unsupported"),
        ("rcop-major", 3, "rcop", "unsupported"),
        ("sleepi-unsupported", 3, "sleepi", "unsupported"),
        ("sleepi-major", 3, "sleepi", "unsupported"),
    ):
        res = run_raw(["status", "--fixture", fixture, "--json"], scratch)
        assert res.returncode == expected_code, (fixture, res)
        assert res.stderr == b""
        obj = parse_single_json(res.stdout)
        assert obj["sources"][source]["state"] == expected_state, (fixture, obj)

    print("Legacy and incompatible provider fallbacks passed")
    return live


def check_docs_and_examples(scratch):
    for rel in ("README.md", "docs/contracts.md", "docs/distribution.md", "docs/terminal.md"):
        text = (ROOT / rel).read_text()
        assert WIKI_URL in text, f"Missing wiki URL in {rel}"
        assert "ndx-au/ndu" in text or "NDU" in text, f"Missing NDU reference in {rel}"

    # Verify documented CLI examples against actual built binary
    for args, expected_codes in (
        (["capabilities", "--json"], {0}),
        (["doctor", "--json"], {0, 3, 4}),
        (["status", "--fixture", "demo", "--json"], {0}),
        (["services", "--fixture", "demo", "--id", "indexer", "--json"], {0}),
        (["events", "--fixture", "demo", "--samples", "2", "--json"], {0}),
        (["--mesh", "--fixture", "demo", "--json"], {0}),
        (["status", "--fixture", "partial", "--json"], {3}),
    ):
        res = run_raw(args, scratch, timeout=15)
        assert res.returncode in expected_codes, (args, res.returncode, res.stderr)
        assert res.stderr == b""
        parse_single_json(res.stdout)

    print("Documentation pointers and binary examples passed")


def main():
    check_branding_assets()
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        check_cli_alignment(scratch)
        narrow = check_terminal_and_branding(scratch)
        live = check_legacy_fallbacks(scratch)
        check_docs_and_examples(scratch)

        # Known-bad controls
        demo_raw = run_raw(["status", "--fixture", "demo", "--json"], scratch).stdout
        rejects("mixed stdout diagnostics on --json", json.JSONDecodeError, parse_single_json, b"warn: debug\n" + demo_raw)

        def require_resize_msg(screen_text):
            assert "Resize to 80x24" in screen_text

        rejects("unguarded narrow-terminal overflow", AssertionError, require_resize_msg, narrow.replace("Resize to 80x24", ""))

        def require_wiki_on_stderr(res):
            check_human_usage(res, ["bogus"])

        bad_proc = subprocess.CompletedProcess(args=["bogus"], returncode=2, stdout=b"", stderr=b"Usage: ops-man\nExample: ops-man status\n")
        rejects("missing wiki pointer on unusable human invocation", AssertionError, require_wiki_on_stderr, bad_proc)

        def require_live_mode(obj):
            assert obj["mode"] == "live"

        rejects("silent demo fallback", AssertionError, require_live_mode, parse_single_json(demo_raw))
        assert live["mode"] == "live"

    print("P10 verification passed")


if __name__ == "__main__":
    main()
