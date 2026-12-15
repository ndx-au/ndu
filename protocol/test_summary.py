#!/usr/bin/env python3
"""Tests for Mesh v1 telemetry summary schema, limits, and freshness classification."""

from __future__ import annotations

import hashlib
import json
import math
import re
import unittest
from pathlib import Path
from typing import Any

PROTOCOL_DIR = Path(__file__).resolve().parent
SUMMARY_EXAMPLE = PROTOCOL_DIR / "examples" / "summary.json"
SUMMARY_SCHEMA_PATH = PROTOCOL_DIR / "schema" / "summary.schema.json"
LIMITS_PATH = PROTOCOL_DIR / "schema" / "limits.json"
TELEMETRY_MD = PROTOCOL_DIR / "telemetry.md"

EXPECTED_SUMMARY_SHA256 = "fafb32a6a7b526ab48c2dd40fca45ab797d0aff627081de5e41af97626c4adf5"


def classify_freshness(age_ms: int, limits: dict[str, Any]) -> str:
    """Classify provider freshness using age_ms and limits.json only."""
    if type(age_ms) is not int or age_ms < 0 or age_ms > limits["max_age_ms"]:
        raise ValueError(f"invalid age_ms: {age_ms!r}")
    if age_ms <= limits["stale_after_ms"]:
        return "fresh"
    if age_ms <= limits["expiry_after_ms"]:
        return "stale"
    return "expired"


def normalize_summary_values(frame: dict[str, Any], limits: dict[str, Any]) -> tuple[dict[str, str], dict[str, dict[str, Any]]]:
    """Classify freshness and copy only present measurement keys (never coerce missing to 0)."""
    freshness: dict[str, str] = {}
    values: dict[str, dict[str, Any]] = {}
    for pname, pdata in frame["providers"].items():
        freshness[pname] = classify_freshness(pdata["age_ms"], limits)
        if freshness[pname] == "expired":
            values[pname] = {}
        else:
            values[pname] = {k: v for k, v in pdata.items() if k != "age_ms"}
    return freshness, values


def validate_summary_schema(doc: Any, schema: dict[str, Any]) -> list[str]:
    """Minimal stdlib-only JSON Schema draft 2020-12 validator for summary.schema.json."""
    errors: list[str] = []

    def check(val: Any, sch: dict[str, Any], path: str) -> None:
        t = sch.get("type")
        if t == "object":
            if not isinstance(val, dict):
                errors.append(f"{path}: expected object")
                return
            for req in sch.get("required", []):
                if req not in val:
                    errors.append(f"{path}: missing required key {req}")
            props = sch.get("properties", {})
            addl = sch.get("additionalProperties", True)
            for k, v in val.items():
                if k in props:
                    check(v, props[k], f"{path}.{k}")
                elif addl is False:
                    errors.append(f"{path}: additional property {k!r} forbidden")
        elif t == "string":
            if not isinstance(val, str):
                errors.append(f"{path}: expected string")
                return
            if "minLength" in sch and len(val) < sch["minLength"]:
                errors.append(f"{path}: shorter than minLength")
            if "maxLength" in sch and len(val) > sch["maxLength"]:
                errors.append(f"{path}: longer than maxLength")
            if "pattern" in sch and not re.match(sch["pattern"], val):
                errors.append(f"{path}: pattern mismatch")
        elif t == "integer":
            if type(val) is not int:
                errors.append(f"{path}: expected integer")
                return
            if "minimum" in sch and val < sch["minimum"]:
                errors.append(f"{path}: below minimum")
            if "maximum" in sch and val > sch["maximum"]:
                errors.append(f"{path}: above maximum")
        elif t == "number":
            if type(val) not in (int, float) or not math.isfinite(val):
                errors.append(f"{path}: expected finite number")
                return
            if "minimum" in sch and val < sch["minimum"]:
                errors.append(f"{path}: below minimum")
            if "maximum" in sch and val > sch["maximum"]:
                errors.append(f"{path}: above maximum")

        if "const" in sch and (val != sch["const"] or type(val) is not type(sch["const"])):
            errors.append(f"{path}: expected const {sch['const']!r}")
        if "enum" in sch and val not in sch["enum"]:
            errors.append(f"{path}: value {val!r} not in enum")

    check(doc, schema, "$")
    return errors


