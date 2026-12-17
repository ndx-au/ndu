//! A preview is bound to one observed target. Only confirmation consumes it.
use crate::{Error, Report, Request, State, collect, now_ms};
use serde_json::{Value, json};
#[cfg(target_os = "linux")]
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixDatagram},
    },
};

pub const VERBS: &[&str] = &["wake", "cancel"];

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub verb: &'static str,
    pub id: String,
    pub state: String,
    pub consequence: &'static str,
    instance: String,
    operator_binding: Option<u64>,
    min_awake: u64,
    host: String,
    generation: Option<u64>,
    wait_id: Option<String>,
}

pub fn preview(
    report: &Report,
    verb: &str,
    id: &str,
    controls: bool,
) -> Result<Plan, &'static str> {
    if !cfg!(target_os = "linux") {
        return Err("Controls require Linux");
    }
    if !controls
        || report.mode != "live"
        || report.host != "local"
        || report.sources.contains_key("mesh")
        || report.data.get("target_namespace").and_then(Value::as_str) == Some("mesh")
    {
        return Err("Requires local live mode and --controls");
    }
    if report.sources.get("sleepi").map(|s| s.state) != Some(State::Fresh) {
        return Err("Fresh Sleepi status required");
    }
    let row = target(report, id).ok_or("Service absent, stale or ambiguous")?;
    let instance = row["daemon_instance"]
        .as_str()
        .filter(|value| safe_id(value))
        .ok_or("Missing Sleepi instance")?;
    let operator_binding = match row.get("operator_binding") {
        None => None,
        Some(value) if value.as_u64() == Some(1) => Some(1),
        Some(_) => return Err("Unsupported Sleepi operator binding"),
    };
    let state = row["state"].as_str().ok_or("Missing service state")?;
    let (verb, consequence) = match verb {
        "wake" if row["can_wake"] == true => (
            "wake",
            "Request startup through Sleepi. Admission may wait.",
        ),
        "cancel"
            if row["can_cancel"] == true
                && row["generation"].as_u64().is_some_and(|n| n > 0)
                && row["wait_id"].as_str().is_some_and(safe_id) =>
        {
            (
                "cancel",
                "Cancel the capacity wait only. No running service is stopped.",
            )
        }
        "wake" => return Err("Sleepi does not permit wake"),
        "cancel" => return Err("No explicitly cancellable wait"),
        _ => return Err("Unsupported operation"),
    };
    let generation = (verb == "cancel")
        .then(|| row["generation"].as_u64())
        .flatten();
    let wait_id = (verb == "cancel")
        .then(|| row["wait_id"].as_str().map(str::to_owned))
        .flatten();
    Ok(Plan {
        verb,
        id: id.into(),
        state: state.into(),
        consequence,
        instance: instance.into(),
        operator_binding,
        min_awake: row["min_awake_seconds"]
            .as_u64()
            .ok_or("Missing minimum awake interval")?,
        host: report.host.clone(),
        generation,
        wait_id,
    })
}

fn target<'a>(report: &'a Report, id: &str) -> Option<&'a Value> {
    if !safe_id(id) {
        return None;
    }
    let mut rows = report.data["services"]
        .as_array()?
        .iter()
        .filter(|r| r["id"] == id);
    let row = rows.next()?;
    if rows.next().is_some()
        || row["freshness"] != "fresh"
        || now_ms().checked_sub(row["observed_ms"].as_u64()?)? > 30_000
    {
        return None;
    }
    Some(row)
}

// Keep confirmation screens unambiguous, even in ASCII mode.
pub(crate) fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn snapshot() -> Report {
    collect(&Request {
        command: "services".into(),
        ..Request::default()
    })
}

fn finish(mut report: Report, verb: &str, data: Value, outcome: &str, message: &str) -> Report {
    report.command = verb.to_owned();
    report.outcome = outcome.into();
    report.data = data;
    if outcome != "ok" {
        report.errors.push(Error {
            source: "sleepi".into(),
            code: outcome.into(),
            message: message.into(),
        });
    }
    report
}

fn refuse(report: Report, verb: &str, message: &str) -> Report {
    finish(
        report,
        verb,
        json!({"result":"rejected","dispatched":false}),
        "refused",
        message,
    )
}

impl Plan {
    fn data(&self) -> Value {
        let mut data = json!({"verb":self.verb,"id":self.id,"state":self.state,"consequence":self.consequence,
            "host":self.host,"min_awake_seconds":self.min_awake,"result":"preview","dispatched":false});
        if let Some(binding) = self.operator_binding {
            data["operator_binding"] = json!(binding);
        }
        if let Some(generation) = self.generation {
            data["generation"] = json!(generation);
        }
        if let Some(wait_id) = &self.wait_id {
            data["wait_id"] = json!(wait_id);
        }
        data
    }

    #[cfg(not(target_os = "linux"))]
    pub fn confirm(self) -> Report {
        refuse(
            Report::new(&Request::default()),
            self.verb,
            "Controls require Linux",
        )
    }

