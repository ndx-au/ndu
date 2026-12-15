"""Verify repository manual links and optionally read back the published sources."""

import argparse
import json
import re
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent.parent
MANUAL = ROOT / "docs/operator-manuals.md"
LINK = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
BASE = "https://github.com/ndx-au/"
COMPONENTS = ("resource-cop", "sleepi", "ops-man", "ops-mon")
WIKIS = ("ndu", *COMPONENTS)


def check_links(manual, tag):
    links = set(LINK.findall(manual.read_text()))
    for target in links:
        url = urlsplit(target)
        if not url.scheme and url.path and not (manual.parent / url.path).exists():
            raise ValueError(f"Missing local manual link: {target}")
    for name in WIKIS:
        wiki = f"{BASE}{name}/wiki"
        if wiki not in links:
            raise ValueError(f"Missing wiki link: {wiki}")
    for name in COMPONENTS:
        release = f"{BASE}{name}/releases/tag/{tag}"
        found = {link for link in links if link.startswith(f"{BASE}{name}/releases/tag/")}
        if found != {release}:
            raise ValueError(f"Expected exact release link: {release}")


def check_release(release, expected):
    if release.get("tag_name") != expected or release.get("draft") is not False or not release.get("published_at"):
        raise ValueError(f"Release metadata does not confirm published {expected}")


def check_wiki(clone, name, tag):
    if f"`{tag}`" not in (clone / "Home.md").read_text():
        raise ValueError(f"Wiki {name} Home does not cite {tag}")
    sidebar = set(LINK.findall((clone / "_Sidebar.md").read_text()))
    for target in sidebar:
        if target in {f"{BASE}{peer}/wiki" for peer in WIKIS if peer != name}:
            continue
        if not (clone / f"{target}.md").is_file():
            raise ValueError(f"Missing wiki {name} sidebar target: {target}")
    for peer in WIKIS:
        if peer != name and f"{BASE}{peer}/wiki" not in sidebar:
            raise ValueError(f"Wiki {name} sidebar does not link to {peer}")


def check_published(tag):
    for name in COMPONENTS:
        release = json.loads(subprocess.check_output(
            ["gh", "api", f"repos/ndx-au/{name}/releases/tags/{tag}"], text=True,
        ))
        check_release(release, tag)
        print(f"{name} release {tag} published {release['published_at']}")
    with tempfile.TemporaryDirectory(prefix="ndu-manuals.") as folder:
        for name in WIKIS:
            clone = Path(folder) / name
            subprocess.run(
                ["git", "clone", "--quiet", "--depth=1", f"{BASE}{name}.wiki.git", str(clone)],
                check=True,
            )
            check_wiki(clone, name, tag)
            revision = subprocess.check_output(["git", "-C", str(clone), "rev-parse", "HEAD"], text=True)
            print(f"{name} wiki {revision.strip()} links verified against {tag}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--published", action="store_true", help="verify versioned release metadata and live wiki content")
    args = parser.parse_args()
    pins = json.loads((ROOT / "scripts/fixtures/alpha3-pins.json").read_text())
    tag = pins["bootstrap"]["tag"]
    check_links(MANUAL, tag)
    print(f"Repository manual paths and {tag} links verified")
    if args.published:
        check_published(tag)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from None
