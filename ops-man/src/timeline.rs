//! Keep provider order and label uncertainty rather than sorting missing clocks as epoch zero.
use crate::{Report, Request};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const MAX_RECORDS: usize = 1000 + 128;

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub export: bool,
    pub replay: Option<std::sync::Arc<Report>>,
    pub file: Option<String>,
    source: Option<String>,
    entity: Option<String>,
    since: Option<u64>,
    until: Option<u64>,
    limit: Option<usize>,
}

impl Query {
    pub fn set(&mut self, arg: &str, value: Option<String>) -> bool {
        let Some(s) = value
            .filter(|v| !v.is_empty() && !v.starts_with('-') && !v.chars().any(char::is_control))
        else {
            return false;
        };
        match arg {
            "--source" if self.source.is_none() => self.source = Some(s),
            "--entity" if self.entity.is_none() => self.entity = Some(s),
            "--since-ms" if self.since.is_none() => {
                self.since = s.parse().ok();
                return self.since.is_some();
            }
            "--until-ms" if self.until.is_none() => {
                self.until = s.parse().ok();
                return self.until.is_some();
            }
            "--limit" if self.limit.is_none() => {
                self.limit = s.parse().ok().filter(|n| (1..=MAX_RECORDS).contains(n));
                return self.limit.is_some();
            }
            _ => return false,
        }
        true
    }

    pub fn valid_for(&self, command: &str) -> bool {
        let used = self.source.is_some()
            || self.entity.is_some()
            || self.since.is_some()
            || self.until.is_some()
            || self.limit.is_some()
            || self.file.is_some();
        (!self.export || (command == "events" && self.file.is_none()))
            && (!used || matches!(command, "events" | "tui"))
            && self.since.unwrap_or(0) <= self.until.unwrap_or(u64::MAX)
    }

    fn matches(&self, row: &Value) -> bool {
        let time = row["observed_ms"].as_u64();
        self.source.as_ref().is_none_or(|v| row["source"] == *v)
            && self.entity.as_ref().is_none_or(|v| row["entity"] == *v)
            && self.since.is_none_or(|n| time.is_some_and(|t| t >= n))
            && self.until.is_none_or(|n| time.is_some_and(|t| t <= n))
    }
}

pub(crate) fn select(report: &mut Report, req: &Request) {
    if let Some(rows) = report.data.get_mut("events").and_then(Value::as_array_mut) {
        rows.retain(|row| {
            req.id.as_ref().is_none_or(|v| row["id"] == *v) && req.timeline.matches(row)
        });
        rows.truncate(req.timeline.limit.unwrap_or(MAX_RECORDS));
    }
}

pub(crate) fn prepare(report: &mut Report, req: &Request) {
    if req.command == "events" || report.data.get("events").is_some() {
        report.data["sleepi_history"] = json!(if req.fixture.is_some() {
            "fixture"
        } else {
            "unsupported"
        });
    }
    if let Some(rows) = report.data.get_mut("events").and_then(Value::as_array_mut) {
        if matches!(req.fixture.as_deref(), Some("incident" | "coincidence")) {
            rows.sort_by_key(|r| std::cmp::Reverse(r["observed_ms"].as_u64()));
        }
        annotate(rows, &report.host, report.collected_ms);
    }
    select(report, req);
}

// An event can be joined only to other evidence on the same host and boot.
// Equal timestamps give a coincidence, never a directional link.
fn annotate(rows: &mut Vec<Value>, host: &str, now: u64) {
    let mut identities = HashMap::new();
    // Hash borrowed rows before mutation instead of copying every record.
    // Without a boot identity even equal observations can be distinct.
    let keep: Vec<_> = {
        let mut unique = HashSet::with_capacity(rows.len());
        rows.iter()
            .map(|row| !row["boot_id"].is_string() || unique.insert(row))
            .collect()
    };
    let mut keep = keep.into_iter();
    let mut links = HashMap::new();
    let mut clocks = HashMap::new();
    rows.retain_mut(|row| {
        if !keep.next().unwrap() {
            return false;
        }
        row["host"] = json!(host);
        let source = row["source"].as_str().unwrap_or_default().to_owned();
        let boot = row["boot_id"].as_str().map(str::to_owned);
        let key = (source, boot.clone(), row["id"].clone());
        if let Some(boot) = boot {
            if let Some(id) = row["evidence_id"].as_str() {
                *links.entry((boot.clone(), id.to_owned())).or_insert(0) += 1;
            }
            if let Some(time) = row["observed_ms"].as_u64() {
                *clocks.entry((boot, time)).or_insert(0) += 1;
            }
        }
        *identities.entry(key).or_insert(0) += 1;
        true
    });
    type Clock = (String, Option<u64>, Option<u64>);
    let mut previous = HashMap::<String, Clock>::new();
    let mut duplicates = HashMap::new();
    for row in rows {
        let source = row["source"].as_str().unwrap_or_default().to_owned();
        let boot = row["boot_id"].as_str().map(str::to_owned);
        let time = row["observed_ms"].as_u64();
        let seq = row["sequence"].as_u64();
        let mut flags = vec![];
        if time.is_none() || (row["historical"] == true && row["monotonic_ms"].is_null()) {
            flags.push("missing_clock");
        }
        if time.is_some_and(|t| t > now) {
            flags.push("clock_skew");
        }
        if row["dropped"].as_u64().unwrap_or(0) > 0 {
            flags.push("gap");
        }
        // Scope occurrences to this host's provider, boot and event ID.
        // Redaction can make distinct payloads identical after this point.
        let key = (source.clone(), boot.clone(), row["id"].clone());
        if identities[&key] > 1 {
            flags.push("id_conflict");
            let n = duplicates.entry(key).or_insert(0);
            *n += 1;
            row["occurrence"] = json!(*n);
        }
        let mut relation = "none";
        if let Some(boot) = boot {
            if let Some((prior, prev_seq, prev_time)) =
                previous.insert(source, (boot.clone(), seq, time))
            {
                if prior != boot {
                    flags.push("boot_change");
                } else if let (Some(a), Some(b)) = (prev_seq, seq) {
                    if a.abs_diff(b) > 1 {
                        flags.push("gap");
                    }
                    if let (Some(t), Some(u)) = (prev_time, time)
                        && ((a > b && t < u) || (b > a && u < t))
                    {
                        flags.push("clock_skew");
                    }
                }
            }
            if let Some(id) = row["evidence_id"].as_str()
                && links[&(boot.clone(), id.to_owned())] > 1
            {
                relation = "shared_id";
            } else if let Some(t) = time
                && clocks[&(boot, t)] > 1
            {
                relation = "coincident";
            }
        } else if row["source"] != "ops-man" {
            flags.push("unknown_boot");
        }
        flags.sort_unstable();
        flags.dedup();
        row["order_uncertain"] = json!(!flags.is_empty() || relation == "coincident");
        row["flags"] = json!(flags);
        row["relation"] = json!(relation);
    }
}
