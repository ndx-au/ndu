//! In-memory provider transports. The trace stays in the response so replay
//! never needs a log file, executable or running service.
use crate::{Reading, Source, State};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;

pub const CLOCK: u64 = 1_700_000_000_000;
pub const LIMIT: u64 = 1_048_576;

fn contract_name(name: &str) -> bool {
    matches!(
        name,
        "snapshot"
            | "sparse"
            | "history"
            | "legacy"
            | "eligible"
            | "starting"
            | "nogeneration"
            | "prose"
            | "running"
            | "bad-eligibility"
            | "wait-additive"
            | "rcop-only"
            | "sleepi-only"
            | "both"
            | "stale-wait"
            | "truncated"
            | "complete"
            | "truncated-alone"
    )
}

pub fn valid(name: &str) -> bool {
    contract_name(name)
        || matches!(
            name,
            "demo" | "partial" | "none" | "reorder" | "incident" | "coincidence"
        )
        || matches!(
            name.split_once('-'),
            Some((
                "rcop" | "sleepi",
                "unavailable"
                    | "unsupported"
                    | "denied"
                    | "malformed"
                    | "oversized"
                    | "timeout"
                    | "delay"
                    | "stale"
                    | "skew"
                    | "additive"
                    | "major"
            ))
        )
}

#[derive(Deserialize)]
struct Sample {
    schema_version: u8,
    observed_ms: u64,
    data: Value,
}

fn decode(reader: impl Read, now: u64, reads: &[&str]) -> Reading {
    let mut buf = Vec::new();
    if reader.take(LIMIT + 1).read_to_end(&mut buf).is_err() {
        return Reading::failed(State::Malformed);
    }
    if buf.len() as u64 > LIMIT {
        return Reading::failed(State::Oversized);
    }
    let Ok(sample) = serde_json::from_slice::<Sample>(&buf) else {
        return Reading::failed(State::Malformed);
    };
    if sample.schema_version != 1 {
        return Reading::failed(State::Unsupported);
    }
    let state = freshness(sample.observed_ms, now);
    Reading {
        diagnostic: None,
        source: Source {
            state,
            observed_ms: Some(sample.observed_ms),
            version: Some("fixture-1".into()),
            reads: reads.iter().map(|s| s.to_string()).collect(),
            actions: vec![],
        },
        data: sample.data,
    }
}

pub fn read(name: &str, case: &str, now: u64) -> Reading {
    if let Some(reading) = contract(name, case, now) {
        return reading;
    }
    let fault = match case {
        "none" => "unavailable",
        "partial" if name == "rcop" => "unavailable",
        _ => case
            .split_once('-')
            .filter(|(target, _)| *target == name)
            .map(|(_, kind)| kind)
            .unwrap_or(""),
    };
    match fault {
        "denied" => return Reading::failed(State::Denied),
        "unavailable" => return Reading::failed(State::Unavailable),
        "unsupported" => return Reading::failed(State::Unsupported),
        "timeout" => {
            std::thread::sleep(std::time::Duration::from_millis(100));
            return Reading::failed(State::TimedOut);
        }
        "delay" => std::thread::sleep(std::time::Duration::from_millis(50)),
        "malformed" => return decode(&b"{bad"[..], now, &[]),
        _ => (),
    }
    let observed = match fault {
        "stale" => CLOCK - 30_000,
        "skew" => CLOCK + 30_000,
        _ => CLOCK,
    };
    let (mut data, reads): (_, &[&str]) = if name == "rcop" {
        (
            json!({
                "resources":{"available_bytes":3221225472_u64,"total_bytes":17179869184_u64,
                    "pressure":"elevated","build_slots":0,"reason":"All build slots occupied",
                    "swap_used_bytes":134217728,"swap_total_bytes":2147483648_u64,
                    "cpu_percent":71,"memory_some_avg10":3.2,"governor_level":"guarded",
                    "filesystems":[{"id":"build","available_bytes":10737418240_u64,"total_bytes":42949672960_u64}]},
                "workloads":[{"id":"compile","memory_bytes":4294967296_u64,"owner":"builder","build_slots":1},{"id":"link","memory_bytes":1073741824,"owner":"builder","build_slots":1}],
                "events":[{"id":"r1","source":"rcop","entity":"compile","observed_ms":observed-2000,"reason":"All build slots occupied"}]
            }),
            &["resources", "workloads", "events"],
        )
    } else {
        (
            json!({
                "services":[{"id":"cache","state":"awake","ready":true,"reason":"Active requests"},
                    {"id":"indexer","state":"waiting","ready":false,"reason":"Waiting for build capacity"},
                    {"id":"preview","state":"asleep","ready":false,"reason":"Idle interval reached"}],
                "events":[{"id":"s1","source":"sleepi","entity":"indexer","observed_ms":observed-1000,"reason":"Waiting for build capacity"}]
            }),
            &["services", "events"],
        )
    };
    if let Some(events) = incident(name, case) {
        data["events"] = events;
    }
    if case == "reorder" && name == "sleepi" {
        data["services"].as_array_mut().unwrap().reverse();
    }
    let mut sample =
        json!({"schema_version":if fault=="major"{2}else{1},"observed_ms":observed,"data":data});
    if fault == "additive" {
        sample["extra"] = json!(true);
    }
    let raw = serde_json::to_vec(&sample).unwrap();
    if fault == "oversized" {
        // Valid JSON followed by a MiB of legal whitespace.
        return decode(
            raw.as_slice().chain(std::io::repeat(b' ').take(LIMIT)),
            now,
            reads,
        );
    }
    decode(raw.as_slice(), now, reads)
}

