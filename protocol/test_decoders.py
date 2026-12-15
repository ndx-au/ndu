#!/usr/bin/env python3
"""Cross-decoder parity tests for Python and Rust Mesh v1 decoders."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path

PROTOCOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = PROTOCOL_DIR.parent
INDEX_PATH = PROTOCOL_DIR / "fixtures" / "index.json"
PY_DECODE = PROTOCOL_DIR / "decode.py"


def get_rust_decoder() -> Path:
    subprocess.run(
        ["cargo", "build", "--locked", "--quiet", "--bin", "mesh-decode"],
        cwd=REPO_ROOT,
        check=True,
    )
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", str(REPO_ROOT / "target")))
    bin_path = target_dir / "debug" / "mesh-decode"
    if not bin_path.is_file():
        raise FileNotFoundError(f"Missing Rust decoder binary: {bin_path}")
    return bin_path


class DecoderParityTests(unittest.TestCase):
    rust_bin: Path

    @classmethod
    def setUpClass(cls) -> None:
        cls.rust_bin = get_rust_decoder()

    def test_all_golden_fixtures_match_python_rust_and_expected(self) -> None:
        index = json.loads(INDEX_PATH.read_text(encoding="utf-8"))
        entries = index["fixtures"]
        self.assertGreaterEqual(len(entries), 44)

        for entry in entries:
            kind = entry["kind"]
            fpath = REPO_ROOT / entry["path"]
            exp_path = REPO_ROOT / entry["expected"]
            exp_bytes = exp_path.read_bytes()

            py_proc = subprocess.run(
                [sys.executable, "-B", str(PY_DECODE), kind, str(fpath)],
                capture_output=True,
                check=False,
            )
            rs_proc = subprocess.run(
                [str(self.rust_bin), kind, str(fpath)],
                capture_output=True,
                check=False,
            )

            with self.subTest(fixture=entry["path"]):
                self.assertEqual(py_proc.returncode, rs_proc.returncode)
                self.assertEqual(py_proc.stdout, rs_proc.stdout)
                self.assertEqual(py_proc.stderr, rs_proc.stderr)

                if entry["decision"] == "accept":
                    self.assertEqual(py_proc.returncode, 0)
                    self.assertEqual(py_proc.stderr, b"")
                    self.assertEqual(py_proc.stdout, exp_bytes)
                else:
                    expected_err = f"reason={entry['reason']}\n".encode("utf-8")
                    self.assertEqual(py_proc.returncode, 2)
                    self.assertEqual(py_proc.stdout, b"")
                    self.assertEqual(py_proc.stderr, expected_err)
                    self.assertEqual(json.loads(exp_bytes), {"decision": "reject", "reason": entry["reason"]})


if __name__ == "__main__":
    unittest.main()
