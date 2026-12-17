//! Resource Cop's offline journal is the only qualified read path candidate.
//! Never substitute daemon status, which performs lease housekeeping.
use super::{Reading, Source, State, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(super) fn limit() -> usize {
    std::env::var("OPS_MAN_HISTORY_LIMIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|n| (1..=1000).contains(n))
        .unwrap_or(10)
}

#[derive(Deserialize)]
struct History {
    schema_version: u64,
    records: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    sequence: u64,
    onset: bool,
    dropped: u64,
    action: String,
    outcome: String,
    frame: Frame,
}

#[derive(Deserialize, Serialize)]
struct Frame {
    timestamp_unix_ms: Option<u64>,
    boot_id: Option<String>,
    monotonic_ms: Option<u64>,
    sample_age_ms: u64,
    stale: bool,
    memory_some_avg10: Option<f64>,
    memory_full_avg10: Option<f64>,
    io_some_avg10: Option<f64>,
    io_full_avg10: Option<f64>,
    available_bytes: Option<u64>,
    zram_physical_bytes: Option<u64>,
    swap_in_pages_per_sec: Option<f64>,
    swap_out_pages_per_sec: Option<f64>,
    interval_ms: Option<u64>,
    truncated: bool,
    #[serde(skip_serializing)]
    workloads: Option<Vec<Workload>>,
}

#[derive(Deserialize, Serialize)]
struct Workload {
    id: String,
    memory_bytes: Option<u64>,
    memory_delta_bytes: Option<i64>,
    read_bytes: Option<u64>,
    write_bytes: Option<u64>,
    io_some_avg10: Option<f64>,
}

fn freshness(frame: &Frame, now: u64) -> State {
    let Some(timestamp) = frame.timestamp_unix_ms else {
        return State::Stale;
    };
    match now.checked_sub(timestamp) {
        None => State::ClockSkew,
        Some(age) if age > 30_000 || frame.stale || frame.sample_age_ms > 30_000 => State::Stale,
        _ => State::Fresh,
    }
}

pub(super) fn parse(value: Value, now: u64) -> Result<Reading, State> {
    if value["schema_version"].as_u64().is_some_and(|v| v != 1) {
        return Err(State::Unsupported);
    }
    let history: History = serde_json::from_value(value).map_err(|_| State::Malformed)?;
    if history.schema_version != 1 || history.records.len() > limit() {
        return Err(State::Malformed);
    }
    let truncated = history.records.iter().any(|record| record.frame.truncated);
    let coverage = if truncated { "truncated" } else { "complete" };
    let mut source = Source::failed(State::Fresh);
    source.version = Some("history-v1".into());
    source.reads.push("events".into());
    let mut data = json!({"events":[]});
    let mut events = Vec::with_capacity(history.records.len());
    for record in &history.records {
        let frame = &record.frame;
        if frame.boot_id.as_deref().is_some_and(|s| !valid_id(s)) {
            return Err(State::Malformed);
        }
        let id = format!(
            "rcop:{}:{}",
            frame.boot_id.as_deref().unwrap_or("unknown"),
            record.sequence
        );
        events.push(json!({
            "id":id, "source":"rcop", "boot_id":frame.boot_id, "sequence":record.sequence,
            "observed_ms":frame.timestamp_unix_ms, "monotonic_ms":frame.monotonic_ms,
            "onset":record.onset, "dropped":record.dropped, "action":super::reason(&record.action),
            "outcome":super::reason(&record.outcome), "freshness":freshness(frame, now), "historical":true,
            "journal_coverage":coverage, "full_journal":!truncated
        }));
    }
    data["events"] = Value::Array(events);
    if let Some(record) = history.records.first() {
        let frame = &record.frame;
        source.observed_ms = frame.timestamp_unix_ms;
        source.state = freshness(frame, now);
        source.reads.push("resources".into());
        data["resources"] = json!(frame);
        data["resources"]["historical"] = json!(true);
        data["resources"]["freshness"] = json!(source.state);
        data["resources"]["journal_coverage"] = json!(coverage);
        data["resources"]["full_journal"] = json!(!truncated);
        data["journal_coverage"] = json!({
            "state": coverage,
            "full_journal": !truncated,
            "retained_rows": history.records.len(),
            "retained_are_full_journal": !truncated,
        });
        if let Some(groups) = &frame.workloads {
            let mut rows = Vec::new();
            let mut ids = std::collections::HashSet::new();
            for group in groups {
                if !valid_id(&group.id) || !ids.insert(&group.id) {
                    return Err(State::Malformed);
                }
                let mut row = json!(group);
                row["historical"] = json!(true);
                row["interval_ms"] = json!(frame.interval_ms);
                row["observed_ms"] = json!(frame.timestamp_unix_ms);
                row["freshness"] = json!(source.state);
                rows.push(row);
            }
            source.reads.push("workloads".into());
            data["workloads"] = Value::Array(rows);
        }
    }
    Ok(Reading {
        source,
        data,
        diagnostic: None,
    })
}