#[test]
fn bounded_input() {
    let bytes = b"{\"schema_version\":1,\"observed_ms\":0,\"data\":{}}";
    let mut buf = bytes.to_vec();
    buf.resize(LIMIT as usize, b' ');
    assert_eq!(decode(buf.as_slice(), 0, &[]).source.state, State::Fresh);
    buf.push(b' ');
    assert_eq!(
        decode(buf.as_slice(), 0, &[]).source.state,
        State::Oversized
    );
}

// Separate provider streams retain independent identities. Only the first
// pair shares an explicit admission reference. Timestamps alone prove less.
fn incident(source: &str, case: &str) -> Option<Value> {
    Some(match (case, source) {
        ("incident", "rcop") => json!([
            {"id":"restart","source":"rcop","boot_id":"boot-b","observed_ms":CLOCK-3000,
             "sequence":1,"dropped":2,"reason":"Restart after evidence gap"},
            {"id":"pressure","source":"rcop","boot_id":"boot-a","observed_ms":CLOCK-12000,
             "sequence":1,"entity":"compile","evidence_id":"request-42","reason":"Memory contention"}
        ]),
        ("incident", "sleepi") => json!([
            {"id":"recovery","source":"sleepi","boot_id":"boot-b","observed_ms":CLOCK-1000,
             "entity":"indexer","reason":"Service ready after recovery"},
            {"id":"deferred","source":"sleepi","boot_id":"boot-a","observed_ms":CLOCK-11000,
             "entity":"indexer","evidence_id":"request-42","reason":"Wake deferred for capacity"}
        ]),
        ("coincidence", "rcop") => json!([
            {"id":"pressure","source":"rcop","boot_id":"boot-a","observed_ms":CLOCK-5000,
             "entity":"compile","reason":"Memory contention"}
        ]),
        ("coincidence", "sleepi") => json!([
            {"id":"idle","source":"sleepi","boot_id":"boot-a","observed_ms":CLOCK-5000,
             "entity":"preview","reason":"Idle interval reached"}
        ]),
        _ => return None,
    })
}

fn freshness(observed: u64, now: u64) -> State {
    if observed > now {
        State::ClockSkew
    } else if now - observed > 15_000 {
        State::Stale
    } else {
        State::Fresh
    }
}

fn sourced(
    version: &str,
    state: State,
    observed: u64,
    reads: &[&str],
    actions: &[&str],
    data: Value,
) -> Reading {
    Reading {
        diagnostic: None,
        source: Source {
            state,
            observed_ms: Some(observed),
            version: Some(version.into()),
            reads: reads.iter().map(|item| (*item).to_string()).collect(),
            actions: actions.iter().map(|item| (*item).to_string()).collect(),
        },
        data,
    }
}

