use super::{Reading, Source, State, valid_id};
use rustix::time::{ClockId, clock_gettime};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) const ARGS: &[&str] = &["status"];

const KNOWN: &[&str] = &[
    "schema",
    "id",
    "state",
    "reason",
    "lifecycle_reason",
    "decision_reason",
    "min_awake_seconds",
    "remaining_min_awake_seconds",
    "observed_ns",
    "freshness",
    "can_wake",
    "daemon_instance",
    "can_cancel",
    "decision",
    "decision_expires_ns",
    "generation",
    "wait_id",
    "pending_wait",
    "operator_binding",
];

#[derive(Deserialize)]
struct PendingWait {
    identity: String,
    generation: u64,
    cancellation_eligible: Option<bool>,
    reason: String,
    expires_ns: u64,
}

#[derive(Deserialize)]
struct Row {
    #[serde(default)]
    schema: Option<Value>,
    id: String,
    state: String,
    reason: String,
    min_awake_seconds: u64,
    remaining_min_awake_seconds: Option<u64>,
    observed_ns: Option<u64>,
    freshness: String,
    can_wake: bool,
    daemon_instance: Option<String>,
    #[serde(default)]
    can_cancel: bool,
    decision: Option<String>,
    decision_expires_ns: Option<u64>,
    #[serde(default)]
    generation: Option<u64>,
    #[serde(default)]
    wait_id: Option<String>,
    #[serde(default)]
    pending_wait: Option<Value>,
}

pub(super) fn parse(value: Value, now: u64) -> Result<Reading, State> {
    let (rows, keep_extra) = if value.is_array() {
        (value.as_array().cloned().unwrap_or_default(), false)
    } else if value.is_object() {
        match value.get("schema_version").and_then(Value::as_u64) {
            Some(1) => {}
            Some(_) => return Err(State::Unsupported),
            None => return Err(State::Malformed),
        }
        (
            value
                .get("services")
                .and_then(Value::as_array)
                .cloned()
                .ok_or(State::Malformed)?,
            true,
        )
    } else {
        return Err(State::Malformed);
    };
    project(rows, keep_extra, now)
}

