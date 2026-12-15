#!/usr/bin/env python3
"""Verify protocol/SHA256SUMS coverage, digests, and markdown relative links."""

from __future__ import annotations

import hashlib
import re
import subprocess
import unittest
from pathlib import Path

PROTOCOL_DIR = Path(__file__).resolve().parent
SHA256SUMS_PATH = PROTOCOL_DIR / "SHA256SUMS"
SUMMARY_EXAMPLE = PROTOCOL_DIR / "examples" / "summary.json"
EXPECTED_SUMMARY_SHA256 = "fafb32a6a7b526ab48c2dd40fca45ab797d0aff627081de5e41af97626c4adf5"

LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")


def verify_sha256sums(sums_path: Path = SHA256SUMS_PATH, root_dir: Path = PROTOCOL_DIR) -> int:
    """Verify every digest in SHA256SUMS and return the number of verified files."""
    lines = [ln for ln in sums_path.read_text(encoding="utf-8").splitlines() if ln.strip()]
    if not lines:
        raise AssertionError("SHA256SUMS is empty")
    for ln in lines:
        digest, rel = ln.split("  ", 1)
        target = root_dir / rel
        if not target.is_file():
            raise AssertionError(f"Missing file in SHA256SUMS: {rel}")
        actual = hashlib.sha256(target.read_bytes()).hexdigest()
        if actual != digest:
            raise AssertionError(f"Digest mismatch for {rel}: expected {digest}, got {actual}")
    return len(lines)


def verify_markdown_links(md_path: Path) -> list[str]:
    """Verify all local relative markdown links in md_path resolve to existing paths."""
    text = md_path.read_text(encoding="utf-8")
    checked: list[str] = []
    for match in LINK_RE.finditer(text):
        target = match.group(1).split("#", 1)[0]
        if not target or target.startswith(("http://", "https://", "mailto:")):
            continue
        resolved = (md_path.parent / target).resolve()
        if not resolved.exists():
            raise AssertionError(f"Broken relative link in {md_path.name}: {target}")
        checked.append(target)
    return checked


class HashAndLinkTests(unittest.TestCase):
    def test_sha256sums_covers_all_artifacts_and_passes(self) -> None:
        count = verify_sha256sums()
        expected_files = sorted(
            str(p.relative_to(PROTOCOL_DIR))
            for sub in ("examples", "schema", "fixtures")
            for p in (PROTOCOL_DIR / sub).rglob("*")
            if p.is_file()
        )
        listed_files = sorted(
            ln.split("  ", 1)[1]
            for ln in SHA256SUMS_PATH.read_text(encoding="utf-8").splitlines()
            if ln.strip()
        )
        self.assertEqual(listed_files, expected_files)
        self.assertGreaterEqual(count, 90)

        proc = subprocess.run(
            ["sha256sum", "-c", "SHA256SUMS"],
            cwd=PROTOCOL_DIR,
            capture_output=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr.decode("utf-8", errors="replace"))

    def test_summary_example_digest_unchanged(self) -> None:
        actual = hashlib.sha256(SUMMARY_EXAMPLE.read_bytes()).hexdigest()
        self.assertEqual(actual, EXPECTED_SUMMARY_SHA256)

    def test_markdown_links_resolve(self) -> None:
        readme_links = verify_markdown_links(PROTOCOL_DIR / "README.md")
        compat_links = verify_markdown_links(PROTOCOL_DIR / "COMPATIBILITY.md")
        self.assertIn("subscription.md", readme_links)
        self.assertIn("telemetry.md", readme_links)
        self.assertIn("COMPATIBILITY.md", readme_links)
        self.assertIn("SHA256SUMS", readme_links)
        self.assertTrue(compat_links)


if __name__ == "__main__":
    unittest.main()