/// Passive snapshot fields are omitted when the fixture does not supply them.
/// A missing capacity is not zero and does not grant admission.
fn snapshot_resources(full: bool, additive: bool) -> Value {
    let mut resources = json!({
        "origin": "passive_snapshot",
        "historical": false,
        "observed_upstream_support": false,
        "qualification": "fixture",
    });
    if full {
        resources["pressure"] = json!("elevated");
        resources["sample_age_ms"] = json!(250);
        resources["capacity"] = json!({"available_bytes": 8_589_934_592_u64, "build_slots": 2});
        resources["admission"] = json!({
            "granted": false,
            "explanation": "Synthetic snapshot explains admission. It does not grant a lease."
        });
        resources["capabilities"] = json!({
            "passive_snapshot": true,
            "admission_explanation": true,
            "journal": true,
            "lease_query": false,
            "budget_query": false,
            "housekeeping": false,
            "observed_upstream_support": false
        });
        resources["journal_coverage"] = json!("complete");
        resources["full_journal"] = json!(true);
    }
    if additive {
        // Kept on a supported major. Neither field is permission or coverage.
        resources["grant"] = json!(true);
        resources["coverage_hint"] = json!("truncated");
    }
    resources
}

fn history_resources(truncated: bool) -> Value {
    let mut resources = json!({
        "origin": "history",
        "historical": true,
        "observed_upstream_support": false,
        "qualification": "fixture",
        "pressure": "elevated",
        "sample_age_ms": 10,
        "observed_ms": CLOCK,
        "available_bytes": 4096,
        "journal_coverage": if truncated { "truncated" } else { "complete" },
        "full_journal": !truncated,
    });
    if truncated {
        resources["truncated"] = json!(true);
        resources["retained_are_full_journal"] = json!(false);
    }
    resources
}

fn journal_event(id: &str, age: u64, reason: &str, truncated: bool) -> Value {
    json!({
        "id": id,
        "source": "rcop",
        "entity": "compile",
        "observed_ms": CLOCK - age,
        "reason": reason,
        "historical": true,
        "journal_coverage": if truncated { "truncated" } else { "complete" },
        "full_journal": !truncated,
    })
}

fn journal_reading(truncated: bool, state: State, observed: u64) -> Reading {
    let mut events = Vec::new();
    if !truncated {
        events.push(journal_event("older", 5_000, "Earlier frame", false));
    }
    events.push(journal_event("latest", 100, "Latest frame", truncated));
    let coverage = json!({
        "state": if truncated { "truncated" } else { "complete" },
        "full_journal": !truncated,
        "retained_rows": events.len(),
        "retained_are_full_journal": !truncated,
    });
    sourced(
        "history-v1",
        state,
        observed,
        &["resources", "events"],
        &[],
        json!({
            "resources": history_resources(truncated),
            "events": events,
            "journal_coverage": coverage,
        }),
    )
}

fn history_reading(state: State, observed: u64) -> Reading {
    sourced(
        "history-v1",
        state,
        observed,
        &["resources", "events"],
        &[],
        json!({
            "resources": {
                "origin": "history",
                "historical": true,
                "observed_upstream_support": false,
                "qualification": "fixture",
                "sample_age_ms": 500,
            },
            "events": [{
                "id": "h1",
                "source": "rcop",
                "entity": "compile",
                "observed_ms": CLOCK - 2_000,
                "reason": "Recorded pressure",
                "historical": true,
            }],
        }),
    )
}

