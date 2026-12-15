#!/usr/bin/env python3
"""Tests for Mesh v1 subscription schemas, examples, and stateless negotiator."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import unittest
from pathlib import Path
from typing import Any

PROTOCOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = PROTOCOL_DIR.parent
NEGOTIATE = PROTOCOL_DIR / "negotiate.py"
REQ_SCHEMA_PATH = PROTOCOL_DIR / "schema" / "subscription.schema.json"
RES_SCHEMA_PATH = PROTOCOL_DIR / "schema" / "subscription-result.schema.json"
SUB_EXAMPLE_PATH = PROTOCOL_DIR / "examples" / "subscribe.json"
SUBD_EXAMPLE_PATH = PROTOCOL_DIR / "examples" / "subscribed.json"
SPEC_PATH = PROTOCOL_DIR / "subscription.md"

sys.path.insert(0, str(PROTOCOL_DIR))
import negotiate  # noqa: E402


def validate_against_schema(doc: Any, schema: dict[str, Any]) -> list[str]:
    """Minimal draft 2020-12 validator for subscription schemas (stdlib only)."""
    errors: list[str] = []

    def check(val: Any, sch: dict[str, Any], path: str) -> None:
        expected_type = sch.get("type")
        if expected_type == "object":
            if not isinstance(val, dict):
                errors.append(f"{path}: expected object")
                return
            for req in sch.get("required", []):
                if req not in val:
                    errors.append(f"{path}: missing required key {req}")
            props = sch.get("properties", {})
            addl = sch.get("additionalProperties", True)
            prop_names = sch.get("propertyNames")
            for k, v in val.items():
                if prop_names is not None:
                    check(k, prop_names, f"{path}.<key:{k}>")
                if k in props:
                    check(v, props[k], f"{path}.{k}")
                elif addl is False:
                    errors.append(f"{path}: additional property {k!r} forbidden")
                elif isinstance(addl, dict):
                    check(v, addl, f"{path}.{k}")
            if "minProperties" in sch and len(val) < sch["minProperties"]:
                errors.append(f"{path}: fewer than minProperties")
            if "maxProperties" in sch and len(val) > sch["maxProperties"]:
                errors.append(f"{path}: more than maxProperties")
        elif expected_type == "array":
            if not isinstance(val, list):
                errors.append(f"{path}: expected array")
                return
            if "minItems" in sch and len(val) < sch["minItems"]:
                errors.append(f"{path}: fewer than minItems")
            if "maxItems" in sch and len(val) > sch["maxItems"]:
                errors.append(f"{path}: more than maxItems")
            if sch.get("uniqueItems") and len(set(val)) != len(val):
                errors.append(f"{path}: duplicate items")
            item_sch = sch.get("items")
            if isinstance(item_sch, dict):
                for idx, item in enumerate(val):
                    check(item, item_sch, f"{path}[{idx}]")
        elif expected_type == "string":
            if not isinstance(val, str):
                errors.append(f"{path}: expected string")
                return
            if "minLength" in sch and len(val) < sch["minLength"]:
                errors.append(f"{path}: shorter than minLength")
            if "maxLength" in sch and len(val) > sch["maxLength"]:
                errors.append(f"{path}: longer than maxLength")
            if "pattern" in sch and not re.match(sch["pattern"], val):
                errors.append(f"{path}: pattern mismatch")
        elif expected_type == "integer":
            if type(val) is not int:
                errors.append(f"{path}: expected integer")
                return
        elif expected_type == "null":
            if val is not None:
                errors.append(f"{path}: expected null")
                return

        if "const" in sch and (val != sch["const"] or type(val) is not type(sch["const"])):
            errors.append(f"{path}: expected const {sch['const']!r}")
        if "enum" in sch and val not in sch["enum"]:
            errors.append(f"{path}: value {val!r} not in enum")

    check(doc, schema, "$")
    return errors


def run_negotiate(input_bytes: bytes | None = None, file_path: Path | None = None) -> subprocess.CompletedProcess[bytes]:
    cmd = [sys.executable, "-B", str(NEGOTIATE)]
    if file_path is not None:
        cmd.append(str(file_path))
    return subprocess.run(cmd, input=input_bytes, capture_output=True, check=False)


class SubscriptionTests(unittest.TestCase):
    def test_spec_documents_required_contracts(self) -> None:
        text = SPEC_PATH.read_text(encoding="utf-8")
        for needle in (
            "${XDG_RUNTIME_DIR}/ndu/meshd.sock",
            "0700",
            "0600",
            "XDG_RUNTIME_DIR",
            "0.0.0.0",
            "label",
            "ops-mon.sample",
            "resource-cop.pressure",
            "sleepi.aggregate",
            "ops-man.inspect",
            "ops-man.command",
        ):
            self.assertIn(needle, text)

    def test_schemas_and_examples_valid(self) -> None:
        req_schema = json.loads(REQ_SCHEMA_PATH.read_text(encoding="utf-8"))
        res_schema = json.loads(RES_SCHEMA_PATH.read_text(encoding="utf-8"))
        self.assertEqual(req_schema["$schema"], "https://json-schema.org/draft/2020-12/schema")
        self.assertEqual(res_schema["$schema"], "https://json-schema.org/draft/2020-12/schema")
        self.assertIs(req_schema["additionalProperties"], False)
        self.assertIs(res_schema["additionalProperties"], False)

        sub_example = json.loads(SUB_EXAMPLE_PATH.read_text(encoding="utf-8"))
        subd_example = json.loads(SUBD_EXAMPLE_PATH.read_text(encoding="utf-8"))
        self.assertEqual(validate_against_schema(sub_example, req_schema), [])
        self.assertEqual(validate_against_schema(subd_example, res_schema), [])

        bad_extra = dict(sub_example, extra="nope")
        self.assertTrue(validate_against_schema(bad_extra, req_schema))

    def test_negotiate_valid_example(self) -> None:
        proc = run_negotiate(file_path=SUB_EXAMPLE_PATH)
        self.assertEqual(proc.returncode, 0)
        self.assertEqual(proc.stderr, b"")
        expected = SUBD_EXAMPLE_PATH.read_bytes()
        self.assertEqual(proc.stdout, expected)
        parsed = json.loads(proc.stdout.decode("utf-8"))
        self.assertEqual(parsed["results"]["ops-mon.sample"], "supported")
        self.assertEqual(parsed["results"]["command"], "unsupported")

    def test_negotiate_unsubscribe_and_status(self) -> None:
        for op_in, op_out in [("unsubscribe", "unsubscribed"), ("status", "status")]:
            req = {
                "version": 1,
                "op": op_in,
                "client": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
                "capabilities": ["ops-mon.sample"],
            }
            proc = run_negotiate(input_bytes=json.dumps(req).encode("utf-8"))
            self.assertEqual(proc.returncode, 0)
            parsed = json.loads(proc.stdout.decode("utf-8"))
            self.assertEqual(parsed["op"], op_out)

    def test_reject_command_op(self) -> None:
        for action in ("command", "shell", "forward", "wake", "stop", "cancel", "rpc"):
            req = {
                "version": 1,
                "op": action,
                "client": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
                "capabilities": ["ops-mon.sample"],
            }
            proc = run_negotiate(input_bytes=json.dumps(req).encode("utf-8"))
            self.assertEqual(proc.returncode, 2)
            self.assertEqual(proc.stdout, b"")
            self.assertEqual(proc.stderr, b"reason=command\n")

    def test_reject_unknown_version_duplicate_unbounded_malformed(self) -> None:
        base = {
            "version": 1,
            "op": "subscribe",
            "client": "9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
            "capabilities": ["ops-mon.sample"],
        }

        # unknown-version
        for bad_ver in (2, "1", True):
            req = dict(base, version=bad_ver)
            proc = run_negotiate(input_bytes=json.dumps(req).encode("utf-8"))
            self.assertEqual(proc.returncode, 2)
            self.assertEqual(proc.stdout, b"")
            self.assertEqual(proc.stderr, b"reason=unknown-version\n")

        # duplicate capability
        dup_cap = dict(base, capabilities=["ops-mon.sample", "ops-mon.sample"])
        proc = run_negotiate(input_bytes=json.dumps(dup_cap).encode("utf-8"))
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stderr, b"reason=duplicate-id\n")

        # duplicate JSON key
        dup_key = b'{"version":1,"version":1,"op":"subscribe","client":"9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d","capabilities":["ops-mon.sample"]}'
        proc = run_negotiate(input_bytes=dup_key)
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stderr, b"reason=duplicate-id\n")

        # 65-char capability
        long_cap = dict(base, capabilities=["a" * 65])
        proc = run_negotiate(input_bytes=json.dumps(long_cap).encode("utf-8"))
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stderr, b"reason=unbounded\n")

        # >16384 byte frame
        padded = json.dumps(base).encode("utf-8") + b" " * 16385
        proc = run_negotiate(input_bytes=padded)
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stderr, b"reason=unbounded\n")

        # unknown capability name -> malformed
        unknown_cap = dict(base, capabilities=["ops-mon.unknown"])
        proc = run_negotiate(input_bytes=json.dumps(unknown_cap).encode("utf-8"))
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stderr, b"reason=malformed\n")

        # trailing junk -> malformed
        trailing = json.dumps(base).encode("utf-8") + b" junk"
        proc = run_negotiate(input_bytes=trailing)
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(proc.stderr, b"reason=malformed\n")

    def test_unshare_no_network_succeeds(self) -> None:
        # The hosted runner restricts unprivileged user namespaces. Create only
        # the network namespace with sudo and drop privileges before Python runs.
        if os.environ.get("NDU_TEST_SUDO_UNSHARE") == "1":
            uid, gid = os.getuid(), os.getgid()
            isolate = [
                "sudo", "-n", "unshare", "--net", "--",
                "setpriv", "--reuid", str(uid), "--regid", str(gid),
                "--clear-groups", "--no-new-privs", "--",
            ]
        else:
            uid, gid = 0, 0  # Mapped to the calling user and group.
            isolate = ["unshare", "--map-root-user", "--net", "--"]

        run_isolated = """
import os
import sys

if os.readlink('/proc/self/ns/net') == sys.argv[1]:
    sys.exit('network namespace was not replaced')
if (os.geteuid(), os.getegid()) != (int(sys.argv[2]), int(sys.argv[3])):
    sys.exit('unexpected negotiator credentials')
os.execv(sys.executable, [sys.executable, '-B', *sys.argv[4:]])
"""
        command = [
            sys.executable, "-B", "-c", run_isolated,
            os.readlink("/proc/self/ns/net"), str(uid), str(gid),
            str(NEGOTIATE), str(SUB_EXAMPLE_PATH),
        ]
        control = subprocess.run(command, capture_output=True, check=False)
        self.assertEqual(control.returncode, 1)
        self.assertEqual(control.stderr, b"network namespace was not replaced\n")
        self.assertEqual(control.stdout, b"")
        proc = subprocess.run(
            [*isolate, *command],
            capture_output=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr.decode("utf-8", errors="replace"))
        self.assertEqual(proc.stdout, SUBD_EXAMPLE_PATH.read_bytes())


if __name__ == "__main__":
    unittest.main()