    #[cfg(target_os = "linux")]
    pub fn confirm(self) -> Report {
        // Use a transient Linux abstract address as a per-user, per-service
        // exclusion guard across CLI and terminal processes. No filesystem
        // entry, listener, message exchange or persistent lock to clean up.
        let mut key = DefaultHasher::new();
        (rustix::process::getuid().as_raw(), &self.id).hash(&mut key);
        let lock = SocketAddr::from_abstract_name(format!("ops-man-{:016x}", key.finish()))
            .and_then(|name| UnixDatagram::bind_addr(&name));
        let Ok(_guard) = lock else {
            return refuse(
                Report::new(&Request::default()),
                self.verb,
                "Operation busy or exclusive access unavailable",
            );
        };
        let before = snapshot();
        if preview(&before, self.verb, &self.id, true).as_ref() != Ok(&self) {
            return refuse(
                before,
                self.verb,
                "Target changed or unavailable. Preview again.",
            );
        }
        // This is the sole write in Ops Man. Never retry, even on timeout.
        let mut args = vec![self.verb, self.id.as_str()];
        let generation = self.generation.map(|n| n.to_string());
        if self.operator_binding.is_some() {
            args.extend(["--daemon-instance", &self.instance]);
            if let (Some(wait), Some(generation)) = (&self.wait_id, &generation) {
                args.extend(["--wait-identity", wait, "--wait-generation", generation]);
            }
        }
        let ack = crate::live::invoke("sleepi", &args);
        let after = snapshot();
        let mut data = self.data();
        data["dispatched"] = json!(true);
        let state = target(&after, &self.id)
            .filter(|row| row["daemon_instance"] == self.instance)
            .and_then(|row| row["state"].as_str());
        data["observed_state"] = json!(state);
        let (outcome, result, message) = match ack {
            Err(State::Denied) => {
                data["dispatched"] = json!(false);
                ("failed", "failed", "Cannot invoke Sleepi")
            }
            // A nonzero exit can also mean the client lost its acknowledgement.
            Err(_) => (
                "indeterminate",
                "unknown",
                "Check status before acting again. No automatic retry.",
            ),
            Ok(_) if self.verb == "cancel" => ("ok", "accepted", ""),
            Ok(_) => match state {
                Some("waiting") => ("ok", "queued", ""),
                Some("starting") => ("ok", "starting", ""),
                Some("ready") => ("ok", "ready", ""),
                Some("failed") => ("failed", "failed", "Sleepi reports a failed startup"),
                _ => ("ok", "accepted", ""),
            },
        };
        data["result"] = json!(result);
        finish(after, self.verb, data, outcome, message)
    }
}

pub fn run(req: &Request) -> Report {
    let initial = Report::new(req);
    if req.mesh
        || !req.hosts.is_empty()
        || req.timeline.file.is_some()
        || req.fixture.is_some()
        || !req.controls
        || initial.mode != "live"
        || initial.host != "local"
    {
        return refuse(
            initial,
            &req.command,
            "Requires local live mode and --controls",
        );
    }
    let Some(id) = req.id.as_deref() else {
        return Report::new(req).invalid("Specify a service with --id");
    };
    let report = snapshot();
    match preview(&report, &req.command, id, req.controls) {
        Err(message) => refuse(report, &req.command, message),
        Ok(plan) if req.confirm => plan.confirm(),
        Ok(plan) => finish(report, &req.command, plan.data(), "ok", ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Source, State};
    use serde_json::json;
    use std::collections::BTreeMap;

    fn waiting(generation: u64, instance: &str, wait_id: &str) -> Report {
        let mut report = Report::new(&Request {
            command: "services".into(),
            controls: true,
            ..Request::default()
        });
        report.sources = BTreeMap::from([(
            "sleepi".into(),
            Source {
                state: State::Fresh,
                observed_ms: Some(crate::now_ms()),
                version: Some("eligibility-v1".into()),
                reads: vec!["services".into()],
                actions: vec!["cancel".into()],
            },
        )]);
        report.data = json!({"services": [{
            "id": "alpha",
            "state": "waiting",
            "can_cancel": true,
            "daemon_instance": instance,
            "min_awake_seconds": 10,
            "freshness": "fresh",
            "observed_ms": crate::now_ms(),
            "generation": generation,
            "wait_id": wait_id,
        }]});
        report
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn fresh_local_service_still_requires_linux_for_controls() {
        assert_eq!(
            preview(&waiting(1, "first", "wait-alpha"), "cancel", "alpha", true),
            Err("Controls require Linux")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn generation_or_identity_change_is_a_different_plan() {
        let first = preview(&waiting(1, "first", "wait-alpha"), "cancel", "alpha", true).unwrap();
        let same = preview(&waiting(1, "first", "wait-alpha"), "cancel", "alpha", true).unwrap();
        assert_eq!(first, same);
        assert_ne!(
            first,
            preview(&waiting(2, "first", "wait-alpha"), "cancel", "alpha", true).unwrap()
        );
        assert_ne!(
            first,
            preview(&waiting(1, "other", "wait-alpha"), "cancel", "alpha", true).unwrap()
        );
        assert_ne!(
            first,
            preview(&waiting(1, "first", "wait-other"), "cancel", "alpha", true).unwrap()
        );
        assert!(
            preview(
                &waiting(1, "first", "wait-alpha"),
                "cancel",
                "missing",
                true
            )
            .is_err()
        );
    }
}
