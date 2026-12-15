"""Offline checks for NDU beta evidence and dependency fixtures."""

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

PRODUCTS = ("ndu", "resource-cop", "sleepi", "ops-mon", "ops-man")
REVISION = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-f]{64}")
APPROVAL_STEPS = (
    "provenance", "staging", "anonymous-native", "rollback",
    "independent-review", "final-release", "final-visibility",
)


def sha256(payload):
    return hashlib.sha256(payload).hexdigest()


def digest_record(record):
    return sha256(json.dumps(record, sort_keys=True, separators=(",", ":")).encode())


def checklist(record):
    """Return the ordered first stop for a synthetic release evidence record."""
    products = record["products"]
    if tuple(sorted(products)) != tuple(sorted(PRODUCTS)):
        return "candidate-identity"
    for product in products.values():
        targets = product.get("targets", {})
        if not (
            REVISION.fullmatch(product.get("revision") or "") and product.get("tag") and targets
            and all(
                target.get("artifact") and target.get("owner")
                and DIGEST.fullmatch(target.get("sha256") or "")
                and target.get("evidence_status") in ("verified", "verified-private")
                and target.get("evidence")
                for target in targets.values()
            )
        ):
            return "candidate-identity"
    candidate = digest_record(products)
    for step in APPROVAL_STEPS:
        if step == "staging":
            siblings = record["siblings"]
            if not record["suite_evidence"] or any(
                siblings.get(name, {}).get("verdict") != "pass"
                or siblings[name].get("revision") != products[name]["revision"]
                or not siblings[name].get("evidence")
                for name in PRODUCTS[1:]
            ):
                return "sibling-and-suite"
        decision = record["decisions"].get(step, {})
        if (
            decision.get("candidate") != candidate or decision.get("decision") != "approved"
            or not all(decision.get(field) for field in ("owner", "date", "evidence"))
        ):
            return step
    return None


def audit_inventory(inventory):
    """Check the shape and integrity of the read-only historical inventory."""
    errors = []
    rows = inventory["products"]
    if tuple(sorted(rows)) != tuple(sorted(PRODUCTS)):
        errors.append("five-product coverage")
    for name, row in rows.items():
        if not REVISION.fullmatch(row["source"]["revision"]):
            errors.append(f"{name}: source revision missing")
        if not row["license"]["declaration"] and not row["blockers"].get("license"):
            errors.append(f"{name}: license missing")
        notice = row["license"]["notices"]
        if not notice or (notice == "missing" and not row["blockers"].get("notices")):
            errors.append(f"{name}: notice evidence missing")
        if row["example_review"] not in ("pending", "cleared"):
            errors.append(f"{name}: internal example flagged for redaction")
        release = row.get("release")
        if not release and not row["blockers"].get("artifacts"):
            errors.append(f"{name}: artifact evidence missing")
        if release:
            assets = release["assets"]
            if not assets or any(not DIGEST.fullmatch(value) for value in assets.values()):
                errors.append(f"{name}: asset digest missing")
            if digest_record(assets) != release["asset_table_sha256"]:
                errors.append(f"{name}: changed asset digest")
    return errors


def audit_sources(record, payload_dir):
    """Validate local copies of an offline source graph and list every source URL."""
    errors = []
    urls = []
    missing = set(record["required_roles"])
    for source in record["sources"]:
        url = urlsplit(source["url"])
        missing.discard(source["role"])
        if (
            url.scheme != "https" or not url.hostname or url.username or url.password
            or url.query or url.fragment or source["access"] != "public"
            or source["credential_required"] is not False
        ):
            errors.append(f"{source['role']}: source requires private or credentialed access")
        else:
            urls.append(source["url"])
        revision = source["revision"]
        if not REVISION.fullmatch(revision) or revision not in url.path.split("/"):
            errors.append(f"{source['role']}: unpinned source")
        if not source["provenance"]:
            errors.append(f"{source['role']}: missing provenance")
        filename = source["file"]
        if Path(filename).name != filename or not filename:
            errors.append(f"{source['role']}: invalid fixture path")
            continue
        digest = source["sha256"]
        path = payload_dir / filename
        if not DIGEST.fullmatch(digest) or path.is_symlink() or not path.is_file() or sha256(path.read_bytes()) != digest:
            errors.append(f"{source['role']}: digest mismatch")
    for role in sorted(missing):
        errors.append(f"{role}: required source missing")
    return urls, errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["checklist", "inventory", "sources"])
    parser.add_argument("input", type=Path)
    args = parser.parse_args()
    try:
        record = json.loads(args.input.read_bytes())
        if args.mode == "checklist":
            blocked = checklist(record)
            print(json.dumps({"first_blocked_step": blocked}))
            return int(blocked is not None)
        if args.mode == "inventory":
            errors = audit_inventory(record)
            print(json.dumps({"errors": errors, "products": len(record["products"])}))
            return int(bool(errors))
        urls, errors = audit_sources(record, args.input.parent)
        print(json.dumps({"urls": urls, "errors": errors}))
        return int(bool(errors))
    except (OSError, ValueError, KeyError, AttributeError, TypeError) as error:
        print(f"Invalid beta evidence: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
