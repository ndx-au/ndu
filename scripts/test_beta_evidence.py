"""Known-good and known-bad controls for the P06 offline beta evidence."""

import copy
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from beta_evidence import APPROVAL_STEPS, PRODUCTS, digest_record, sha256
from test_dev_utils import SubprocessHarness, app

ROOT = Path(__file__).resolve().parent.parent
INVENTORY = ROOT / "scripts/fixtures/beta-alpha-inventory.json"
CHECKER = ROOT / "scripts/beta_evidence.py"
BASE_PATH = os.defpath


class EvidenceTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.scratch = Path(scratch.name)

    def record(self, name, value):
        path = self.scratch / name
        path.write_text(json.dumps(value))
        return path

    def evaluate(self, mode, path):
        result = subprocess.run(
            [sys.executable, "-I", "-B", str(CHECKER), mode, str(path)],
            env={"HOME": str(self.scratch), "PATH": BASE_PATH}, capture_output=True, text=True,
        )
        return result.returncode, json.loads(result.stdout)


class ChecklistTests(EvidenceTest):
    def test_candidate_order_and_stop_controls(self):
        products = {
            name: {
                "revision": f"{number:040x}",
                "tag": "v0.1.0-beta.fixture",
                "targets": {
                    "linux-x86_64": {
                        "artifact": f"https://alpha.example.invalid/{name}/linux-x86_64",
                        "sha256": sha256(name.encode()),
                        "owner": f"{name} fixture owner",
                        "evidence_status": "verified-private" if name == "ops-mon" else "verified",
                        "evidence": f"fixture {name} target verification",
                    }
                },
            }
            for number, name in enumerate(PRODUCTS, 1)
        }
        record = {
            "products": products,
            "suite_evidence": "fixture suite verdict",
            "siblings": {name: {"verdict": "pass", "revision": products[name]["revision"],
                                "evidence": "fixture sibling verdict"} for name in PRODUCTS[1:]},
            "decisions": {
                step: {"candidate": digest_record(products), "decision": "approved",
                       "owner": f"{step} fixture owner", "date": "2026-12-15",
                       "evidence": f"fixture {step} evidence"}
                for step in APPROVAL_STEPS
            },
        }
        result = self.evaluate("checklist", self.record("checklist.json", record))
        self.assertEqual(result, (0, {"first_blocked_step": None}))
        for control, expected in (
            ("missing digest", "candidate-identity"),
            ("unknown target evidence", "candidate-identity"),
            ("missing sibling", "sibling-and-suite"),
            ("denied approval", "staging"),
            ("stale revision", "provenance"),
        ):
            with self.subTest(control=control):
                trial = copy.deepcopy(record)
                if control == "missing digest":
                    del trial["products"]["ndu"]["targets"]["linux-x86_64"]["sha256"]
                elif control == "unknown target evidence":
                    trial["products"]["ops-mon"]["targets"]["linux-x86_64"]["evidence_status"] = "unknown"
                elif control == "missing sibling":
                    del trial["siblings"]["sleepi"]
                elif control == "denied approval":
                    trial["decisions"]["staging"]["decision"] = "denied"
                else:
                    trial["products"]["ndu"]["revision"] = "f" * 40
                self.assertEqual(
                    self.evaluate("checklist", self.record("checklist.json", trial)),
                    (1, {"first_blocked_step": expected}),
                )


class InventoryTests(EvidenceTest):
    def test_inventory_and_integrity_controls(self):
        self.assertEqual(self.evaluate("inventory", INVENTORY), (0, {"products": 5, "errors": []}))
        record = json.loads(INVENTORY.read_bytes())
        controls = {
            "license missing": lambda row: row["license"].update(declaration=""),
            "notice evidence missing": lambda row: row["license"].update(notices="missing"),
            "changed asset digest": lambda row: row["release"]["assets"].update({"ops-man-linux-x86_64": "f" * 64}),
            "internal example flagged for redaction": lambda row: row.update(example_review="internal-fixture"),
        }
        for expected, mutate in controls.items():
            with self.subTest(expected=expected):
                trial = copy.deepcopy(record)
                mutate(trial["products"]["ops-man"])
                code, report = self.evaluate("inventory", self.record("changed-inventory.json", trial))
                self.assertEqual(code, 1)
                self.assertIn(f"ops-man: {expected}", report["errors"])


