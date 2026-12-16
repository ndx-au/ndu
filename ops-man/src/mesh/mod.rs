//! Read-only NDU Mesh v1 floor view (P09).
//! Never binds listeners, announces, discovers peers, or routes to control paths.

pub mod fixture;
pub mod protocol;
pub mod sub;

use crate::{Error, Report, Request, Source, State};
use protocol::MeshTracker;
use serde_json::json;
use std::time::Duration;

pub fn collect_report(req: &Request) -> Report {
    let mut report = Report::new(req);
    report.host = "mesh".into();
    report.command = if req.command.is_empty() {
        "mesh".into()
    } else {
        req.command.clone()
    };

    if !req.mesh {
        return report.invalid("Mesh view requires explicit --mesh");
    }
    if req.controls || req.confirm || !req.hosts.is_empty() || req.timeline.file.is_some() {
        return report.invalid(
            "Mesh view is strictly read-only and isolated from local/SSH/replay controls",
        );
    }

    let now = report.collected_ms;
    let mut tracker = MeshTracker::default();
    let mut source_state = State::Fresh;
    let mut errors = Vec::new();

    if let Some(case) = &req.fixture {
        match fixture::load_tracker(case, now) {
            Ok(t) => tracker = t,
            Err(why) => return report.invalid(why),
        }
    } else {
        match sub::default_endpoint() {
            Ok(endpoint) => {
                match sub::poll_local_once(&endpoint, Duration::from_millis(500), |frame| {
                    if let Err(err) = tracker.apply_frame(frame, now) {
                        source_state = match err {
                            protocol::MeshError::Oversized => State::Oversized,
                            protocol::MeshError::UnsupportedVersion(_) => State::Unsupported,
                            _ => State::Malformed,
                        };
                        errors.push(Error {
                            source: "mesh".into(),
                            code: err.code().into(),
                            message: err.message(),
                        });
                    }
                }) {
                    Ok(()) => {}
                    Err(sub::SubscriptionState::RejectedEndpoint(why)) => {
                        source_state = State::Denied;
                        errors.push(Error {
                            source: "mesh".into(),
                            code: "rejected_endpoint".into(),
                            message: why,
                        });
                    }
                    Err(sub::SubscriptionState::Oversized(why)) => {
                        source_state = State::Oversized;
                        errors.push(Error {
                            source: "mesh".into(),
                            code: "oversized".into(),
                            message: why,
                        });
                    }
                    Err(
                        sub::SubscriptionState::Missing(why)
                        | sub::SubscriptionState::Unavailable(why),
                    ) => {
                        source_state = State::Unavailable;
                        errors.push(Error {
                            source: "mesh".into(),
                            code: "unavailable".into(),
                            message: why,
                        });
                    }
                    Err(sub::SubscriptionState::Disabled) => {
                        source_state = State::Unavailable;
                        errors.push(Error {
                            source: "mesh".into(),
                            code: "disabled".into(),
                            message: "Mesh disabled by policy".into(),
                        });
                    }
                    Err(_) => {
                        source_state = State::Unavailable;
                    }
                }
            }
            Err(why) => {
                source_state = State::Unavailable;
                errors.push(Error {
                    source: "mesh".into(),
                    code: "unavailable".into(),
                    message: why.into(),
                });
            }
        }
    }

    assemble_mesh_report(report, &tracker, source_state, errors, now)
}

pub fn assemble_mesh_report(
    mut report: Report,
    tracker: &MeshTracker,
    transport_state: State,
    mut errors: Vec<Error>,
    now_ms: u64,
) -> Report {
    let (mut peers, summary) = tracker.peers_json(now_ms);
    let total = summary["total"].as_u64().unwrap_or(0);
    let fresh = summary["reporting"].as_u64().unwrap_or(0);
    let stale = summary["telemetry_stale"].as_u64().unwrap_or(0);
    let malformed = summary["malformed"].as_u64().unwrap_or(0);
    let expired = summary["expired"].as_u64().unwrap_or(0);

    let derived_state = if transport_state != State::Fresh {
        transport_state
    } else if total == 0 || (fresh == 0 && stale == 0) {
        State::Unavailable
    } else if fresh < total || stale > 0 || malformed > 0 || expired > 0 {
        State::Stale
    } else {
        State::Fresh
    };

    report.outcome = if derived_state == State::Fresh && fresh == total && total > 0 {
        "ok".into()
    } else if fresh > 0 || stale > 0 {
        "partial".into()
    } else {
        "unavailable".into()
    };

    if malformed > 0 {
        errors.push(Error {
            source: "mesh".into(),
            code: "malformed_peer".into(),
            message: format!("{malformed} peer summary frame(s) rejected"),
        });
    }

    report.sources.insert(
        "mesh".into(),
        Source {
            state: derived_state,
            observed_ms: (total > 0).then_some(now_ms),
            version: Some("ndu-mesh-1".into()),
            reads: vec!["mesh".into()],
            actions: vec![],
        },
    );

    // Ensure deterministic ordering by opaque peer ID.
    peers.sort_by(|a, b| a["peer"].as_str().cmp(&b["peer"].as_str()));

    report.data = json!({
        "target_namespace": "mesh",
        "read_only": true,
        "protocol_pin": "ndx-au/ndu@09d0941",
        "peers": peers,
        "summary": summary,
    });
    report.errors = errors;
    report
}
