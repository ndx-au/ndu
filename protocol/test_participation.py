"""Executable examples for the M7 local contract, independent of installed brokers."""

import json
from pathlib import Path
import unittest

from decode import DecodeError, decode_summary_frame

ROOT = Path(__file__).parent
VECTORS = json.loads((ROOT / "participation-v1-vectors.json").read_text())
SCHEMA = json.loads((ROOT / "schema/summary.schema.json").read_text())
LIMITS = json.loads((ROOT / "schema/limits.json").read_text())


def policy(inputs):
    result = {"broker": False, "creates_socket": False, "tailnet": "off", "lan": "off"}
    if any(inputs.get(key) for key in ("disabled", "admin_disabled", "standalone")):
        return result
    result["broker"] = True
    result["creates_socket"] = not inputs.get("existing_broker", False)
    if inputs.get("interface") == "tailnet" and inputs.get("access"):
        result["tailnet"] = {"candidate": "probe", "validated": "publish"}.get(
            inputs.get("route"), "off")
    network = inputs.get("network")
    if network:
        decision = inputs.get("decisions", {}).get(network)
        if decision == "allow":
            if inputs.get("route") == "validated" and inputs.get("interface") == "lan":
                result["lan"] = "publish"
            else:
                result["lan"] = "discover"
        elif decision is None and inputs.get("interactive"):
            result["lan"] = "ask"
    return result


def status(inputs):
    provider = inputs.get("provider", {})
    if "cpu_percent" in provider:
        age = provider["age_ms"]
        if age <= LIMITS["expiry_after_ms"]:
            return {"state": "reporting" if age <= LIMITS["stale_after_ms"] else "stale",
                    "age_ms": age, "value": provider["cpu_percent"]}
    return {"state": "warming" if inputs.get("warming") else "unavailable"}


def projection(inputs):
    projected = {}
    for name, rule in SCHEMA["properties"]["providers"]["properties"].items():
        provider = {key: inputs.get(name, {})[key] for key in rule["properties"]
                    if key in inputs.get(name, {})}
        if "age_ms" in provider and len(provider) > 1:
            projected[name] = provider
    return projected


def ownership(inputs):
    if inputs.get("existing"):
        owner = inputs["existing"]
    elif inputs.get("disabled"):
        owner = "none"
    elif inputs.get("manager"):
        owner = "managed"
    else:
        owner = "ephemeral" if inputs["leases"] else "none"
    return {"owner": owner, "brokers": int(owner != "none"), "socket": owner != "none"}


class ParticipationExamples(unittest.TestCase):
    def test_good_examples_and_bad_controls(self):
        self.assertEqual(VECTORS["version"], 1)
        for check in (policy, status, projection, ownership):
            for case in VECTORS[check.__name__]:
                with self.subTest(case=case["id"]):
                    observed = check(case["input"])
                    self.assertEqual(observed, case["expected"])
                    if "bad" in case:
                        with self.assertRaises(AssertionError):
                            self.assertEqual(observed | case["bad"], case["expected"])

    def test_wire_compatibility_and_private_payload_control(self):
        case = VECTORS["projection"][0]
        frame = json.loads((ROOT / "examples/summary.json").read_text())
        frame["providers"] = projection(case["input"])
        good, _ = decode_summary_frame(json.dumps(frame).encode())
        self.assertEqual(good["freshness"]["ops-mon"], "fresh")
        frame["providers"] = case["bad"]
        with self.assertRaisesRegex(DecodeError, "private-field"):
            decode_summary_frame(json.dumps(frame).encode())


if __name__ == "__main__":
    unittest.main()
