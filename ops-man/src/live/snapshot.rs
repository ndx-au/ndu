//! An operator may already receive rcop status JSON from a trusted local
//! collector. Consume that file, never run status or follow a pipe.
use super::{Reading, Source, State, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

#[derive(Deserialize)]
struct Status {
    daemon_version: String,
    governor_level: Option<String>,
    telemetry: Option<Telemetry>,
    root_fs: Option<Filesystem>,
    top_memory_groups: Option<Vec<Group>>,
}

#[derive(Deserialize)]
struct Telemetry {
    timestamp_unix_ms: u64,
    memory: Memory,
    swap: Option<Swap>,
    #[serde(default)]
    psi: Psi,
    tmpfs: Option<Filesystem>,
}

#[derive(Deserialize)]
struct Memory {
    available_bytes: Option<u64>,
    total_bytes: Option<u64>,
}
#[derive(Deserialize)]
struct Swap {
    used_bytes: Option<u64>,
    total_bytes: Option<u64>,
}
#[derive(Deserialize, Serialize, Default)]
struct Psi {
    memory: Option<Stall>,
    io: Option<Stall>,
    cpu: Option<Stall>,
}
#[derive(Deserialize, Serialize)]
struct Stall {
    some: Averages,
    full: Option<Averages>,
}
#[derive(Deserialize, Serialize)]
struct Averages {
    avg10: f64,
    avg60: Option<f64>,
    avg300: Option<f64>,
}
#[derive(Deserialize)]
struct Group {
    name: String,
    total_bytes: Option<u64>,
    process_count: Option<u32>,
}
#[derive(Deserialize)]
struct Filesystem {
    available_bytes: Option<u64>,
    total_bytes: Option<u64>,
}

pub(super) fn read(path: &Path) -> Result<Reading, State> {
    use rustix::fs::OFlags;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|err| match err.kind() {
            std::io::ErrorKind::PermissionDenied => State::Denied,
            _ => State::Unavailable,
        })?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(State::Malformed);
    }
    let mut bytes = Vec::new();
    file.take(super::MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| State::Unavailable)?;
    if bytes.len() > super::MAX_BYTES {
        return Err(State::Oversized);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| State::Malformed)?;
    match value["schema_version"].as_u64() {
        Some(1) => {}
        Some(_) => return Err(State::Unsupported),
        None => return Err(State::Malformed),
    }
    if value.get("availability").is_some() {
        return parse_document(value, crate::now_ms());
    }
    let status: Status = serde_json::from_value(value).map_err(|_| State::Malformed)?;
    if !valid_id(&status.daemon_version)
        || status
            .governor_level
            .as_deref()
            .is_some_and(|v| !valid_id(v))
    {
        return Err(State::Malformed);
    }
    let t = status.telemetry.ok_or(State::Unavailable)?;
    let observed = t.timestamp_unix_ms;
    let state = match crate::now_ms().checked_sub(observed) {
        None => State::ClockSkew,
        Some(age) if age > 15_000 => State::Stale,
        _ => State::Fresh,
    };
    let mut source = Source::failed(state);
    source.observed_ms = Some(observed);
    source.version = Some(status.daemon_version);
    source.reads.push("resources".into());
    let mut filesystems = Vec::new();
    for (id, filesystem) in [("root", status.root_fs), ("tmpfs", t.tmpfs)] {
        if let Some(fs) = filesystem {
            filesystems.push(
                json!({"id":id,"total_bytes":fs.total_bytes,"available_bytes":fs.available_bytes}),
            );
        }
    }
    let mut data = json!({"resources":{
        "origin":"status_file", "observed_ms":observed, "freshness":state,
        "governor_level":status.governor_level, "available_bytes":t.memory.available_bytes,
        "total_bytes":t.memory.total_bytes, "swap_used_bytes":t.swap.as_ref().and_then(|s| s.used_bytes),
        "swap_total_bytes":t.swap.as_ref().and_then(|s| s.total_bytes),
        "memory_some_avg10":t.psi.memory.as_ref().map(|stall| stall.some.avg10),
        "psi":t.psi, "filesystems":filesystems
    }});
    if let Some(groups) = status.top_memory_groups {
        let mut ids = std::collections::HashSet::new();
        let mut workloads = Vec::new();
        for group in groups {
            if !valid_id(&group.name) || !ids.insert(group.name.clone()) {
                return Err(State::Malformed);
            }
            workloads.push(json!({"id":group.name, "attribution":"memory_group", "memory_bytes":group.total_bytes,
                "process_count":group.process_count,"observed_ms":observed,"freshness":state}));
        }
        source.reads.push("workloads".into());
        data["workloads"] = json!(workloads);
    }
    Ok(Reading {
        source,
        data,
        diagnostic: None,
    })
}

#[derive(Deserialize)]
struct SnapshotDocument {
    schema_version: u64,
    availability: String,
    freshness: String,
    sample_age_ms: Option<u64>,
    capabilities: Option<Value>,
    pressure: Option<SnapshotPressure>,
    capacity: Option<SnapshotCapacity>,
    admission: Option<SnapshotAdmission>,
    journal: Option<SnapshotJournal>,
}

