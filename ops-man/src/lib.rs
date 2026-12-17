//! Shared operation model. The terminal and CLI consume the same reports.
pub mod action;
pub mod capture;
pub mod fixture;
mod live;
pub mod mesh;
pub mod remote;
mod session;
pub mod timeline;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub use session::Session;
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

pub const READS: &[&str] = &[
    "status",
    "resources",
    "workloads",
    "services",
    "events",
    "doctor",
    "capabilities",
];
pub const WIKI_URL: &str = "https://github.com/ndx-au/ops-man/wiki";
pub const USAGE_HINT: &str =
    "Usage: ops-man <command> [--json] [--id ID] [--fixture demo|partial|none]
Example: ops-man status --fixture demo --json
Wiki: https://github.com/ndx-au/ops-man/wiki";
pub const HELP: &str =
    "Usage: ops-man <command> [--json] [--id ID] [--fixture demo|partial|none] [--now-ms N]
SSH: ops-man <read> --host ALIAS  |  ops-man tui --host ALIAS [--host PEER]
Commands: status resources workloads services events doctor capabilities help version tui
Events: ops-man events [--samples 1..120] [--id EVENT_ID] [--json]
        [--source NAME] [--entity ID] [--since-ms N] [--until-ms N] [--limit 1..1128]
Archive: ops-man events --fixture demo --export --json > incident.json
Replay (events only): ops-man tui --replay incident.json
Select an event ID: ops-man events --replay incident.json --id s1
Select an entity:   ops-man events --replay incident.json --entity indexer
Provider checks: ops-man doctor --json  |  ops-man tui (6 Diagnostics)
Read-only demo: ops-man tui --fixture demo
Actions: ops-man wake|cancel --id ID --controls [--confirm] [--json]
Terminal: ops-man tui [--controls] [--fixture demo] [--ascii] [--no-color] [--mesh | --standalone]
Interactive default: local dashboard with automatic read-only fleet view.
Mesh: ops-man --mesh [--json] [--fixture demo|mesh-8peers|mesh-duplicate|mesh-outage|none]
Wiki: https://github.com/ndx-au/ops-man/wiki
Use --id for an exact service, workload or event ID. Use --entity for events about an entity.";

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub command: String,
    pub hosts: Vec<String>,
    pub fixture: Option<String>,
    pub now_ms: Option<u64>,
    pub id: Option<String>,
    pub json: bool,
    pub mesh: bool,
    pub samples: Option<u8>,
    pub controls: bool,
    pub confirm: bool,
    pub timeline: Box<timeline::Query>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Fresh,
    Stale,
    Unavailable,
    Unsupported,
    Denied,
    Malformed,
    TimedOut,
    Oversized,
    ClockSkew,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub state: State,
    pub observed_ms: Option<u64>,
    pub version: Option<String>,
    pub reads: Vec<String>,
    pub actions: Vec<String>,
}

