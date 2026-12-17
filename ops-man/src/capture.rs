//! Incident v1 is a restricted report. Never write a raw provider response,
//! local path, diagnostic string, action capability or arbitrary reason.
use crate::{Report, Source, State, timeline::MAX_RECORDS};
use rustix::fs::OFlags;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs::OpenOptions,
    io::Read,
    os::unix::fs::OpenOptionsExt,
};

pub const MAX_BYTES: usize = 1_048_576;
const BAD: &str = "Malformed incident capture";
const LARGE: &str = "Incident exceeds record or byte limit";
const MAJOR: &str = "Unsupported incident or report version";

fn known_id(name: &str) -> bool {
    matches!(
        name,
        "r1" | "s1" | "pressure" | "idle" | "deferred" | "restart" | "recovery"
    ) || name
        .strip_prefix("local:")
        .and_then(|s| s.split_once(':'))
        .is_some_and(|(a, b)| a.parse::<u64>().is_ok() && b.parse::<u64>().is_ok())
}
fn known_boot(s: &str) -> bool {
    matches!(s, "boot-a" | "boot-b")
        || s.strip_prefix("boot-")
            .is_some_and(|v| v.parse::<u64>().is_ok())
        || (s.len() == 36
            && s.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            }))
}

#[derive(Default)]
struct Labels {
    boots: HashMap<String, String>,
    services: HashMap<String, String>,
    importing: bool,
}

fn alias(map: &mut HashMap<String, String>, prefix: &str, value: &str) -> String {
    let n = map.len() + 1;
    map.entry(value.into())
        .or_insert_with(|| format!("{prefix}-{n}"))
        .clone()
}

impl Labels {
    // Reconstruct from the same allowlist on import. Captures are untrusted
    // files and an unknown additive field must never reach the terminal.
    fn event(&mut self, row: &Value) -> Result<Value, &'static str> {
        let source = row["source"].as_str().ok_or(BAD)?;
        let id = row["id"].as_str().ok_or(BAD)?;
        let flags = row["flags"].as_array().ok_or(BAD)?;
        if !matches!(source, "rcop" | "sleepi" | "ops-man")
            || row["host"] != "local"
            || !row
                .get("observed_ms")
                .is_some_and(|v| v.is_null() || v.is_u64())
            || !row["order_uncertain"].is_boolean()
            || !matches!(
                row["relation"].as_str(),
                Some("none" | "coincident" | "shared_id")
            )
            || row["order_uncertain"] != (!flags.is_empty() || row["relation"] == "coincident")
            || (row["observed_ms"].is_null() && !flags.iter().any(|v| v == "missing_clock"))
            || (row["dropped"].as_u64().unwrap_or(0) > 0 && !flags.iter().any(|v| v == "gap"))
            || (row["relation"] == "shared_id" && row["evidence_id"] != "request-42")
            || flags.len() > 7
            || flags.iter().any(|f| {
                !matches!(
                    f.as_str(),
                    Some(
                        "gap"
                            | "missing_clock"
                            | "boot_change"
                            | "clock_skew"
                            | "unknown_boot"
                            | "id_conflict"
                    )
                )
            })
        {
            return Err(BAD);
        }
        let mut out = json!({"source":source,"host":"local","observed_ms":row["observed_ms"],
            "order_uncertain":row["order_uncertain"],"flags":flags,"relation":row["relation"]});
        for key in ["sequence", "monotonic_ms", "occurrence", "dropped"] {
            if let Some(n) = row.get(key)
                && !n.is_null()
            {
                out[key] = json!(n.as_u64().ok_or(BAD)?);
            }
        }
        for key in ["historical", "onset"] {
            if let Some(b) = row.get(key) {
                out[key] = json!(b.as_bool().ok_or(BAD)?);
            }
        }
        if let Some(s) = row["boot_id"].as_str() {
            out["boot_id"] = json!(if known_boot(s) {
                s.to_owned()
            } else {
                alias(&mut self.boots, "capture", s)
            });
        } else if !row["boot_id"].is_null() {
            return Err(BAD);
        }
        let boot = out["boot_id"].as_str().unwrap_or("unknown");
        out["id"] = if source == "rcop" && id.starts_with("rcop:") {
            let seq = row["sequence"].as_u64().ok_or(BAD)?;
            if id
                != format!(
                    "rcop:{}:{seq}",
                    row["boot_id"].as_str().unwrap_or("unknown")
                )
            {
                return Err(BAD);
            }
            json!(format!("rcop:{boot}:{seq}"))
        } else if known_id(id) {
            json!(id)
        } else {
            return Err(BAD);
        };
        if let Some(entity) = row["entity"].as_str() {
            out["entity"] = json!(if matches!(
                entity,
                "indexer" | "compile" | "preview" | "rcop" | "sleepi"
            ) || self.importing
                && entity
                    .strip_prefix("entity-")
                    .is_some_and(|n| n.parse::<u64>().is_ok())
            {
                entity.to_owned()
            } else {
                alias(&mut self.services, "entity", entity)
            });
        }
        if row["evidence_id"] == "request-42" {
            out["evidence_id"] = json!("request-42");
        }
        if source == "ops-man" {
            out["kind"] = json!("session");
            for key in ["previous", "current"] {
                if let Some(state) = row[key].as_str().filter(|s| {
                    matches!(
                        *s,
                        "ready"
                            | "starting"
                            | "asleep"
                            | "checking"
                            | "failed"
                            | "stopping"
                            | "unreachable"
                            | "awake"
                            | "waiting"
                            | "unavailable"
                            | "Fresh"
                            | "Stale"
                            | "ClockSkew"
                            | "Unavailable"
                            | "Malformed"
                            | "TimedOut"
                            | "Denied"
                            | "Unsupported"
                            | "Oversized"
                    )
                }) {
                    out[key] = json!(state);
                }
            }
        }
        if let Some(s) = row["reason"].as_str() {
            out["reason"] = json!(match s {
                "Memory contention"
                | "Idle interval reached"
                | "Wake deferred for capacity"
                | "Service ready after recovery"
                | "Restart after evidence gap"
                | "All build slots occupied"
                | "Waiting for build capacity" => s,
                _ => "Observation (details redacted)",
            });
        }
        if let Some(action) = row["action"].as_str() {
            out["action"] = json!(match action {
                "observe" | "L0" | "L1" | "L2" | "L3" | "L4" | "L5" => action,
                _ => "[redacted]",
            });
            out["outcome"] = json!(
                row["outcome"]
                    .as_str()
                    .filter(|s| matches!(
                        *s,
                        "observed" | "proposed" | "skipped" | "failed" | "completed" | "ok"
                    ))
                    .unwrap_or("[redacted]")
            );
        }
        Ok(out)
    }
}