#[derive(Deserialize, Serialize)]
struct SnapshotPressure {
    governor: String,
    memory: Option<String>,
    io: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct SnapshotCapacity {
    build_slots: u64,
    build_slots_used: u64,
    startup_slots: u64,
    startup_slots_used: u64,
    lease_count: u64,
    reserved_bytes: u64,
    available_ram_bytes: Option<u64>,
    available_disk_bytes: Option<u64>,
}

#[derive(Deserialize, Serialize)]
struct SnapshotAdmission {
    decision: String,
    reasons: Vec<String>,
    retry_ms: u64,
}

#[derive(Deserialize, Serialize)]
struct SnapshotJournal {
    capacity: u64,
    retained: u64,
    dropped: u64,
    saved: u64,
    samples: u64,
    truncated: bool,
    omitted: u64,
}

pub(super) fn parse_document(value: Value, now: u64) -> Result<Reading, State> {
    match value["schema_version"].as_u64() {
        Some(1) => {}
        Some(_) => return Err(State::Unsupported),
        None => return Err(State::Malformed),
    }
    let doc: SnapshotDocument = serde_json::from_value(value).map_err(|_| State::Malformed)?;
    if doc.schema_version != 1 {
        return Err(State::Unsupported);
    }
    if doc.availability == "offline" {
        return Err(State::Unavailable);
    }
    if doc.availability != "online" {
        return Err(State::Malformed);
    }
    let state = match (doc.freshness.as_str(), doc.sample_age_ms) {
        ("fresh", Some(age)) if age <= 30_000 => State::Fresh,
        ("fresh" | "stale" | "expired", Some(_)) => State::Stale,
        ("unknown", None) => State::Unavailable,
        _ => return Err(State::Malformed),
    };
    let observed = doc.sample_age_ms.and_then(|age| now.checked_sub(age));
    let mut source = Source::failed(state);
    source.observed_ms = observed;
    source.version = Some("snapshot-v1".into());
    source.reads.push("resources".into());
    let mut resources = json!({
        "origin": "passive_snapshot",
        "historical": false,
        "freshness": state,
        "observed_ms": observed,
        "sample_age_ms": doc.sample_age_ms,
        "observed_upstream_support": true,
    });
    if let Some(pressure) = &doc.pressure {
        if !valid_id(&pressure.governor) {
            return Err(State::Malformed);
        }
        resources["governor_level"] = json!(pressure.governor);
        resources["pressure"] = json!(pressure);
    }
    if let Some(capacity) = &doc.capacity {
        resources["available_bytes"] = json!(capacity.available_ram_bytes);
        resources["capacity"] = json!(capacity);
    }
    if let Some(admission) = &doc.admission {
        resources["admission"] = json!(admission);
    }
    if let Some(caps) = &doc.capabilities {
        resources["capabilities"] = caps.clone();
    }
    let mut data = json!({"resources": resources});
    if let Some(journal) = &doc.journal {
        let coverage = if journal.truncated {
            "truncated"
        } else {
            "complete"
        };
        data["resources"]["journal"] = json!(journal);
        data["resources"]["journal_coverage"] = json!(coverage);
        data["resources"]["full_journal"] = json!(!journal.truncated);
        data["journal_coverage"] = json!({
            "state": coverage,
            "full_journal": !journal.truncated,
            "capacity": journal.capacity,
            "retained_rows": journal.retained,
            "omitted_rows": journal.omitted,
            "retained_are_full_journal": !journal.truncated,
        });
    }
    Ok(Reading {
        diagnostic: (doc.freshness == "expired").then_some("Resource Cop observation expired"),
        source,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_document_parses_online_offline_and_truncated() {
        let now = 1_700_000_030_000;
        let online = json!({
            "schema_version": 1,
            "availability": "online",
            "freshness": "fresh",
            "sample_age_ms": 500,
            "capabilities": {"platform": "linux"},
            "pressure": {"governor": "l0_healthy", "memory": "below_advisory", "io": null},
            "capacity": {
                "build_slots": 2, "build_slots_used": 1,
                "startup_slots": 1, "startup_slots_used": 0,
                "lease_count": 1, "reserved_bytes": 1024,
                "available_ram_bytes": 8_589_934_592_u64, "available_disk_bytes": 42_949_672_960_u64
            },
            "admission": {"decision": "defer", "reasons": ["slot_full"], "retry_ms": 250},
            "journal": {"capacity": 256, "retained": 256, "dropped": 0, "saved": 300, "samples": 300, "truncated": true, "omitted": 44}
        });
        let reading = parse_document(online, now).unwrap();
        assert_eq!(reading.source.state, State::Fresh);
        assert_eq!(reading.source.version.as_deref(), Some("snapshot-v1"));
        assert_eq!(reading.data["resources"]["observed_upstream_support"], true);
        assert_eq!(reading.data["journal_coverage"]["state"], "truncated");
        assert_eq!(reading.data["journal_coverage"]["capacity"], 256);

        let offline = json!({
            "schema_version": 1,
            "availability": "offline",
            "freshness": "unknown",
            "sample_age_ms": null
        });
        assert_eq!(
            parse_document(offline, now).unwrap_err(),
            State::Unavailable
        );

        let unsupported = json!({"schema_version": 2, "availability": "online", "freshness": "fresh", "sample_age_ms": 10});
        assert_eq!(
            parse_document(unsupported, now).unwrap_err(),
            State::Unsupported
        );
    }
}
