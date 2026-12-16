"""Rebuild the roadmap snapshot after a complete GitHub fetch (Python 3.10+)."""

from collections import defaultdict
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import subprocess


REPO = "ndx-au/ops-man"
ROOT = Path(__file__).resolve().parents[1]


def fetch(endpoint):
    items = []
    while True:
        page = json.loads(subprocess.check_output([
            "gh", "api", f"repos/{REPO}/{endpoint}&per_page=100&page={1 + len(items)//100}",
        ]))
        items.extend(page)
        if len(page) < 100:
            return items


def main():
    roadmap = (ROOT / "ROADMAP.md").read_bytes()
    issues = {i["html_url"]: i for i in fetch("issues?state=all") if "pull_request" not in i}
    comments = defaultdict(list)
    for comment in fetch("issues/comments?sort=created"):
        comments[comment["issue_url"]].append(comment)

    phases = {}
    mapped = set()
    sections = re.split(r"^## (P\d\d)\b", roadmap.decode(), flags=re.M)
    for phase, body in zip(sections[1::2], sections[2::2]):
        rows = []
        alerts = []
        clean = False
        for sid, url in re.findall(r"\[(P\d\d-S\d\d)\]\(([^)]+)\)", body):
            issue = issues[url]
            if not sid.startswith(phase) or sid in mapped or sid not in issue["title"]:
                raise ValueError(f"Invalid or duplicate mapping for {sid}")
            mapped.add(sid)
            notes = comments[issue["url"]]
            if len(notes) != issue["comments"]:
                raise RuntimeError(f"Incomplete comments for {sid}, retry")
            evidence = [c["html_url"] for c in notes
                        if re.search(r"\b[0-9a-f]{7,40}\b", c["body"])]
            clean = False  # The final mapping owns independent verification.
            if issue["state"] == "closed":
                if issue["state_reason"] != "completed":
                    alerts.append(f"{sid} closed without completion")
                if not evidence:
                    alerts.append(f"{sid} missing revision evidence")
                if notes and notes[-1]["html_url"] in evidence:
                    clean = "PHASE_CLEAN" in notes[-1]["body"] and "NEEDS_FIXES" not in notes[-1]["body"]
            rows.append({
                "id": sid, "required": True, "issue": issue["number"], "url": url,
                "state": issue["state"], "state_reason": issue["state_reason"],
                "updated_at": issue["updated_at"], "evidence": evidence,
                "comments": [c["html_url"] for c in notes],
            })
        for issue in issues.values():
            match = re.search(rf"^\s*\[?{phase}-S\d\d\]?\b", issue["title"])
            if match and issue["html_url"] not in {r["url"] for r in rows}:
                alerts.append(f"Unmapped issue #{issue['number']}")
        if not rows:
            alerts.append("Missing mappings")
        complete = clean and not alerts and all(r["state"] == "closed" for r in rows)
        phases[phase] = {
            "planned": bool(rows), "complete": complete, "slices": rows,
            "integrated_review": clean, "alerts": alerts,
        }

    state = {
        "schema_version": 1, "repository": REPO,
        "reconciled_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "roadmap_sha256": hashlib.sha256(roadmap).hexdigest(), "phases": phases,
    }
    (ROOT / "ROADMAP.state.json").write_text(json.dumps(state, indent=2) + "\n")


if __name__ == "__main__":
    main()