fn service(kind: &str) -> Value {
    let observed = if kind == "stale" {
        CLOCK - 60_000
    } else {
        CLOCK
    };
    match kind {
        "eligible" => json!({
            "id": "indexer",
            "wait_id": "wait-indexer",
            "state": "waiting",
            "reason": "Explicit capacity wait",
            "generation": 4,
            "can_cancel": true,
            "cancellation": "supported",
            "daemon_instance": "daemon-a",
            "ready": false,
            "min_awake_seconds": 30,
            "freshness": "fresh",
            "observed_ms": observed,
        }),
        "starting" => json!({
            "id": "indexer",
            "state": "starting",
            "reason": "waiting for capacity",
            "can_cancel": false,
            "cancellation": "unsupported",
            "ready": false,
            "freshness": "fresh",
            "observed_ms": observed,
        }),
        "nogeneration" => json!({
            "id": "indexer",
            "wait_id": "wait-indexer",
            "state": "waiting",
            "reason": "Capacity wait without a generation",
            "can_cancel": false,
            "cancellation": "unsupported",
            "daemon_instance": "daemon-a",
            "ready": false,
            "freshness": "fresh",
            "observed_ms": observed,
        }),
        "prose" => json!({
            "id": "indexer",
            "state": "asleep",
            "reason": "waiting for capacity",
            "can_cancel": false,
            "cancellation": "unsupported",
            "ready": false,
            "freshness": "fresh",
            "observed_ms": observed,
        }),
        "running" => json!({
            "id": "worker",
            "state": "awake",
            "reason": "waiting is only a word here",
            "generation": 4,
            "can_cancel": false,
            "cancellation": "unsupported",
            "ready": true,
            "freshness": "fresh",
            "observed_ms": observed,
        }),
        "stale" => json!({
            "id": "indexer",
            "wait_id": "wait-indexer",
            "state": "waiting",
            "reason": "Stale capacity wait",
            "generation": 4,
            "can_cancel": false,
            "cancellation": "unsupported",
            "daemon_instance": "daemon-a",
            "ready": false,
            "freshness": "stale",
            "observed_ms": observed,
        }),
        _ => json!({}),
    }
}

fn sleepi_reading(kind: &str, now: u64) -> Reading {
    let observed = if kind == "stale" {
        CLOCK - 60_000
    } else {
        CLOCK
    };
    let services = if kind == "legacy" {
        json!([service("starting"), service("nogeneration")])
    } else {
        json!([service(kind)])
    };
    let cancel = services
        .as_array()
        .is_some_and(|rows| rows.iter().any(|row| row["can_cancel"] == true));
    sourced(
        "eligibility-v1",
        freshness(observed, now),
        observed,
        &["services"],
        if cancel { &["cancel"] } else { &[] },
        json!({"services": services}),
    )
}

fn additive_sleepi(now: u64) -> Reading {
    let mut eligible = service("eligible");
    eligible["note"] = json!("kept");
    let decoy = json!({
        "id": "decoy",
        "state": "starting",
        "reason": "waiting for capacity",
        "can_cancel": false,
        "cancellation": "unsupported",
        "permit": true,
        "ready": false,
        "freshness": "fresh",
        "observed_ms": CLOCK,
    });
    sourced(
        "eligibility-v1",
        freshness(CLOCK, now),
        CLOCK,
        &["services"],
        &["cancel"],
        json!({"services": [eligible, decoy]}),
    )
}

fn quiet_sleepi(now: u64) -> Reading {
    sourced(
        "eligibility-v1",
        freshness(CLOCK, now),
        CLOCK,
        &["services"],
        &[],
        json!({"services": []}),
    )
}

fn snapshot_reading(additive: bool, state: State, observed: u64) -> Reading {
    let resources = snapshot_resources(true, additive);
    let coverage = json!({"state": "complete", "full_journal": true, "retained_rows": 0});
    sourced(
        "snapshot-v1",
        state,
        observed,
        &["resources"],
        &[],
        json!({"resources": resources, "journal_coverage": coverage}),
    )
}

