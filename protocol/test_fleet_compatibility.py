"""Exercise the fixture matrix command from the standalone NDU checkout."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from fleet_compatibility import MATRIX, fixture_candidates, load_matrix

CHECKER = Path(__file__).with_name("fleet_compatibility.py")


def run_checker(*args):
    return subprocess.run([sys.executable, "-B", str(CHECKER), *map(str, args)],
                          capture_output=True, text=True, check=False)


class FleetCompatibilityTests(unittest.TestCase):
    def test_pinned_roles_resolve_mixed_versions(self):
        result = run_checker()
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report["installer_version"], "0.2.0-dev.1")
        self.assertEqual(report["mesh_major"], 1)
        self.assertEqual({row["version"] for row in report["roles"].values()},
                         {"0.2.0", "0.2.1", "0.2.2", "0.2.3"})
        for role in report["roles"].values():
            self.assertEqual(role["status"], "supported")
            self.assertTrue(role["mesh_allowed"])
            self.assertEqual(role["evidence"], "fixture")

    def test_incompatible_roles_do_not_override_other_readers(self):
        participants = fixture_candidates(load_matrix())
        participants["ops-mon-viewer"]["version"] = "0.3.0"
        participants["ops-man-viewer"]["capabilities"] = ["ops-man.command"]
        participants["sleepi-provider"]["version"] = "unknown"
        del participants["resource-cop-provider"]
        with tempfile.TemporaryDirectory() as folder:
            fixture = Path(folder) / "participants.json"
            fixture.write_text(json.dumps(participants))
            result = run_checker("--participants", fixture)
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stderr, "")
        roles = json.loads(result.stdout)["roles"]
        self.assertEqual({name: row["status"] for name, row in roles.items()}, {
            "ops-mon-viewer": "out-of-range",
            "ops-man-viewer": "unsupported-capability",
            "sleepi-provider": "unknown-version",
            "resource-cop-provider": "missing",
            "ops-mon-producer": "supported",
        })
        self.assertTrue(roles["ops-mon-producer"]["mesh_allowed"])
        self.assertTrue(all(not row["mesh_allowed"] for name, row in roles.items()
                            if name != "ops-mon-producer"))
        wrong_major = run_checker("--mesh-major", 2)
        self.assertEqual(wrong_major.returncode, 2)
        self.assertEqual({row["status"] for row in json.loads(wrong_major.stdout)["roles"].values()},
                         {"unknown-major"})

    def test_matrix_rejects_unusable_pins_and_ranges(self):
        with tempfile.TemporaryDirectory() as folder:
            fixture = Path(folder) / "matrix.json"
            for field, value, diagnostic in (
                ("path", "/unavailable.json", "outside the checkout"),
                ("path", "protocol/fixtures/unavailable.json", "fixture is unavailable"),
                ("sha256", "0" * 64, "fixture digest mismatch"),
                ("revision", "main", "invalid fixture source revision"),
                ("before", "0.2.0", "outside the version range"),
            ):
                with self.subTest(field=field, value=value):
                    matrix = json.loads(MATRIX.read_bytes())
                    spec = matrix["roles"]["ops-mon-producer"]
                    container = spec["versions"] if field == "before" else spec["fixture"]
                    container[field] = value
                    fixture.write_text(json.dumps(matrix))
                    result = run_checker("--matrix", fixture)
                    self.assertEqual(result.returncode, 2)
                    self.assertEqual(result.stdout, "")
                    self.assertIn(diagnostic, result.stderr)


if __name__ == "__main__":
    unittest.main()