impl Source {
    pub fn failed(state: State) -> Self {
        Self {
            state,
            observed_ms: None,
            version: None,
            reads: vec![],
            actions: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Error {
    pub source: String,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    #[serde(deserialize_with = "read_major")]
    pub schema_version: u8,
    pub command: String,
    pub mode: String,
    pub host: String,
    pub collected_ms: u64,
    pub outcome: String,
    pub sources: BTreeMap<String, Source>,
    pub data: Value,
    pub errors: Vec<Error>,
}

fn read_major<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    match u8::deserialize(deserializer)? {
        1 => Ok(1),
        _ => Err(serde::de::Error::custom("unsupported schema major")),
    }
}

impl Report {
    pub fn exit_code(&self) -> u8 {
        match self.outcome.as_str() {
            "ok" => 0,
            "invalid" => 2,
            "partial" => 3,
            "unavailable" => 4,
            _ => 5,
        }
    }
    pub fn invalid(mut self, message: &str) -> Self {
        self.outcome = "invalid".into();
        self.errors.push(Error {
            source: "ops-man".into(),
            code: "invalid_request".into(),
            message: message.into(),
        });
        self
    }
    pub fn new(req: &Request) -> Self {
        Self {
            schema_version: 1,
            command: req.command.clone(),
            mode: if req.fixture.is_some() || req.timeline.replay.is_some() {
                "replay"
            } else {
                "live"
            }
            .into(),
            host: req.hosts.first().cloned().unwrap_or_else(|| "local".into()),
            collected_ms: req.now_ms.unwrap_or_else(|| {
                if req.fixture.is_some() {
                    fixture::CLOCK
                } else {
                    now_ms()
                }
            }),
            outcome: "ok".into(),
            sources: BTreeMap::new(),
            data: json!({}),
            errors: vec![],
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Provider boundary. A missing source contributes no fabricated measurements.
#[derive(Clone, Debug)]
pub struct Reading {
    pub(crate) diagnostic: Option<&'static str>,
    pub source: Source,
    pub data: Value,
}
impl Reading {
    pub fn failed(state: State) -> Self {
        Self {
            source: Source::failed(state),
            diagnostic: None,
            data: json!({}),
        }
    }
}

pub fn collect(req: &Request) -> Report {
    if action::VERBS.contains(&req.command.as_str()) {
        return action::run(req);
    }
    let mut session = Session::default();
    let mut result = session.refresh(req, |_| {});
    for _ in 1..req.samples.unwrap_or(1) {
        std::thread::sleep(std::time::Duration::from_secs(5));
        result = session.refresh(req, |_| {});
    }
    if req.timeline.export {
        return capture::export(result).unwrap_or_else(|message| Report::new(req).invalid(message));
    }
    result
}

/// For a live refresh, publish the first source while the sibling is pending.
/// Always use the returned report as the authoritative final result.
pub fn collect_progress(req: &Request, mut update: impl FnMut(Report)) -> Report {
    if !req.hosts.is_empty() {
        return remote::read(req);
    }
    if req.mesh && req.command == "mesh" {
        return mesh::collect_report(req);
    }
    if let Some(replay) = &req.timeline.replay {
        let mut report = (**replay).clone();
        report.command.clone_from(&req.command);
        timeline::select(&mut report, req);
        return report;
    }
    let mut report = Report::new(req);
    match req.command.as_str() {
        "help" => {
            report.data = json!({"help":HELP});
            return report;
        }
        "version" => {
            report.data = json!({"version":env!("CARGO_PKG_VERSION")});
            return report;
        }
        c if !READS.contains(&c) => return report.invalid("Unknown command. Try ops-man --help"),
        _ => (),
    }
    if let Some(case) = &req.fixture
        && !fixture::valid(case)
    {
        return report.invalid("Unknown fixture");
    }
    if req.fixture.is_some() {
        return assemble(req, report, None);
    }
    let samples = live::collect(&req.command, |samples, index| {
        let mut early = assemble(req, Report::new(req), Some(samples.clone()));
        let pending = ["sleepi", "rcop"][index];
        early.sources.remove(pending);
        early.errors.retain(|e| e.source != pending);
        early.data["pending_provider"] = json!(pending);
        early.data["refresh_pending"] = json!(true);
        update(early);
    });
    assemble(req, Report::new(req), Some(samples))
}

fn assemble(req: &Request, mut report: Report, mut samples: Option<live::Samples>) -> Report {
    let mut calls = vec![];
    for (index, name) in ["rcop", "sleepi"].into_iter().enumerate() {
        if samples.is_some() && !live::relevant(&req.command, name) {
            continue;
        }
        let reading = if let Some(case) = &req.fixture {
            calls.push(format!("fixture:{name}:read"));
            fixture::read(name, case, report.collected_ms)
        } else {
            std::mem::replace(
                &mut samples.as_mut().expect("live provider readings")[index],
                Reading::failed(State::Unavailable),
            )
        };
        let state = reading.source.state;
        if state != State::Fresh {
            report.errors.push(Error {
                source: name.into(),
                code: serde_json::to_value(state)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .into(),
                message: reading.diagnostic.map_or_else(
                    || match state {
                        State::Unsupported => format!("{name} observation format unsupported"),
                        State::Stale => format!("{name} last observation is stale"),
                        State::Unavailable => format!("{name} observation unavailable"),
                        _ => format!("{name} sample is {state:?}"),
                    },
                    str::to_owned,
                ),
            });
        }
        report.sources.insert(name.into(), reading.source);
        // Move the potentially large history directly into the response. Only
        // a progressive snapshot needs a separate copy while a peer is pending.
        let Value::Object(data) = reading.data else {
            unreachable!("adapters produce objects")
        };
        for (key, value) in data {
            if key == "journal_coverage" {
                report.data[key] = value;
                continue;
            }
            if req.command != "status" && req.command != key {
                continue;
            }
            if key == "events"
                && let Some(Value::Array(events)) = report.data.get_mut(&key)
            {
                if let Value::Array(mut more) = value {
                    events.append(&mut more);
                }
            } else {
                report.data[key] = value;
            }
        }
    }
    let unreachable = report.data["services"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|row| row["state"] == "unreachable"));
    if let Some(id) = &req.id
        && let Some(rows) = report
            .data
            .get_mut(&req.command)
            .and_then(Value::as_array_mut)
    {
        rows.retain(|row| row["id"] == *id);
    }
    match req.command.as_str() {
        "capabilities" | "doctor" => {
            report.data = json!({"commands":READS,"action_commands":action::VERBS,"read_only":true,"controls":"--controls previews. --confirm also required for dispatch.","version":env!("CARGO_PKG_VERSION"),"exit_codes":{"ok":0,"invalid":2,"partial":3,"unavailable":4,"action_error":5}})
        }
        cmd => {
            let relevant = report
                .sources
                .iter()
                .filter(|(name, _)| match cmd {
                    "services" => *name == "sleepi",
                    "resources" | "workloads" => *name == "rcop",
                    _ => true,
                })
                .map(|(_, s)| s.state)
                .collect::<Vec<_>>();
            report.outcome = if relevant.iter().all(|s| *s == State::Fresh) {
                "ok"
            } else if relevant
                .iter()
                .any(|s| matches!(s, State::Fresh | State::Stale | State::ClockSkew))
            {
                "partial"
            } else {
                "unavailable"
            }
            .into();
        }
    }
    if req.command == "capabilities" {
        report.data["ssh"] =
            json!({"argument":"--host ALIAS","read_only":true,"max_tui_targets":remote::MAX_HOSTS});
        report.data["incident_review"] = json!({"max_records":timeline::MAX_RECORDS,"incident_version":1,"export_bytes":capture::MAX_BYTES,"replay":true,"filters":["source","entity","since_ms","until_ms","limit","id"]});
        report.data["mesh"] = json!({"argument":"--mesh","read_only":true,"protocol_pin":"ndx-au/ndu@09d0941","max_frame_bytes":mesh::protocol::MAX_FRAME_BYTES});
    }
    if samples.is_some() {
        if matches!(req.command.as_str(), "doctor" | "capabilities") {
            report.data["limitations"] = json!([
                "Resource Cop daemon reads disabled. No budget or admission.",
                "Sleepi startup waits may appear as starting. Only explicit wait eligibility permits cancellation."
            ]);
        }
        if unreachable && report.sources["sleepi"].state != State::Unavailable {
            if report.outcome == "ok" {
                report.outcome = "partial".into();
            }
            report.errors.push(Error {
                source: "sleepi".into(),
                code: "unreachable".into(),
                message: "One or more service endpoints are inaccessible".into(),
            });
        }
        if matches!(req.command.as_str(), "resources" | "workloads" | "events")
            && report.data.get(&req.command).is_none()
        {
            report.outcome = "unavailable".into();
            report.errors.push(Error {
                source: "rcop".into(),
                code: "missing_observation".into(),
                message: format!("No {} observation in this input", req.command),
            });
        }
    }
    if req.fixture.is_some() {
        report.data["invocations"] = json!(calls);
    }
    report
}

#[test]
fn forward_compatibility() {
    let mut value = serde_json::to_value(Report::new(&Request::default())).unwrap();
    value["future"] = json!(true);
    assert!(serde_json::from_value::<Report>(value.clone()).is_ok());
    value["schema_version"] = json!(2);
    assert!(
        serde_json::from_value::<Report>(value)
            .unwrap_err()
            .to_string()
            .contains("unsupported schema major")
    );
}