/// Versioned synthetic provider cases. None lets the demo envelope run.
fn contract(name: &str, case: &str, now: u64) -> Option<Reading> {
    if !contract_name(case) {
        return None;
    }
    let observed = CLOCK;
    let state = freshness(observed, now);
    Some(match (name, case) {
        ("rcop", "snapshot") => snapshot_reading(false, state, observed),
        ("rcop", "sparse") => sourced(
            "snapshot-v1",
            state,
            observed,
            &["resources"],
            &[],
            json!({"resources": snapshot_resources(false, false)}),
        ),
        ("rcop", "history" | "legacy") => history_reading(state, observed),
        ("rcop", "truncated" | "truncated-alone") => journal_reading(true, state, observed),
        ("rcop", "complete") => journal_reading(false, state, observed),
        ("rcop", "sleepi-only") => return Some(Reading::failed(State::Unavailable)),
        ("rcop", "rcop-only" | "both" | "stale-wait" | "bad-eligibility") => {
            snapshot_reading(false, state, observed)
        }
        ("rcop", "wait-additive") => snapshot_reading(true, state, observed),
        ("sleepi", "eligible" | "sleepi-only" | "both") => sleepi_reading("eligible", now),
        ("sleepi", "starting") => sleepi_reading("starting", now),
        ("sleepi", "nogeneration") => sleepi_reading("nogeneration", now),
        ("sleepi", "legacy") => sleepi_reading("legacy", now),
        ("sleepi", "prose") => sleepi_reading("prose", now),
        ("sleepi", "running") => sleepi_reading("running", now),
        ("sleepi", "stale-wait") => sleepi_reading("stale", now),
        ("sleepi", "wait-additive") => additive_sleepi(now),
        ("sleepi", "bad-eligibility") => return Some(Reading::failed(State::Malformed)),
        ("sleepi", "rcop-only" | "truncated-alone") => {
            return Some(Reading::failed(State::Unavailable));
        }
        ("sleepi", "truncated" | "complete") => quiet_sleepi(now),
        // The other provider keeps the demo envelope for snapshot, history and eligibility cases.
        _ => return None,
    })
}

#[test]
fn sparse_snapshot_does_not_invent_capacity() {
    let sparse = read("rcop", "sparse", CLOCK);
    assert!(sparse.data["resources"].get("capacity").is_none());
    assert_ne!(sparse.data["resources"]["capacity"], json!(0));
    assert_eq!(sparse.data["resources"]["historical"], false);
    assert_eq!(sparse.data["resources"]["observed_upstream_support"], false);
    assert_ne!(sparse.data["resources"]["admission"]["granted"], true);
    let snapshot = read("rcop", "snapshot", CLOCK);
    assert_eq!(snapshot.source.version.as_deref(), Some("snapshot-v1"));
    assert_eq!(snapshot.data["resources"]["pressure"], "elevated");
    assert_eq!(snapshot.data["resources"]["sample_age_ms"], 250);
    assert_eq!(snapshot.data["resources"]["admission"]["granted"], false);
    assert!(
        snapshot.data["resources"]["admission"]["explanation"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    );
    assert_eq!(
        snapshot.data["resources"]["capabilities"]["lease_query"],
        false
    );
    let history = read("rcop", "history", CLOCK);
    assert_eq!(history.data["resources"]["historical"], true);
    assert_eq!(history.source.version.as_deref(), Some("history-v1"));
    assert_ne!(snapshot.source.version, history.source.version);
    assert!(history.data["resources"].get("capacity").is_none());
    assert!(history.data["resources"].get("admission").is_none());
}

#[test]
fn prose_and_truncation_keep_their_markers() {
    let prose = read("sleepi", "prose", CLOCK);
    let row = &prose.data["services"][0];
    assert!(row["reason"].as_str().unwrap().contains("waiting"));
    assert_eq!(row["can_cancel"], false);
    assert_eq!(row["cancellation"], "unsupported");
    let eligible = read("sleepi", "eligible", CLOCK);
    assert_eq!(eligible.data["services"][0]["can_cancel"], true);
    assert_eq!(eligible.data["services"][0]["generation"], 4);
    let truncated = read("rcop", "truncated", CLOCK);
    assert_eq!(truncated.source.state, State::Fresh);
    assert_eq!(truncated.data["resources"]["journal_coverage"], "truncated");
    assert_eq!(truncated.data["resources"]["full_journal"], false);
    assert_eq!(truncated.data["events"].as_array().unwrap().len(), 1);
    let complete = read("rcop", "complete", CLOCK);
    assert_eq!(complete.data["resources"]["journal_coverage"], "complete");
    assert!(complete.data["resources"].get("truncated").is_none());
    assert_eq!(complete.data["events"].as_array().unwrap().len(), 2);
}