fn project(mut input: Report, importing: bool) -> Result<Report, &'static str> {
    let events = input.data["events"].as_array().ok_or(BAD)?;
    if events.len() > MAX_RECORDS {
        return Err(LARGE);
    }
    let mut labels = Labels {
        importing,
        ..Default::default()
    };
    let clean = events
        .iter()
        .map(|v| labels.event(v))
        .collect::<Result<Vec<_>, _>>()?;
    // Check the projected identity, including aliased boots. A filtered
    // capture may retain just one conflicting occurrence, with any positive
    // ordinal. Repeated unnumbered IDs and mixed numbering are ambiguous.
    let mut groups = HashMap::new();
    for row in &clean {
        let key = (&row["source"], &row["boot_id"], &row["id"]);
        let occurrence = row["occurrence"].as_u64();
        let conflict = row["flags"]
            .as_array()
            .ok_or(BAD)?
            .iter()
            .any(|f| f == "id_conflict");
        let seen = groups.entry(key).or_insert_with(HashSet::new);
        if occurrence == Some(0)
            || conflict != occurrence.is_some()
            || (!seen.is_empty() && (occurrence.is_none() || seen.contains(&None)))
            || !seen.insert(occurrence)
        {
            return Err(BAD);
        }
    }
    let history = match input.data["sleepi_history"].as_str() {
        Some(h @ ("fixture" | "unsupported")) => h,
        _ => return Err(BAD),
    };
    input.data = json!({"incident_version":1,"scope":"events_only","sleepi_history":history,"events":clean,"read_only":true});
    input.mode = "replay".into();
    input.errors.clear();
    if input.outcome == "partial" {
        input.errors.push(crate::Error {
            source: "ops-man".into(),
            code: "partial_capture".into(),
            message: "Original observations incomplete or stale".into(),
        });
    }
    input
        .sources
        .retain(|key, _| matches!(key.as_str(), "sleepi" | "rcop"));
    for src in input.sources.values_mut() {
        let mut archived = Source::failed(match src.state {
            State::Fresh => State::Stale,
            state => state,
        });
        archived.observed_ms = src.observed_ms;
        if src.reads.iter().any(|r| r == "events") {
            archived.reads.push("events".into());
        }
        *src = archived;
    }
    Ok(input)
}

pub(crate) fn export(report: Report) -> Result<Report, &'static str> {
    if report.exit_code() == 4 || report.data.get("events").is_none() {
        return Err("No timeline to export");
    }
    let clean = project(report, false)?;
    // Include the trailing LF emitted by the CLI.
    if serde_json::to_vec(&clean).map_err(|_| BAD)?.len() >= MAX_BYTES {
        return Err(LARGE);
    }
    Ok(clean)
}

pub fn load(path: &str) -> Result<Report, &'static str> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| "Cannot open incident capture")?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err(BAD);
    }
    let mut buf = vec![];
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|_| BAD)?;
    if buf.len() > MAX_BYTES {
        return Err(LARGE);
    }
    let input: Value = serde_json::from_slice(&buf).map_err(|_| BAD)?;
    if input["schema_version"] != 1 || input["data"]["incident_version"] != 1 {
        return Err(MAJOR);
    }
    let report: Report = serde_json::from_value(input).map_err(|_| BAD)?;
    if report.command != "events"
        || report.host != "local"
        || report.mode != "replay"
        || !matches!(report.outcome.as_str(), "ok" | "partial")
        || report.data["read_only"] != true
    {
        return Err(BAD);
    }
    project(report, true)
}
