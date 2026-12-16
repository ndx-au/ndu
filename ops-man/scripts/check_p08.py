"""P08 fixture contract. Results are synthetic and are not pinned-provider evidence."""

FORBIDDEN = ("rcop status", "lease", "wake", "cancel", "housekeep", "budget", "write")


def passive(invocations):
    assert invocations == ["fixture:rcop:read", "fixture:sleepi:read"], invocations
    flat = " ".join(invocations)
    assert not any(word in flat for word in FORBIDDEN), invocations


def check(run, rejects):
    snapshot = run("status", "--fixture", "snapshot")[0]
    resources = snapshot["data"]["resources"]
    assert snapshot["sources"]["rcop"]["state"] == "fresh"
    assert snapshot["sources"]["rcop"]["version"] == "snapshot-v1"
    assert resources["origin"] == "passive_snapshot"
    assert resources["historical"] is False
    assert resources["pressure"] == "elevated"
    assert resources["sample_age_ms"] == 250
    assert resources["capacity"]["build_slots"] == 2
    assert resources["capacity"]["available_bytes"] == 8589934592
    assert resources["admission"]["granted"] is False
    assert "lease" in resources["admission"]["explanation"]
    assert resources["capabilities"]["passive_snapshot"] is True
    assert resources["capabilities"]["lease_query"] is False
    assert resources["capabilities"]["housekeeping"] is False
    assert resources["observed_upstream_support"] is False
    passive(snapshot["data"]["invocations"])
    again = run("resources", "--fixture", "snapshot")[0]
    assert again["data"]["resources"]["pressure"] == "elevated"
    assert again["data"]["resources"]["admission"]["explanation"]
    passive(again["data"]["invocations"])

    sparse = run("resources", "--fixture", "sparse")[0]["data"]["resources"]
    for key in ("capacity", "pressure", "sample_age_ms", "admission", "capabilities"):
        assert key not in sparse, key
        assert sparse.get(key) != 0
    assert sparse["historical"] is False
    assert sparse["observed_upstream_support"] is False
    assert sparse.get("admission", {}).get("granted") is not True

    history = run("status", "--fixture", "history")[0]
    assert history["sources"]["rcop"]["version"] == "history-v1"
    assert history["data"]["resources"]["historical"] is True
    assert history["data"]["resources"]["origin"] == "history"
    assert "capacity" not in history["data"]["resources"]
    assert "admission" not in history["data"]["resources"]
    assert history["sources"]["rcop"]["version"] != snapshot["sources"]["rcop"]["version"]
    assert history["data"]["resources"]["historical"] != resources["historical"]
    passive(history["data"]["invocations"])

    malformed = run("resources", "--fixture", "rcop-malformed", code=4)[0]
    assert malformed["sources"]["rcop"]["state"] == "malformed"
    assert "resources" not in malformed["data"]
    status_bad = run("status", "--fixture", "rcop-malformed", code=3)[0]
    assert status_bad["sources"]["rcop"]["state"] == "malformed"
    assert status_bad["data"].get("resources", {}).get("origin") != "passive_snapshot"

    def missing_as_zero(body):
        assert body.get("capacity") == 0

    def claims_support(body):
        assert body["observed_upstream_support"] is True

    def daemon_read(log):
        assert any("rcop status" in item or "lease" in item for item in log)

    rejects("missing capacity as zero", AssertionError, missing_as_zero, sparse)
    rejects("fixture claimed as observed support", AssertionError, claims_support, resources)
    rejects("daemon status during passive read", AssertionError, daemon_read, snapshot["data"]["invocations"])

    eligible = run("services", "--fixture", "eligible")[0]
    row = eligible["data"]["services"][0]
    assert row["id"] == "indexer" and row["wait_id"] == "wait-indexer"
    assert row["generation"] == 4 and row["can_cancel"] is True
    assert row["reason"] == "Explicit capacity wait"
    assert row["cancellation"] == "supported"
    assert eligible["sources"]["sleepi"]["actions"] == ["cancel"]

    for case in ("starting", "nogeneration", "prose", "running"):
        report = run("services", "--fixture", case)[0]
        service = report["data"]["services"][0]
        assert service["can_cancel"] is False, case
        assert service["cancellation"] == "unsupported", case
        assert "cancel" not in report["sources"]["sleepi"]["actions"]
    prose = run("services", "--fixture", "prose")[0]["data"]["services"][0]
    assert "waiting" in prose["reason"] and prose["can_cancel"] is False
    starting = run("services", "--fixture", "starting")[0]["data"]["services"][0]
    assert starting["state"] == "starting" and "generation" not in starting
    missing_gen = run("services", "--fixture", "nogeneration")[0]["data"]["services"][0]
    assert missing_gen["state"] == "waiting" and "generation" not in missing_gen

    bad = run("services", "--fixture", "bad-eligibility", code=4)[0]
    assert bad["sources"]["sleepi"]["state"] == "malformed"
    assert "services" not in bad["data"]
    major = run("services", "--fixture", "sleepi-major", code=4)[0]
    assert major["sources"]["sleepi"]["state"] == "unsupported"
    assert "services" not in major["data"]
    additive = run("services", "--fixture", "wait-additive")[0]
    kept = {item["id"]: item for item in additive["data"]["services"]}
    assert kept["indexer"]["note"] == "kept" and kept["indexer"]["can_cancel"] is True
    assert kept["decoy"]["permit"] is True and kept["decoy"]["can_cancel"] is False
    assert "waiting" in kept["decoy"]["reason"]
    added = run("resources", "--fixture", "wait-additive")[0]["data"]["resources"]
    assert added["grant"] is True and added["admission"]["granted"] is False
    assert added["coverage_hint"] == "truncated" and added["journal_coverage"] == "complete"

    def prose_permission(service):
        assert "waiting" in service["reason"] and service["can_cancel"] is True

    rejects("cancel from the word waiting", AssertionError, prose_permission, prose)

    legacy = run("status", "--fixture", "legacy")[0]
    assert legacy["data"]["resources"]["historical"] is True
    assert "admission" not in legacy["data"]["resources"]
    assert all(item["can_cancel"] is False for item in legacy["data"]["services"])
    assert all(item["cancellation"] == "unsupported" for item in legacy["data"]["services"])
    for provider, case in (("rcop", "rcop-major"), ("sleepi", "sleepi-major")):
        report = run("status", "--fixture", case, code=3)[0]
        assert report["sources"][provider]["state"] == "unsupported"
        key = "resources" if provider == "rcop" else "services"
        assert key not in report["data"]
        assert report["data"].get(key, {}).get("available_bytes") != 3221225472

    def coerced(body):
        assert body.get("capacity") == 0 or body.get("can_cancel") is True

    rejects("missing field coerced to zero or true", AssertionError, coerced, sparse)

    def frame(body):
        skip = {"journal_coverage", "full_journal", "truncated", "retained_are_full_journal"}
        return {key: value for key, value in body.items() if key not in skip}

    truncated = run("resources", "--fixture", "truncated")[0]
    complete = run("resources", "--fixture", "complete")[0]
    assert truncated["sources"]["rcop"]["state"] == "fresh"
    assert truncated["data"]["resources"]["journal_coverage"] == "truncated"
    assert truncated["data"]["resources"]["full_journal"] is False
    assert truncated["data"]["resources"]["retained_are_full_journal"] is False
    assert complete["data"]["resources"]["journal_coverage"] == "complete"
    assert complete["data"]["resources"]["full_journal"] is True
    assert "truncated" not in complete["data"]["resources"]
    assert frame(truncated["data"]["resources"]) == frame(complete["data"]["resources"])
    trunc_events = run("events", "--fixture", "truncated")[0]
    full_events = run("events", "--fixture", "complete")[0]
    assert [item["id"] for item in trunc_events["data"]["events"]] == ["latest"]
    assert [item["id"] for item in full_events["data"]["events"]] == ["older", "latest"]
    assert trunc_events["data"]["journal_coverage"]["full_journal"] is False
    assert trunc_events["data"]["journal_coverage"]["retained_rows"] == 1
    assert full_events["data"]["journal_coverage"]["state"] == "complete"
    assert trunc_events["data"]["events"][0]["reason"] == full_events["data"]["events"][-1]["reason"]
    assert trunc_events["outcome"] == "ok"

    def both_complete(left, right):
        assert left["journal_coverage"] == "complete" and right["journal_coverage"] == "complete"

    def fresh_clears(body, state):
        assert state == "fresh" and body["journal_coverage"] == "complete"

    rejects(
        "truncated journal reported as full coverage",
        AssertionError,
        both_complete,
        truncated["data"]["resources"],
        complete["data"]["resources"],
    )
    rejects(
        "fresh frame clears truncation",
        AssertionError,
        fresh_clears,
        truncated["data"]["resources"],
        truncated["sources"]["rcop"]["state"],
    )

    alone = run("events", "--fixture", "truncated-alone", code=3)[0]
    assert alone["sources"]["sleepi"]["state"] == "unavailable"
    assert alone["data"]["journal_coverage"]["state"] == "truncated"
    assert [item["id"] for item in alone["data"]["events"] if item["source"] == "rcop"] == ["latest"]
    run("resources", "--fixture", "truncated-alone")

    matrix = {
        "rcop-only": {"status": 3, "resources": 0, "services": 4},
        "sleepi-only": {"status": 3, "resources": 4, "services": 0},
        "both": {"status": 0, "resources": 0, "services": 0},
        "none": {"status": 4, "resources": 4, "services": 4},
        "rcop-major": {"status": 3, "resources": 4, "services": 0},
        "sleepi-major": {"status": 3, "resources": 0, "services": 4},
    }
    for case, codes in matrix.items():
        for command, code in codes.items():
            report = run(command, "--fixture", case, code=code)[0]
            passive(report["data"]["invocations"])
            if command == "doctor":
                continue
        doctor = run("doctor", "--fixture", case)[0]
        assert doctor["outcome"] == "ok"
        if case == "none":
            assert {item["source"] for item in doctor["errors"]} >= {"rcop", "sleepi"}
        if case == "rcop-major":
            assert doctor["sources"]["rcop"]["state"] == "unsupported"
        if case == "both":
            body = run("status", "--fixture", case)[0]
            assert body["data"]["resources"]["origin"] == "passive_snapshot"
            assert body["data"]["services"][0]["can_cancel"] is True
            assert body["data"]["services"][0]["generation"] == 4

    stale = run("status", "--fixture", "stale-wait", code=3)[0]
    assert stale["sources"]["rcop"]["state"] == "fresh"
    assert stale["sources"]["sleepi"]["state"] == "stale"
    assert stale["data"]["services"][0]["can_cancel"] is False
    assert stale["data"]["resources"]["origin"] == "passive_snapshot"
    passive(stale["data"]["invocations"])
    refused = run(
        "cancel", "--id", "indexer", "--controls", "--confirm", "--fixture", "stale-wait", code=5,
    )[0]
    assert refused["outcome"] == "refused" and refused["data"]["dispatched"] is False

    def accepted_major(report):
        assert report["sources"]["rcop"]["state"] == "fresh" and report["outcome"] == "ok"

    def spawned_write(log):
        assert any(item.startswith("sleepi wake") or "lease" in item for item in log)

    def stale_cancel(report):
        assert report["data"]["dispatched"] is True

    rejects("unsupported major accepted", AssertionError, accepted_major, run("status", "--fixture", "rcop-major", code=3)[0])
    rejects("passive read that spawns a write", AssertionError, spawned_write, stale["data"]["invocations"])
    rejects("stale wait that still receives cancel", AssertionError, stale_cancel, refused)
    print("P08 fixture contract passed")


if __name__ == "__main__":
    import json
    import os
    from pathlib import Path
    import subprocess
    import sys
    import tempfile
    from jsonschema import Draft202012Validator

    if not __debug__:
        raise RuntimeError("Run without Python optimization so assertions are active")
    root = Path(__file__).resolve().parents[1]
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else os.environ["OPS_MAN"]).resolve(strict=True)
    schema = json.loads((root / "docs/schema-v1.json").read_text())
    validator = Draft202012Validator(schema)
    with tempfile.TemporaryDirectory() as scratch:
        def run(*args, code=0):
            result = subprocess.run(
                [binary, *args, "--json"],
                cwd=scratch,
                timeout=6,
                capture_output=True,
                stdin=subprocess.DEVNULL,
                env={"PATH": scratch, "HOME": scratch, "TMPDIR": scratch},
            )
            assert result.returncode == code, (args, result)
            assert not result.stderr, (args, result.stderr)
            value = json.loads(result.stdout)
            validator.validate(value)
            return value, result.stdout

        def rejects(name, error, oracle, *args):
            try:
                oracle(*args)
            except error:
                print("Rejected", name)
            else:
                raise AssertionError(f"Missed control: {name}")

        check(run, rejects)
