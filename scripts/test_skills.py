#!/usr/bin/env python3
"""Verify the shipped skill catalog and project discovery without user config."""

from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parent.parent
SKILLS = {
    "ndu",
    "ndu-rcop",
    "ndu-sleepi",
    "ndu-ops-man",
    "ndu-ops-mon",
    "ndu-build",
    "ndu-install",
}
DISCOVERY_DIRS = (".agents/skills", ".claude/skills")
REFERENCE_LINK = re.compile(r"\]\((references/[^)]+)\)")


class SuiteSkillTests(unittest.TestCase):
    def test_catalog_and_frontmatter(self):
        root = ROOT / "skills"
        self.assertEqual({path.name for path in root.iterdir() if path.is_dir()}, SKILLS)
        for name in sorted(SKILLS):
            with self.subTest(name=name):
                skill = root / name / "SKILL.md"
                self.assertFalse(skill.is_symlink())
                content = skill.read_text()
                self.assertRegex(content, r"\A---\nname: " + re.escape(name) + r"\ndescription: .+\n---\n")
                self.assertNotIn("/home/", content)

    def test_project_discovery_resolves_canonical_assets(self):
        for name in sorted(SKILLS):
            canonical = ROOT / "skills" / name / "SKILL.md"
            for namespace in DISCOVERY_DIRS:
                with self.subTest(name=name, namespace=namespace):
                    entry = ROOT / namespace / name
                    self.assertTrue(entry.is_symlink())
                    self.assertFalse(entry.readlink().is_absolute())
                    self.assertEqual((entry / "SKILL.md").resolve(strict=True), canonical)

    def test_references_ship_with_their_skills(self):
        for name in sorted(SKILLS):
            directory = ROOT / "skills" / name
            linked = set(REFERENCE_LINK.findall((directory / "SKILL.md").read_text()))
            present = {str(path.relative_to(directory)) for path in directory.glob("references/*.md")}
            self.assertEqual(linked, present, name)
            for reference in linked:
                file = directory / reference
                self.assertTrue(file.is_file(), reference)
                self.assertFalse(file.is_symlink(), reference)
                self.assertTrue(file.resolve().is_relative_to(directory), reference)

    def test_resource_cop_legacy_entry_points_to_new_skill(self):
        legacy = ROOT / "resource-cop" / "skills" / "resource-cop" / "SKILL.md"
        self.assertIn("../../../skills/ndu-rcop/SKILL.md", legacy.read_text())
        self.assertFalse(legacy.read_text().startswith("---"))


if __name__ == "__main__":
    unittest.main()
