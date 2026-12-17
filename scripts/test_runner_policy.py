"""Exercise worktree and Git ref controls without publication."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check_runner_policy as policy


class PolicyTest(unittest.TestCase):
    def test_workflow_triggers(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for name in policy.GUIDES:
                path = root / name
                path.parent.mkdir(exist_ok=True)
                path.write_text(Path(name).read_text())
            workflows = root / ".github/workflows"
            workflows.mkdir(parents=True)
            old = Path.cwd()
            self.addCleanup(os.chdir, old)
            os.chdir(root)
            policy.validate()
            for trigger in ("push", "pull_request", "schedule", "workflow_dispatch", "workflow_call"):
                for suffix in ("yml", "yaml"):
                    fixture = workflows / f"bad.{suffix}"
                    fixture.write_text(f"on: {trigger}\n")
                    with self.assertRaisesRegex(ValueError, "workflow present"):
                        policy.validate()
                    fixture.unlink()
            Path(policy.GUIDES[-1]).write_text("Missing policy")
            with self.assertRaisesRegex(ValueError, "inconsistent build policy"):
                policy.validate()

    def test_refs(self):
        for kind in ("heads", "tags"):
            line = f"refs/{kind}/trial abc refs/{kind}/trial {'0'*40}"
            with patch.object(policy, "git", side_effect=["tip", "tip\nunsafe\n"]), \
                    patch.object(policy, "validate", side_effect=[None, ValueError("workflow")]):
                with self.assertRaisesRegex(ValueError, "workflow"):
                    policy.pre_push([line])
        policy.pre_push([f"(delete) {'0'*40} refs/heads/old abc"])


if __name__ == "__main__":
    unittest.main()