class PackageTests(EvidenceTest):
    def package(self, name, payload):
        run = self.scratch / name
        run.mkdir()
        home = run / "home"
        home.mkdir()
        binary = run / "prebuilt-input"
        binary.write_bytes(payload)
        output = run / "out"
        result = subprocess.run(
            ["/bin/sh", str(ROOT / "scripts/package-release.sh"), str(output)],
            env={"HOME": str(home), "PATH": BASE_PATH, "NDU_PREBUILT_BIN": str(binary)},
            cwd=run, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        files = {path.name: path.read_bytes() for path in output.iterdir()}
        manifest = json.loads(files["packaging-manifest.json"])
        native = manifest["targets"][manifest["native_host"]]
        self.assertEqual(native["status"], "built")
        digest = sha256(payload)
        self.assertEqual(native["sha256"], f"sha256:{digest}")
        self.assertEqual(files[native["asset"]], payload)
        self.assertEqual(files["SHA256SUMS"], f"{digest}  {native['asset']}\n".encode())
        print(f"{name}: {manifest['native_host']} {digest} manifest={sha256(files['packaging-manifest.json'])}")
        return files

    def test_two_clean_runs_and_changed_input(self):
        baseline = b"#!/bin/sh\n# pinned prebuilt package fixture\nexit 0\n"
        first = self.package("first", baseline)
        second = self.package("second", baseline)
        self.assertEqual(first, second)
        changed = self.package("changed-input", baseline + b"# different input\n")
        with self.assertRaises(AssertionError):
            self.assertEqual(first, changed)

    def test_credential_free_source_graph_and_controls(self):
        roles = ("package", "build-dependency", "runtime-transitive", "manual")
        sources = []
        for number, role in enumerate(roles, 1):
            payload = f"synthetic {role}".encode()
            path = self.scratch / f"{role}.fixture"
            path.write_bytes(payload)
            revision = f"{number:040x}"
            sources.append({
                "role": role, "url": f"https://source.example.invalid/{role}/{revision}/fixture",
                "revision": revision, "sha256": sha256(payload), "access": "public",
                "credential_required": False, "provenance": "fixture source record", "file": path.name,
            })
        graph = {"required_roles": roles, "sources": sources}
        expected_urls = [entry["url"] for entry in sources]
        self.assertEqual(self.evaluate("sources", self.record("sources.json", graph)),
                         (0, {"urls": expected_urls, "errors": []}))
        for changes, expected in (
            ({"access": "private"}, "source requires private or credentialed access"),
            ({"credential_required": True}, "source requires private or credentialed access"),
            ({"revision": ""}, "unpinned source"),
            ({"sha256": "f" * 64}, "digest mismatch"),
            ({"provenance": ""}, "missing provenance"),
        ):
            with self.subTest(changes=changes):
                trial = copy.deepcopy(graph)
                trial["sources"][2].update(changes)
                code, report = self.evaluate("sources", self.record("sources.json", trial))
                self.assertEqual(code, 1)
                self.assertIn(f"runtime-transitive: {expected}", report["errors"])


class LifecycleTests(EvidenceTest):
    GOOD = "#!/bin/sh\n# synthetic last good\nexit 0\n"
    UPGRADE = "#!/bin/sh\n# synthetic upgrade\nexit 0\n"

    def fixture(self, name, installer):
        root = self.scratch / name
        root.mkdir()
        harness = SubprocessHarness(root)
        harness.installer = installer
        return harness

    def assert_success(self, harness, *args, **kwargs):
        result = harness.run(*args, **kwargs)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def exercise_lifecycle(self, harness, *, omit_rollback):
        bin_dir = harness.home / ".local/bin"
        bin_dir.mkdir(parents=True)
        (bin_dir / "rcop").write_bytes(b"pre-suite RC")
        (bin_dir / "ops-man").symlink_to("pre-suite-ops-man")
        provider_data = harness.home / ".sleepi/config.json"
        provider_data.parent.mkdir()
        provider_data.write_bytes(b'{"fixture":"keep"}\n')
        managed = harness.home / ".local/share/ndx-dev-utils"
        current = managed / "current"
        self.assertFalse(managed.exists())

        harness.set_gh_state(tag="v0.1.0-alpha.1", payload=self.GOOD)
        self.assert_success(harness, "--no-services", "--replace")
        last_good = current.readlink()
        last_manifest = (current / "release.json").read_bytes()
        self.assertEqual(app.read_manifest(current / "release.json")["installer_version"], "v0.1.0-alpha.1")
        self.assertEqual((bin_dir / "rcop").read_bytes(), self.GOOD.encode())

        # Begin recovery from a failed upgrade with the actual installer exit and state.
        harness.set_gh_state(tag="v0.1.0-alpha.2", payload="fixture corruption",
                             declared_payload=self.UPGRADE)
        failed = harness.run("--no-services")
        self.assertNotEqual(failed.returncode, 0)
        self.assertIn("SHA-256", failed.stdout + failed.stderr)
        self.assertEqual(current.readlink(), last_good)
        self.assertEqual((current / "release.json").read_bytes(), last_manifest)
        self.assertEqual((bin_dir / "rcop").read_bytes(), self.GOOD.encode())

        harness.set_gh_state(tag="v0.1.0-alpha.2", payload=self.UPGRADE)
        self.assert_success(harness, "--no-services")
        self.assertNotEqual(current.readlink(), last_good)
        self.assertEqual(
            app.read_manifest(current / "release.json")["installer_version"],
            "v0.1.0-alpha.2",
        )
        self.assertEqual((bin_dir / "rcop").read_bytes(), self.UPGRADE.encode())

        calls_before = len(harness.gh_calls())
        if not omit_rollback:
            self.assert_success(harness, "--rollback", offline=True)
        self.assertEqual(current.readlink(), last_good, "rollback must select the verified release")
        self.assertEqual((current / "release.json").read_bytes(), last_manifest)
        self.assertEqual((bin_dir / "rcop").read_bytes(), self.GOOD.encode())
        self.assert_success(harness, "-rm", offline=True, stdin_text="y\n")
        self.assertEqual(len(harness.gh_calls()), calls_before)
        self.assertFalse(current.is_symlink())
        self.assertFalse((bin_dir / "ops-mon").is_symlink())
        self.assertEqual((bin_dir / "rcop").read_bytes(), b"pre-suite RC")
        self.assertEqual((bin_dir / "ops-man").readlink(), Path("pre-suite-ops-man"))
        self.assertEqual(provider_data.read_bytes(), b'{"fixture":"keep"}\n')
        self.assertEqual(harness.ctl_calls(), [])
        print(f"{harness.installer.name}: cold alpha.1, corrupt alpha.2 held, retry alpha.2, restored alpha.1 and pre-suite state")

    def test_lifecycle_and_denied_alpha_access(self):
        installers = {"python": ROOT / "scripts/ndx-dev-utils"}
        if rusty := os.environ.get("NDU_BETA_RUST_BIN"):
            installers["rust"] = Path(rusty).resolve(strict=True)
        for name, installer in installers.items():
            with self.subTest(installer=name):
                denied = self.fixture(f"{name}-denied", installer)
                denied.set_gh_state(membership="pending")
                result = denied.run("--no-services")
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("Active ndx-au", result.stdout + result.stderr)
                self.assertEqual(denied.gh_downloads(), 0)
                self.assertFalse((denied.home / ".local").exists())
                self.exercise_lifecycle(self.fixture(f"{name}-clean", installer), omit_rollback=False)
                with self.assertRaisesRegex(AssertionError, "rollback must select the verified release"):
                    self.exercise_lifecycle(self.fixture(f"{name}-control", installer), omit_rollback=True)


if __name__ == "__main__":
    unittest.main()
