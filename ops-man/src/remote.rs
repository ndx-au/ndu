//! One SSH process, one fixed read, one bounded v1 response. The alias comes
//! from the operator. Filters and service identifiers never cross a shell.
use crate::{Error, READS, Report, Request, Source, State, live, timeline};
use serde_json::{Value, json};
use std::time::Duration;

pub const MAX_HOSTS: usize = 8;

pub fn valid(alias: &str) -> bool {
    alias != "local"
        && alias.len() <= 63
        && alias
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn permitted(req: &Request) -> bool {
    !req.controls
        && !req.confirm
        && req.samples.is_none()
        && req.fixture.is_none()
        && req.timeline.file.is_none()
        && req.timeline.replay.is_none()
        && !req.timeline.export
        && !req.hosts.is_empty()
        && req.hosts.len() <= MAX_HOSTS
        && req.hosts.iter().all(|alias| valid(alias))
        && (req.command == "tui" || (req.hosts.len() == 1 && READS.contains(&req.command.as_str())))
}

pub(crate) fn read(req: &Request) -> Report {
    if !permitted(req) || !READS.contains(&req.command.as_str()) {
        return Report::new(req).invalid("Requires a single read-only SSH target");
    }
    let host = &req.hosts[0];
    match request(req, host) {
        Ok(report) => report,
        Err(state) => {
            let mut report = Report::new(req);
            report.outcome = "unavailable".into();
            report.sources.insert("ssh".into(), Source::failed(state));
            report.errors.push(Error {
                source: "ssh".into(),
                code: serde_json::to_value(state)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .into(),
                message: format!(
                    "{host} SSH read {state:?}. Check alias, access and remote Ops Man v1."
                ),
            });
            report
        }
    }
}

fn request(req: &Request, host: &str) -> Result<Report, State> {
    let (status, bytes) = live::run(
        "ssh",
        &[
            "-T",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oUpdateHostKeys=no",
            "-oClearAllForwardings=yes",
            "-oForwardAgent=no",
            "-oForwardX11=no",
            "-oControlMaster=no",
            "-oControlPath=none",
            "-oPermitLocalCommand=no",
            "-oConnectTimeout=3",
            "-oConnectionAttempts=1",
            "--",
            host,
            "ops-man",
            &req.command,
            "--json",
        ],
        Duration::from_secs(5),
    )?;
    let code = status.code().ok_or(State::Unavailable)?;
    if !matches!(code, 0 | 3 | 4) {
        return Err(State::Unavailable);
    }
    let raw: Value = serde_json::from_slice(&bytes).map_err(|_| State::Malformed)?;
    if raw["schema_version"].as_u64().is_some_and(|v| v != 1) {
        return Err(State::Unsupported);
    }
    let mut report: Report = serde_json::from_value(raw).map_err(|_| State::Malformed)?;
    if report.command != req.command
        || report.host != "local"
        || report.mode != "live"
        || i32::from(report.exit_code()) != code
        || !report.data.is_object()
        || report.data.get("resources").is_some_and(|v| !v.is_object())
        || report.sources.is_empty()
        || report.data.get("refresh_pending").is_some()
    {
        return Err(State::Malformed);
    }
    // A read can never delegate actions. Discard remote action advertisements
    // even when the remote console is allowed to offer them to a local user.
    report.host = host.into();
    for source in report.sources.values_mut() {
        source.actions.clear();
    }
    report.data["clock_uncertain"] = json!(true);
    if matches!(req.command.as_str(), "capabilities" | "doctor") {
        report.data["read_only"] = json!(true);
        report.data["action_commands"] = json!([]);
        report.data["controls"] = json!("Remote reads only");
    }
    for key in ["services", "workloads", "events"] {
        let Some(value) = report.data.get_mut(key) else {
            continue;
        };
        let rows = value.as_array_mut().ok_or(State::Malformed)?;
        for row in rows.iter_mut() {
            if row["id"]
                .as_str()
                .is_none_or(|id| id.is_empty() || id.chars().any(char::is_control))
            {
                return Err(State::Malformed);
            }
            row["host"] = json!(host);
            if key == "services" {
                row["can_wake"] = json!(false);
                row["can_cancel"] = json!(false);
            }
            if key == "events" {
                row["clock_uncertain"] = json!(true);
            }
        }
        if req.command == key
            && let Some(id) = &req.id
        {
            rows.retain(|r| r["id"] == *id);
        }
    }
    timeline::select(&mut report, req);
    Ok(report)
}