class SummaryTests(unittest.TestCase):
    def setUp(self) -> None:
        self.schema = json.loads(SUMMARY_SCHEMA_PATH.read_text(encoding="utf-8"))
        self.limits = json.loads(LIMITS_PATH.read_text(encoding="utf-8"))
        self.example = json.loads(SUMMARY_EXAMPLE.read_text(encoding="utf-8"))

    def test_telemetry_doc_covers_requirements(self) -> None:
        text = TELEMETRY_MD.read_text(encoding="utf-8")
        for needle in (
            "16384",
            "9007199254740991",
            "15000",
            "60000",
            "86400000",
            "unknown-version",
            "duplicate-id",
            "private-field",
            "bad-unit",
            "hostname",
            "1000 * 2^attempt",
        ):
            self.assertIn(needle, text)

    def test_example_hash_and_schema_valid(self) -> None:
        digest = hashlib.sha256(SUMMARY_EXAMPLE.read_bytes()).hexdigest()
        self.assertEqual(digest, EXPECTED_SUMMARY_SHA256)
        self.assertEqual(self.schema["$schema"], "https://json-schema.org/draft/2020-12/schema")
        self.assertEqual(validate_summary_schema(self.example, self.schema), [])

    def test_limits_match_schema_maxima(self) -> None:
        self.assertEqual(self.limits["max_frame_bytes"], 16384)
        self.assertEqual(self.limits["sample_interval_ms"], 5000)
        self.assertEqual(self.limits["stale_after_ms"], 15000)
        self.assertEqual(self.limits["expiry_after_ms"], 60000)
        self.assertEqual(self.limits["max_age_ms"], 86400000)
        self.assertEqual(self.limits["reconnect_base_ms"], 1000)
        self.assertEqual(self.limits["reconnect_cap_ms"], 60000)

        ops_mon_props = self.schema["properties"]["providers"]["properties"]["ops-mon"]["properties"]
        rcop_props = self.schema["properties"]["providers"]["properties"]["resource-cop"]["properties"]
        self.assertEqual(ops_mon_props["age_ms"]["maximum"], self.limits["max_age_ms"])
        self.assertEqual(ops_mon_props["cpu_percent"]["minimum"], self.limits["cpu_percent_min"])
        self.assertEqual(ops_mon_props["cpu_percent"]["maximum"], self.limits["cpu_percent_max"])
        self.assertEqual(rcop_props["pressure"]["enum"], self.limits["pressure_enum"])

    def test_freshness_boundaries_and_omitted_cpu(self) -> None:
        self.assertEqual(classify_freshness(15000, self.limits), "fresh")
        self.assertEqual(classify_freshness(15001, self.limits), "stale")
        self.assertEqual(classify_freshness(20000, self.limits), "stale")
        self.assertEqual(classify_freshness(60000, self.limits), "stale")
        self.assertEqual(classify_freshness(60001, self.limits), "expired")
        self.assertEqual(classify_freshness(70000, self.limits), "expired")

        frame = {
            "version": 1,
            "peer": "7c2a9cb6-8b39-4e58-a69e-b2cb3648d799",
            "session": "e40a491c-ade4-4410-b2c6-244dd561e208",
            "seq": 1,
            "providers": {
                "ops-mon": {"age_ms": 15000, "memory_available_bytes": 1024},
                "resource-cop": {"age_ms": 70000, "pressure": "normal"},
            },
        }
        self.assertEqual(validate_summary_schema(frame, self.schema), [])
        freshness, values = normalize_summary_values(frame, self.limits)
        self.assertEqual(freshness, {"ops-mon": "fresh", "resource-cop": "expired"})
        self.assertNotIn("cpu_percent", values["ops-mon"])
        self.assertEqual(values["resource-cop"], {})

    def test_reject_invalid_frames(self) -> None:
        base = {
            "version": 1,
            "peer": "7c2a9cb6-8b39-4e58-a69e-b2cb3648d799",
            "session": "e40a491c-ade4-4410-b2c6-244dd561e208",
            "seq": 1,
            "providers": {"ops-mon": {"age_ms": 100}},
        }
        no_age = dict(base, providers={"ops-mon": {"cpu_percent": 10.0}})
        self.assertTrue(validate_summary_schema(no_age, self.schema))

        ops_man = dict(base, providers={"ops-man": {"age_ms": 100}})
        self.assertTrue(validate_summary_schema(ops_man, self.schema))

        bad_pressure = dict(base, providers={"resource-cop": {"age_ms": 100, "pressure": "high"}})
        self.assertTrue(validate_summary_schema(bad_pressure, self.schema))

        bad_cpu = dict(base, providers={"ops-mon": {"age_ms": 100, "cpu_percent": 101}})
        self.assertTrue(validate_summary_schema(bad_cpu, self.schema))


if __name__ == "__main__":
    unittest.main()