fn project(rows: Vec<Value>, keep_extra: bool, now: u64) -> Result<Reading, State> {
    let clock = clock_gettime(ClockId::Monotonic);
    let current_ns = clock.tv_sec as u64 * 1_000_000_000 + clock.tv_nsec as u64;
    let mut source = Source::failed(State::Fresh);
    source.reads.push("services".into());
    let mut services = Vec::new();
    let mut ids = BTreeSet::new();
    let mut unsupported_rows = 0usize;
    for value in rows {
        if value
            .get("can_cancel")
            .is_some_and(|flag| !flag.is_boolean())
        {
            return Err(State::Malformed);
        }
        let row: Row = serde_json::from_value(value.clone()).map_err(|_| State::Malformed)?;
        if !valid_id(&row.id)
            || !ids.insert(row.id.clone())
            || !matches!(
                row.state.as_str(),
                "checking"
                    | "asleep"
                    | "starting"
                    | "ready"
                    | "failed"
                    | "stopping"
                    | "unavailable"
                    | "unreachable"
                    | "unsupported"
                    | "waiting"
                    | "awake"
            )
        {
            return Err(State::Malformed);
        }
        let schema_unsupported = row
            .schema
            .as_ref()
            .is_some_and(|v| !v.is_null() && v.as_u64() != Some(1));
        if schema_unsupported || row.state == "unsupported" || row.freshness == "unsupported" {
            unsupported_rows += 1;
            services.push(json!({
                "id": row.id,
                "state": "unsupported",
                "reason": super::reason(&row.reason),
                "ready": null,
                "observed_ms": null,
                "freshness": "unsupported",
                "decision": null,
                "min_awake_seconds": row.min_awake_seconds,
                "remaining_min_awake_seconds": null,
                "daemon_instance": null,
                "can_wake": false,
                "can_cancel": false,
                "cancellation": "unsupported",
            }));
            continue;
        }
        let pending_wait = match &row.pending_wait {
            None | Some(Value::Null) => None,
            Some(pw_val) => {
                let obj = pw_val.as_object().ok_or(State::Malformed)?;
                let elig = obj.get("cancellation_eligible").ok_or(State::Malformed)?;
                if !elig.is_null() && !elig.is_boolean() {
                    return Err(State::Malformed);
                }
                let pw: PendingWait =
                    serde_json::from_value(pw_val.clone()).map_err(|_| State::Malformed)?;
                if pw.identity.is_empty() || pw.generation == 0 {
                    return Err(State::Malformed);
                }
                let _ = &pw.reason;
                Some(pw)
            }
        };
        // Sleepi reports CLOCK_MONOTONIC ns. Compare on the source host before
        // deriving an epoch estimate. Never promote an old sample at collection.
        let (state, observed_ms) = match (row.state.as_str(), row.observed_ns) {
            ("unreachable", _) => (State::Unavailable, None),
            (_, Some(ns)) if ns > current_ns => (State::ClockSkew, None),
            (_, Some(ns)) => {
                let age = (current_ns - ns) / 1_000_000;
                let state = if row.freshness == "live" && age <= 30_000 {
                    State::Fresh
                } else {
                    State::Stale
                };
                (state, now.checked_sub(age))
            }
            _ => return Err(State::Malformed),
        };
        if let Some(ms) = observed_ms {
            source.observed_ms = Some(ms.min(source.observed_ms.unwrap_or(ms)));
        }
        if state == State::ClockSkew || (source.state == State::Fresh && state == State::Stale) {
            source.state = state;
        }
        let decision = row.decision.filter(|item| {
            valid_id(item) && row.decision_expires_ns.is_some_and(|n| n > current_ns)
        });
        let instance = row
            .daemon_instance
            .filter(|item| crate::action::safe_id(item));
        let binding = value.get("operator_binding");
        let supported_binding = binding.is_none_or(|v| v.as_u64() == Some(1));
        let capable = state == State::Fresh
            && instance.is_some()
            && crate::action::safe_id(&row.id)
            && supported_binding;
        let wake = capable
            && row.can_wake
            && matches!(row.state.as_str(), "asleep" | "failed" | "unavailable");
        let (effective_gen, effective_wait_id, cancel) = if let Some(pw) = &pending_wait {
            let wid = crate::action::safe_id(&pw.identity).then_some(pw.identity.as_str());
            let eligible = capable
                && matches!(row.state.as_str(), "starting" | "waiting")
                && pw.cancellation_eligible == Some(true)
                && wid.is_some()
                && pw.expires_ns > current_ns;
            (Some(pw.generation), wid, eligible)
        } else {
            let wid = row
                .wait_id
                .as_deref()
                .filter(|id| crate::action::safe_id(id));
            let expired = row.decision_expires_ns.is_some_and(|n| n <= current_ns);
            // Pinned Sleepi 4ad68a3 has no generation. Do not infer a wait from
            // starting, from prose, or from an eligibility flag that lacks one.
            let eligible = capable
                && row.can_cancel
                && row.state == "waiting"
                && row.generation.is_some_and(|n| n > 0)
                && binding.is_none()
                && wid.is_some()
                && !expired;
            (row.generation, wid, eligible)
        };
        let mut service = json!({
            "id": row.id,
            "state": row.state,
            "reason": super::reason(&row.reason),
            "ready": if row.state == "unreachable" { None } else { Some(row.state == "ready") },
            "observed_ms": observed_ms,
            "freshness": state,
            "decision": decision,
            "min_awake_seconds": row.min_awake_seconds,
            "remaining_min_awake_seconds": row.remaining_min_awake_seconds,
            "daemon_instance": instance,
            "can_wake": wake,
            "can_cancel": cancel,
            "cancellation": if cancel { "supported" } else { "unsupported" },
        });
        if let Some(binding) = binding {
            // Keep an unsupported capability distinct from legacy absence,
            // without passing through arbitrary provider metadata.
            service["operator_binding"] = json!(binding.as_u64());
        }
        if let Some(generation) = effective_gen {
            service["generation"] = json!(generation);
        }
        if let Some(wait_id) = effective_wait_id {
            service["wait_id"] = json!(wait_id);
        }
        if keep_extra && let Some(extra) = value.as_object() {
            for (key, item) in extra {
                if !KNOWN.contains(&key.as_str()) {
                    service[key] = item.clone();
                }
            }
        }
        services.push(service);
    }
    if !services.is_empty() && unsupported_rows == services.len() {
        return Err(State::Unsupported);
    }
    if !services.is_empty() && services.iter().all(|row| row["state"] == "unreachable") {
        source.state = State::Unavailable;
    }
    if source.state == State::Fresh {
        for verb in crate::action::VERBS {
            let flag = format!("can_{verb}");
            if services.iter().any(|row| row[&flag] == true) {
                source.actions.push((*verb).into());
            }
        }
    }
    services.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(Reading {
        diagnostic: (source.state == State::Unavailable).then_some("Sleepi daemon unreachable"),
        source,
        data: json!({"services": services}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monotonic_ns() -> u64 {
        let clock = clock_gettime(ClockId::Monotonic);
        clock.tv_sec as u64 * 1_000_000_000 + clock.tv_nsec as u64
    }

    fn row(extra: Value) -> Value {
        let mut value = json!({
            "id": "alpha",
            "state": "waiting",
            "reason": "waiting for capacity",
            "min_awake_seconds": 10,
            "observed_ns": monotonic_ns(),
            "freshness": "live",
            "can_wake": false,
            "daemon_instance": "first",
            "can_cancel": true,
        });
        if let (Some(base), Some(more)) = (value.as_object_mut(), extra.as_object()) {
            for (key, item) in more {
                base.insert(key.clone(), item.clone());
            }
        }
        value
    }

    #[test]
    fn pinned_array_without_generation_cannot_cancel() {
        let reading = parse(json!([row(json!({}))]), crate::now_ms()).unwrap();
        let service = &reading.data["services"][0];
        assert_eq!(service["can_cancel"], false);
        assert_eq!(service["cancellation"], "unsupported");
        assert!(service.get("generation").is_none());
        let eligible = parse(
            json!([row(json!({"generation": 1, "wait_id": "wait-alpha"}))]),
            crate::now_ms(),
        )
        .unwrap();
        assert_eq!(eligible.data["services"][0]["can_cancel"], true);
        assert_eq!(eligible.data["services"][0]["generation"], 1);
    }

    #[test]
    fn eligibility_document_rejects_bad_permission_and_keeps_additions() {
        assert_eq!(
            parse(json!({"schema_version": 2, "services": []}), 0).unwrap_err(),
            State::Unsupported
        );
        assert_eq!(
            parse(
                json!({"schema_version": 1, "services": [row(json!({"can_cancel": "yes"}))]}),
                0
            )
            .unwrap_err(),
            State::Malformed
        );
        let reading = parse(
            json!({
                "schema_version": 1,
                "services": [row(json!({"permit": true, "can_cancel": false}))]
            }),
            crate::now_ms(),
        )
        .unwrap();
        let service = &reading.data["services"][0];
        assert_eq!(service["permit"], true);
        assert_eq!(service["can_cancel"], false);
        assert!(service["reason"].as_str().unwrap().contains("waiting"));
    }

    #[test]
    fn pending_wait_eligibility_matches_pinned_sleepi_contract() {
        let now = crate::now_ms();
        let future_ns = monotonic_ns() + 60_000_000_000;
        let past_ns = 1;
        let mut eligible_row = row(json!({
            "schema": 1,
            "state": "starting",
            "can_cancel": false,
            "pending_wait": {
                "identity": "b1c2d3e4f5a60718293a4b5c6d7e8f90",
                "generation": 2,
                "cancellation_eligible": true,
                "reason": "Waiting for capacity (slot_full).",
                "expires_ns": future_ns,
            }
        }));
        let reading = parse(json!([eligible_row.clone()]), now).unwrap();
        let svc = &reading.data["services"][0];
        assert_eq!(svc["can_cancel"], true);
        assert_eq!(svc["cancellation"], "supported");
        assert_eq!(svc["generation"], 2);
        assert_eq!(svc["wait_id"], "b1c2d3e4f5a60718293a4b5c6d7e8f90");

        eligible_row["pending_wait"]["cancellation_eligible"] = json!(null);
        let ineligible = parse(json!([eligible_row.clone()]), now).unwrap();
        assert_eq!(ineligible.data["services"][0]["can_cancel"], false);
        assert_eq!(
            ineligible.data["services"][0]["cancellation"],
            "unsupported"
        );

        eligible_row["pending_wait"]["cancellation_eligible"] = json!(true);
        eligible_row["pending_wait"]["expires_ns"] = json!(past_ns);
        let expired = parse(json!([eligible_row.clone()]), now).unwrap();
        assert_eq!(expired.data["services"][0]["can_cancel"], false);

        eligible_row["schema"] = json!(2);
        assert_eq!(
            parse(json!([eligible_row]), now).unwrap_err(),
            State::Unsupported
        );
    }
}
