"""Check integrity of local Stitch exports. No network or design account required."""

import hashlib
import json
from pathlib import Path
import sys

root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / ".stitch"
meta = json.loads((root / "metadata.json").read_text())
prefix = "projects/" + meta["projectId"] + "/screens/"
if not meta["designSystem"]["id"] or not meta["designSystem"]["source"]:
    sys.exit("Missing design system provenance")
files = ["DESIGN.md"]
for key in ("overview", "service"):
    screen = meta["screens"][key]
    if not screen["screenId"] or screen["name"] != prefix + screen["screenId"]:
        sys.exit(f"Missing or inconsistent provenance for {key}")
    files += [screen["html"], screen["screenshot"]]
for path in files:
    asset = root / path
    if not asset.is_file():
        sys.exit(f"Missing {path}")
    data = asset.read_bytes()
    if not data or hashlib.sha256(data).hexdigest() != meta["sha256"][path]:
        sys.exit(f"Changed or empty export {path}")
print("Verified two screens and original DESIGN.md")
