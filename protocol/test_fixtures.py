#!/usr/bin/env python3
"""Structural tests for Mesh v1 golden fixtures and index."""

from __future__ import annotations

import hashlib
import json
import re
import unittest
from pathlib import Path
from typing import Any

PROTOCOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = PROTOCOL_DIR.parent
INDEX_PATH = PROTOCOL_DIR / "fixtures" / "index.json"
SUMMARY_EXAMPLE = PROTOCOL_DIR / "examples" / "summary.json"
EXPECTED_SUMMARY_SHA256 = "fafb32a6a7b526ab48c2dd40fca45ab797d0aff627081de5e41af97626c4adf5"

REQUIRED_INVALID_CLASSES = (
    "unknown-version",
    "duplicate-id",
    "malformed",
    "unbounded",
    "oversized",
    "private-field",
    "bad-unit",
    "command",
)


def check_duplicate_peer_raw(raw: bytes) -> int:
    """Count raw '\"peer\"' key occurrences in UTF-8 JSON bytes."""
    text = raw.decode("utf-8")
    return len(re.findall(r'"peer"\s*:', text))


def check_omitted_cpu_expected(expected_obj: dict[str, Any]) -> None:
    ops_mon_vals = expected_obj.get("values", {}).get("ops-mon", {})
    if "cpu_percent" in ops_mon_vals:
        raise AssertionError(f"Omitted cpu_percent must not be coerced (got {ops_mon_vals['cpu_percent']!r})")


class FixtureCorpusTests(unittest.TestCase):
    def setUp(self) -> None:
        self.index = json.loads(INDEX_PATH.read_text(encoding="utf-8"))
        self.entries = self.index["fixtures"]

    def test_summary_example_unchanged(self) -> None:
        digest = hashlib.sha256(SUMMARY_EXAMPLE.read_bytes()).hexdigest()
        self.assertEqual(digest, EXPECTED_SUMMARY_SHA256)

    def test_index_covers_all_classes_and_files(self) -> None:
        seen_paths: set[str] = set()
        classes_seen: set[str] = set()
        for entry in self.entries:
            rel_path = entry["path"]
            self.assertNotIn(rel_path, seen_paths, f"duplicate index entry: {rel_path}")
            seen_paths.add(rel_path)

            fpath = REPO_ROOT / rel_path
            self.assertTrue(fpath.is_file(), f"missing fixture file: {rel_path}")

            exp_path = REPO_ROOT / entry["expected"]
            self.assertTrue(exp_path.is_file(), f"missing expected file: {entry['expected']}")
            exp_raw = exp_path.read_text(encoding="utf-8")
            self.assertTrue(exp_raw.endswith("\n"))
            exp_obj = json.loads(exp_raw)
            self.assertEqual(exp_raw, json.dumps(exp_obj, sort_keys=True, separators=(",", ":")) + "\n")

            self.assertIn(entry["kind"], ("summary", "subscription", "stream"))
            self.assertIn(entry["decision"], ("accept", "reject"))
            if entry["decision"] == "accept":
                self.assertIsNone(entry["reason"])
                self.assertEqual(exp_obj["decision"], "accept")
                self.assertIsNone(exp_obj["reason"])
            else:
                self.assertIn(entry["reason"], REQUIRED_INVALID_CLASSES)
                classes_seen.add(entry["reason"])
                self.assertEqual(exp_obj, {"decision": "reject", "reason": entry["reason"]})

        for cls in REQUIRED_INVALID_CLASSES:
            self.assertIn(cls, classes_seen, f"missing invalid class in index: {cls}")

    def test_oversize_fixture_is_16385_bytes(self) -> None:
        oversize = PROTOCOL_DIR / "fixtures" / "invalid" / "unbounded" / "summary-oversize-16385.json"
        raw = oversize.read_bytes()
        self.assertEqual(len(raw), 16385)

    def test_versioned_p07_cases_refer_to_distinct_indexed_fixtures(self) -> None:
        corpus = self.index["p07"]
        self.assertEqual(corpus["version"], 1)
        self.assertEqual(set(corpus["scenarios"]), {
            "5-second-sampling", "3-missed-intervals", "12-missed-intervals",
            "exact-boundaries", "delayed-provider", "message-loss", "restart",
        })
        indexed = {entry["path"]: entry for entry in self.entries}
        for scenario, fixtures in corpus["scenarios"].items():
            with self.subTest(scenario=scenario):
                self.assertTrue(fixtures)
                self.assertEqual(len(fixtures), len(set(fixtures)))
                self.assertTrue(set(fixtures) <= indexed.keys())

        sample, = corpus["scenarios"]["5-second-sampling"]
        frames = [json.loads(line) for line in (REPO_ROOT / sample).read_bytes().splitlines()]
        limits = json.loads((PROTOCOL_DIR / "schema/limits.json").read_bytes())
        self.assertEqual(limits["sample_interval_ms"], 5000)
        self.assertEqual([frame["seq"] for frame in frames], [0, 1, 2, 3])
        self.assertEqual(
            [frame["providers"]["ops-mon"]["age_ms"] for frame in frames],
            [0, 5000, 10000, 15000],
        )

    def test_duplicate_peer_key_raw_and_last_key_wins_proof(self) -> None:
        dup_path = PROTOCOL_DIR / "fixtures" / "invalid" / "duplicate-id" / "summary-duplicate-peer-key.json"
        raw = dup_path.read_bytes()
        self.assertGreaterEqual(check_duplicate_peer_raw(raw), 2)

        # Standard json.loads silently overwrites the first "peer" key (last-key-wins)
        parsed = json.loads(raw.decode("utf-8"))
        self.assertEqual(parsed["peer"], "11111111-2222-4333-8444-555555555555")

        # Rejecting object_pairs_hook catches the duplicate key
        def reject_dups(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
            out: dict[str, Any] = {}
            for k, v in pairs:
                if k in out:
                    raise ValueError(f"duplicate key: {k}")
                out[k] = v
            return out

        with self.assertRaises(ValueError):
            json.loads(raw.decode("utf-8"), object_pairs_hook=reject_dups)

    def test_omitted_cpu_expected_has_no_zero_coercion(self) -> None:
        exp_path = PROTOCOL_DIR / "fixtures" / "expected" / "summary-omitted-cpu.json"
        exp_obj = json.loads(exp_path.read_text(encoding="utf-8"))
        check_omitted_cpu_expected(exp_obj)


if __name__ == "__main__":
    unittest.main()
