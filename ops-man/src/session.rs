//! Ephemeral observations. Only completed reads produce local transitions.
use crate::{Report, Request, collect_progress};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};

const KEEP: usize = 128;

#[derive(Default)]
pub struct Session {
    previous: BTreeMap<(String, String), String>,
    recent: VecDeque<Value>,
    sequence: u64,
    started: Option<u64>,
}

impl Session {
    /// Run provider work owned by this dashboard session.
    pub fn with_shutdown<T>(
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        work: impl FnOnce() -> T,
    ) -> T {
        crate::live::with_shutdown(Some(stop), work)
    }

    /// Call with status or events on one host. An ID filters the assembled
    /// timeline, never the inputs used for change detection.
    pub fn refresh(&mut self, req: &Request, mut update: impl FnMut(Report)) -> Report {
        if !req.hosts.is_empty()
            || req.timeline.replay.is_some()
            || !matches!(req.command.as_str(), "status" | "events")
        {
            return collect_progress(req, update);
        }
        let query = Request {
            command: "status".into(),
            id: None,
            ..req.clone()
        };
        let mut report = collect_progress(&query, |mut partial| {
            // Display existing session evidence while the sibling is pending.
            // Only the completed snapshot below can establish a transition.
            self.present(&mut partial, req);
            update(partial);
        });
        if report.outcome == "invalid" {
            return report;
        }
        self.observe(&report);
        self.present(&mut report, req);
        report
    }

    fn observe(&mut self, report: &Report) {
        let mut current: BTreeMap<(String, String), String> = BTreeMap::new();
        for (name, src) in &report.sources {
            current.insert(
                ("provider".into(), name.clone()),
                format!("{:?}", src.state),
            );
        }
        for row in report.data["services"].as_array().into_iter().flatten() {
            if let (Some(id), Some(state)) = (row["id"].as_str(), row["state"].as_str()) {
                current.insert(("service".into(), id.into()), state.into());
            }
        }
        let initial = self.started.is_none();
        let start = *self.started.get_or_insert(report.collected_ms);
        let no_records = report.data["events"].as_array().is_none_or(Vec::is_empty);
        for ((kind, id), state) in &current {
            let reason = match self.previous.get(&(kind.clone(), id.clone())) {
                Some(old) if old != state => format!("{kind} {id}: {old} -> {state}"),
                None if initial && no_records && kind == "provider" && report.exit_code() != 4 => {
                    format!("{id} sampled: {state}")
                }
                None if !initial && kind == "service" => format!("First observed {id}: {state}"),
                _ => continue,
            };
            self.sequence += 1;
            self.recent.push_front(json!({
                "id":format!("local:{start}:{}",self.sequence), "source":"ops-man",
                "kind":"session", "entity":id, "host":report.host, "observed_ms":report.collected_ms,
                "reason":reason, "previous":self.previous.get(&(kind.clone(),id.clone())), "current":state
            }));
            self.recent.truncate(KEEP);
        }
        self.previous = current;
    }

    fn present(&self, report: &mut Report, req: &Request) {
        report.command.clone_from(&req.command);
        if !self.recent.is_empty() {
            let mut events: Vec<_> = self.recent.iter().cloned().collect();
            if let Some(rows) = report.data["events"].as_array_mut() {
                events.append(rows);
            }
            report.data["events"] = Value::Array(events);
        }
        if req.command == "events"
            && let Some(data) = report.data.as_object_mut()
        {
            data.retain(|k, _| {
                matches!(
                    k.as_str(),
                    "events"
                        | "invocations"
                        | "pending_provider"
                        | "refresh_pending"
                        | "journal_coverage"
                )
            });
        }
        crate::timeline::prepare(report, req);
    }
}

#[test]
fn bounded_changes_preserve_provider_evidence() {
    let mut session = Session::default();
    let mut query = Request {
        command: "events".into(),
        fixture: Some("demo".into()),
        ..Default::default()
    };
    let first = session.refresh(&query, |_| {});
    for i in 0..500 {
        query.fixture = Some(if i % 2 == 0 { "partial" } else { "demo" }.into());
        let report = session.refresh(&query, |_| {});
        let events = report.data["events"].as_array().unwrap();
        let valid = |rows: &[Value]| {
            rows.len() <= KEEP
                && rows
                    .iter()
                    .all(|r| r["source"] == "ops-man" && r["kind"] == "session")
        };
        let provider_count = if i % 2 == 0 { 1 } else { 2 };
        let changes = &events[..events.len() - provider_count];
        assert!(valid(changes));
        assert!(!valid(&vec![events[0].clone(); KEEP + 1]));
        let mut forgery = events[0].clone();
        forgery["source"] = json!("rcop");
        assert!(!valid(&[forgery]));
        assert_eq!(
            events.last(),
            first.data["events"].as_array().unwrap().last()
        );
        assert_eq!(changes.len(), KEEP.min(i + 1));
        assert_eq!(events[0]["observed_ms"], first.collected_ms);
        assert_ne!(events[0]["id"], events[1]["id"]);
    }
}
