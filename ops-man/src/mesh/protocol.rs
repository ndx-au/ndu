//! Strict parser, validator, and monotonic tracker for NDU Mesh v1 summaries.
//! Pinned to ndx-au/ndu@09d0941 (protocol/README.md, protocol/examples/summary.json).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const PROTOCOL_VERSION: u64 = 1;
pub const MAX_FRAME_BYTES: usize = 16 * 1024;
pub const SAMPLE_INTERVAL_MS: u64 = 5_000;
pub const STALE_AFTER_MS: u64 = SAMPLE_INTERVAL_MS * 3;
pub const EXPIRE_AFTER_MS: u64 = SAMPLE_INTERVAL_MS * 12;
const MAX_ID_LEN: usize = 128;

const FORBIDDEN_RAW_FIELDS: &[&str] = &[
    "hostname",
    "host",
    "ip",
    "addr",
    "address",
    "addresses",
    "process",
    "processes",
    "proc",
    "argv",
    "cmdline",
    "token",
    "tokens",
    "secret",
    "path",
    "paths",
    "journal",
    "journals",
    "service",
    "services",
    "raw",
    "logs",
    "log",
    "env",
    "environment",
    "url",
    "redirect",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pressure {
    Low,
    Normal,
    Elevated,
    High,
    Critical,
}

impl Pressure {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::Elevated => "elevated",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Fresh,
    Stale,
    Expired,
    Malformed,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct OpsMonSummary {
    pub age_ms: Option<u64>,
    pub cpu_percent: Option<f64>,
    pub memory_available_bytes: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ResourceCopSummary {
    pub age_ms: Option<u64>,
    pub pressure: Option<Pressure>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SleepiSummary {
    pub age_ms: Option<u64>,
    pub awake: Option<u64>,
    pub asleep: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ProvidersSummary {
    pub ops_mon: Option<OpsMonSummary>,
    pub resource_cop: Option<ResourceCopSummary>,
    pub sleepi: Option<SleepiSummary>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MeshSummary {
    pub version: u64,
    pub peer: String,
    pub session: String,
    pub seq: u64,
    pub providers: ProvidersSummary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshError {
    Oversized,
    InvalidUtf8,
    Malformed(String),
    UnsupportedVersion(u64),
    UnknownField(String),
    ForbiddenRawField(String),
    InvalidUnit(String),
}

impl MeshError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Oversized => "oversized",
            Self::InvalidUtf8 => "malformed",
            Self::Malformed(_) => "malformed",
            Self::UnsupportedVersion(_) => "unsupported",
            Self::UnknownField(_) | Self::ForbiddenRawField(_) => "unknown_field",
            Self::InvalidUnit(_) => "invalid_unit",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Oversized => format!("Mesh summary exceeds {MAX_FRAME_BYTES} byte ceiling"),
            Self::InvalidUtf8 => "Mesh summary is not valid UTF-8".into(),
            Self::Malformed(why) => format!("Malformed mesh summary: {why}"),
            Self::UnsupportedVersion(v) => format!("Unsupported mesh summary major version: {v}"),
            Self::UnknownField(k) => format!("Rejected unknown mesh field: {k}"),
            Self::ForbiddenRawField(k) => format!("Rejected forbidden raw-data field: {k}"),
            Self::InvalidUnit(why) => format!("Invalid mesh unit or value: {why}"),
        }
    }
}

fn valid_opaque_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_LEN
        && !s
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
}

fn reject_unknown_keys(
    map: &serde_json::Map<String, Value>,
    allowed: &[&str],
) -> Result<(), MeshError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            if FORBIDDEN_RAW_FIELDS.contains(&key.to_ascii_lowercase().as_str()) {
                return Err(MeshError::ForbiddenRawField(key.clone()));
            }
            return Err(MeshError::UnknownField(key.clone()));
        }
    }
    Ok(())
}

fn opt_u64(map: &serde_json::Map<String, Value>, key: &str) -> Result<Option<u64>, MeshError> {
    let Some(val) = map.get(key) else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }
    val.as_u64()
        .map(Some)
        .ok_or_else(|| MeshError::InvalidUnit(format!("{key} must be a non-negative integer")))
}

fn parse_ops_mon(val: &Value) -> Result<OpsMonSummary, MeshError> {
    let map = val
        .as_object()
        .ok_or_else(|| MeshError::Malformed("ops-mon must be an object".into()))?;
    reject_unknown_keys(map, &["age_ms", "cpu_percent", "memory_available_bytes"])?;
    let age_ms = opt_u64(map, "age_ms")?;
    let cpu_percent = match map.get("cpu_percent") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let pct = v.as_f64().ok_or_else(|| {
                MeshError::InvalidUnit("cpu_percent must be a finite number".into())
            })?;
            if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
                return Err(MeshError::InvalidUnit(
                    "cpu_percent must be finite and within 0..=100".into(),
                ));
            }
            Some(pct)
        }
    };
    let memory_available_bytes = opt_u64(map, "memory_available_bytes")?;
    Ok(OpsMonSummary {
        age_ms,
        cpu_percent,
        memory_available_bytes,
    })
}

fn parse_resource_cop(val: &Value) -> Result<ResourceCopSummary, MeshError> {
    let map = val
        .as_object()
        .ok_or_else(|| MeshError::Malformed("resource-cop must be an object".into()))?;
    reject_unknown_keys(map, &["age_ms", "pressure"])?;
    let age_ms = opt_u64(map, "age_ms")?;
    let pressure = match map.get("pressure") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => match s.as_str() {
            "low" => Some(Pressure::Low),
            "normal" => Some(Pressure::Normal),
            "elevated" => Some(Pressure::Elevated),
            "high" => Some(Pressure::High),
            "critical" => Some(Pressure::Critical),
            _ => {
                return Err(MeshError::InvalidUnit(format!(
                    "unknown pressure level: {s}"
                )));
            }
        },
        Some(_) => return Err(MeshError::InvalidUnit("pressure must be a string".into())),
    };
    Ok(ResourceCopSummary { age_ms, pressure })
}

fn parse_sleepi(val: &Value) -> Result<SleepiSummary, MeshError> {
    let map = val
        .as_object()
        .ok_or_else(|| MeshError::Malformed("sleepi must be an object".into()))?;
    reject_unknown_keys(map, &["age_ms", "awake", "asleep"])?;
    Ok(SleepiSummary {
        age_ms: opt_u64(map, "age_ms")?,
        awake: opt_u64(map, "awake")?,
        asleep: opt_u64(map, "asleep")?,
    })
}

/// Parse and strictly validate a raw UTF-8 JSON mesh summary frame.
/// Missing optional counters remain `None` (never defaulted to `0`).
pub fn parse_summary(bytes: &[u8]) -> Result<MeshSummary, MeshError> {
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(MeshError::Oversized);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MeshError::InvalidUtf8)?;
    let root: Value =
        serde_json::from_str(text).map_err(|e| MeshError::Malformed(e.to_string()))?;
    let map = root
        .as_object()
        .ok_or_else(|| MeshError::Malformed("summary frame must be a JSON object".into()))?;

    reject_unknown_keys(map, &["version", "peer", "session", "seq", "providers"])?;

    let version = map
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| MeshError::Malformed("missing or invalid integer version".into()))?;
    if version != PROTOCOL_VERSION {
        return Err(MeshError::UnsupportedVersion(version));
    }

    let peer = map
        .get("peer")
        .and_then(Value::as_str)
        .filter(|s| valid_opaque_id(s))
        .ok_or_else(|| MeshError::Malformed("missing or invalid peer id".into()))?
        .to_string();

    let session = map
        .get("session")
        .and_then(Value::as_str)
        .filter(|s| valid_opaque_id(s))
        .ok_or_else(|| MeshError::Malformed("missing or invalid session id".into()))?
        .to_string();

    let seq = map
        .get("seq")
        .and_then(Value::as_u64)
        .ok_or_else(|| MeshError::Malformed("missing or invalid seq".into()))?;

    let prov_map = map
        .get("providers")
        .and_then(Value::as_object)
        .ok_or_else(|| MeshError::Malformed("missing or invalid providers object".into()))?;
    reject_unknown_keys(prov_map, &["ops-mon", "resource-cop", "sleepi"])?;

    let providers = ProvidersSummary {
        ops_mon: prov_map.get("ops-mon").map(parse_ops_mon).transpose()?,
        resource_cop: prov_map
            .get("resource-cop")
            .map(parse_resource_cop)
            .transpose()?,
        sleepi: prov_map.get("sleepi").map(parse_sleepi).transpose()?,
    };

    Ok(MeshSummary {
        version,
        peer,
        session,
        seq,
        providers,
    })
}

#[derive(Clone, Debug)]
pub struct TrackedPeer {
    pub summary: Option<MeshSummary>,
    pub label: Option<String>,
    pub received_ms: u64,
    pub last_valid_ms: Option<u64>,
    pub first_valid_ms: Option<u64>,
    pub valid_frames: u64,
    pub transport: Option<String>,
    pub retries: Option<u64>,
    pub rate_override: Option<f64>,
    pub degraded_reason_override: Option<String>,
    pub last_error: Option<String>,
    pub seen_sessions: BTreeMap<String, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    Accepted,
    SessionReset,
    DiscardedDuplicateOrStaleSeq,
    Rejected,
}

/// Tracks per-peer monotonic `(session, seq)` ordering and local monotonic freshness.
#[derive(Clone, Debug, Default)]
pub struct MeshTracker {
    peers: BTreeMap<String, TrackedPeer>,
}

impl MeshTracker {
    pub fn apply_frame(&mut self, bytes: &[u8], now_ms: u64) -> Result<ApplyOutcome, MeshError> {
        let summary = parse_summary(bytes)?;
        let peer_id = summary.peer.clone();
        match self.peers.get_mut(&peer_id) {
            Some(existing) => {
                if let Some(&max_seq) = existing.seen_sessions.get(&summary.session)
                    && summary.seq <= max_seq
                {
                    return Ok(ApplyOutcome::DiscardedDuplicateOrStaleSeq);
                }
                if existing.seen_sessions.len() >= 32
                    && !existing.seen_sessions.contains_key(&summary.session)
                    && let Some(oldest) = existing.seen_sessions.keys().next().cloned()
                {
                    existing.seen_sessions.remove(&oldest);
                }
                existing
                    .seen_sessions
                    .insert(summary.session.clone(), summary.seq);

                let outcome = match &existing.summary {
                    Some(prev) if prev.session != summary.session => {
                        existing.first_valid_ms = Some(now_ms);
                        existing.valid_frames = 1;
                        ApplyOutcome::SessionReset
                    }
                    _ => {
                        if existing.first_valid_ms.is_none() {
                            existing.first_valid_ms = Some(now_ms);
                        }
                        existing.valid_frames = existing.valid_frames.saturating_add(1);
                        ApplyOutcome::Accepted
                    }
                };
                existing.summary = Some(summary);
                existing.received_ms = now_ms;
                existing.last_valid_ms = Some(now_ms);
                existing.last_error = None;
                existing.degraded_reason_override = None;
                if existing.transport.is_none() {
                    existing.transport = Some("local_ipc".into());
                }
                if existing.retries.is_none() {
                    existing.retries = Some(0);
                }
                Ok(outcome)
            }
            None => {
                let mut seen_sessions = BTreeMap::new();
                seen_sessions.insert(summary.session.clone(), summary.seq);
                self.peers.insert(
                    peer_id,
                    TrackedPeer {
                        summary: Some(summary),
                        label: None,
                        received_ms: now_ms,
                        last_valid_ms: Some(now_ms),
                        first_valid_ms: Some(now_ms),
                        valid_frames: 1,
                        transport: Some("local_ipc".into()),
                        retries: Some(0),
                        rate_override: None,
                        degraded_reason_override: None,
                        last_error: None,
                        seen_sessions,
                    },
                );
                Ok(ApplyOutcome::Accepted)
            }
        }
    }

    /// Record a rejected/malformed frame for a synthetic or transport-identified peer slot
    /// without exposing any unvalidated payload fields.
    pub fn record_peer_fault(&mut self, peer_slot: &str, err: &MeshError, now_ms: u64) {
        self.peers
            .entry(peer_slot.to_string())
            .and_modify(|p| {
                p.last_error = Some(err.message());
                p.received_ms = now_ms;
            })
            .or_insert(TrackedPeer {
                summary: None,
                label: None,
                received_ms: now_ms,
                last_valid_ms: None,
                first_valid_ms: None,
                valid_frames: 0,
                transport: Some("local_ipc".into()),
                retries: Some(0),
                rate_override: None,
                degraded_reason_override: Some("malformed_frame".into()),
                last_error: Some(err.message()),
                seen_sessions: BTreeMap::new(),
            });
    }

    pub fn set_label(&mut self, peer_id: &str, label: impl Into<String>) {
        if let Some(peer) = self.peers.get_mut(peer_id) {
            peer.label = Some(label.into());
        }
    }

    pub fn set_connection_health(
        &mut self,
        peer_id: &str,
        transport: Option<&str>,
        retries: Option<u64>,
        rate: Option<f64>,
        degraded_reason: Option<&str>,
    ) {
        if let Some(peer) = self.peers.get_mut(peer_id) {
            peer.transport = transport.map(str::to_string);
            peer.retries = retries;
            peer.rate_override = rate;
            peer.degraded_reason_override = degraded_reason.map(str::to_string);
        }
    }

    pub fn set_transport_status(
        &mut self,
        transport: &str,
        retries: u64,
        degraded_reason: Option<&str>,
    ) {
        for peer in self.peers.values_mut() {
            peer.transport = Some(transport.to_string());
            peer.retries = Some(retries);
            if let Some(reason) = degraded_reason {
                peer.degraded_reason_override = Some(reason.to_string());
            } else if peer.summary.is_some() {
                peer.degraded_reason_override = None;
            }
        }
    }

    pub fn freshness_at(received_ms: u64, now_ms: u64) -> Freshness {
        let elapsed = now_ms.saturating_sub(received_ms);
        if elapsed >= EXPIRE_AFTER_MS {
            Freshness::Expired
        } else if elapsed >= STALE_AFTER_MS {
            Freshness::Stale
        } else {
            Freshness::Fresh
        }
    }

    pub fn peers_json(&self, now_ms: u64) -> (Vec<Value>, Value) {
        let mut rows = Vec::with_capacity(self.peers.len());
        let (mut fresh, mut stale, mut expired, mut malformed, mut unavailable) =
            (0usize, 0usize, 0usize, 0usize, 0usize);

        for (peer_id, tracked) in &self.peers {
            let elapsed = now_ms.saturating_sub(tracked.received_ms);
            let last_valid_age = tracked.last_valid_ms.map(|ts| now_ms.saturating_sub(ts));
            let computed_rate = tracked.rate_override.or_else(|| {
                let first = tracked.first_valid_ms?;
                let last = tracked.last_valid_ms?;
                if tracked.valid_frames >= 2 && last > first {
                    let hz = (tracked.valid_frames - 1) as f64 / ((last - first) as f64 / 1000.0);
                    Some((hz * 100.0).round() / 100.0)
                } else {
                    None
                }
            });
            if let Some(err) = &tracked.last_error
                && tracked.summary.is_none()
            {
                malformed += 1;
                rows.push(json!({
                    "id": format!("mesh:{peer_id}"),
                    "peer": peer_id,
                    "label": tracked.label.as_deref().unwrap_or(peer_id),
                    "namespace": "mesh",
                    "session": null,
                    "seq": null,
                    "freshness": "malformed",
                    "age_ms": elapsed,
                    "transport": tracked.transport,
                    "last_valid_age": last_valid_age,
                    "retries": tracked.retries,
                    "rate": computed_rate,
                    "degraded_reason": tracked.degraded_reason_override.as_deref().unwrap_or("malformed_frame"),
                    "pressure": null,
                    "availability": "unavailable",
                    "providers": {
                        "ops-mon": {"availability": "unavailable", "age_ms": null, "cpu_percent": null, "memory_available_bytes": null},
                        "resource-cop": {"availability": "unavailable", "age_ms": null, "pressure": null},
                        "sleepi": {"availability": "unavailable", "age_ms": null, "awake": null, "asleep": null}
                    },
                    "error": err,
                }));
                continue;
            }

            let Some(summary) = &tracked.summary else {
                unavailable += 1;
                continue;
            };

            let peer_freshness = Self::freshness_at(tracked.received_ms, now_ms);
            match peer_freshness {
                Freshness::Fresh => fresh += 1,
                Freshness::Stale => stale += 1,
                Freshness::Expired => expired += 1,
                Freshness::Malformed => malformed += 1,
                Freshness::Unavailable => unavailable += 1,
            }

            let provider_state = |age_ms: Option<u64>| -> &'static str {
                match peer_freshness {
                    Freshness::Expired => "expired",
                    Freshness::Stale => "stale",
                    Freshness::Fresh => match age_ms {
                        None => "unknown",
                        Some(a) if a >= EXPIRE_AFTER_MS => "expired",
                        Some(a) if a >= STALE_AFTER_MS => "stale",
                        Some(_) => "fresh",
                    },
                    Freshness::Malformed => "malformed",
                    Freshness::Unavailable => "unavailable",
                }
            };

            let expired = peer_freshness == Freshness::Expired;
            let ops_mon = match (&summary.providers.ops_mon, expired) {
                (Some(_), true) => json!({
                    "availability": "expired",
                    "age_ms": null,
                    "cpu_percent": null,
                    "memory_available_bytes": null,
                }),
                (Some(om), false) => json!({
                    "availability": provider_state(om.age_ms),
                    "age_ms": om.age_ms,
                    "cpu_percent": om.cpu_percent,
                    "memory_available_bytes": om.memory_available_bytes,
                }),
                (None, _) => json!({
                    "availability": "unavailable",
                    "age_ms": null,
                    "cpu_percent": null,
                    "memory_available_bytes": null,
                }),
            };

            let resource_cop = match (&summary.providers.resource_cop, expired) {
                (Some(_), true) => json!({
                    "availability": "expired",
                    "age_ms": null,
                    "pressure": null,
                }),
                (Some(rc), false) => json!({
                    "availability": provider_state(rc.age_ms),
                    "age_ms": rc.age_ms,
                    "pressure": rc.pressure.map(Pressure::as_str),
                }),
                (None, _) => json!({
                    "availability": "unavailable",
                    "age_ms": null,
                    "pressure": null,
                }),
            };

            let sleepi = match (&summary.providers.sleepi, expired) {
                (Some(_), true) => json!({
                    "availability": "expired",
                    "age_ms": null,
                    "awake": null,
                    "asleep": null,
                }),
                (Some(sl), false) => json!({
                    "availability": provider_state(sl.age_ms),
                    "age_ms": sl.age_ms,
                    "awake": sl.awake,
                    "asleep": sl.asleep,
                }),
                (None, _) => json!({
                    "availability": "unavailable",
                    "age_ms": null,
                    "awake": null,
                    "asleep": null,
                }),
            };

            let any_provider = summary.providers.ops_mon.is_some()
                || summary.providers.resource_cop.is_some()
                || summary.providers.sleepi.is_some();
            let availability = match (peer_freshness, any_provider) {
                (Freshness::Expired, _) => "expired",
                (_, false) => "unavailable",
                (Freshness::Stale, true) => "degraded",
                (Freshness::Fresh, true) => "available",
                _ => "unavailable",
            };

            let pressure = if expired {
                None
            } else {
                summary
                    .providers
                    .resource_cop
                    .as_ref()
                    .and_then(|r| r.pressure)
                    .map(Pressure::as_str)
            };

            // Link/connection health is strictly independent of host/provider resource pressure.
            let degraded_reason = if let Some(reason) = &tracked.degraded_reason_override {
                Some(reason.as_str())
            } else {
                match peer_freshness {
                    Freshness::Expired => Some("expired_telemetry"),
                    Freshness::Stale => Some("stale_telemetry"),
                    Freshness::Malformed => Some("malformed_frame"),
                    Freshness::Unavailable => Some("transport_unavailable"),
                    Freshness::Fresh => None,
                }
            };

            rows.push(json!({
                "id": format!("mesh:{}", summary.peer),
                "peer": summary.peer,
                "label": tracked.label.as_deref().unwrap_or(&summary.peer),
                "namespace": "mesh",
                "session": summary.session,
                "seq": summary.seq,
                "freshness": peer_freshness,
                "age_ms": elapsed,
                "transport": tracked.transport,
                "last_valid_age": last_valid_age,
                "retries": tracked.retries,
                "rate": computed_rate,
                "degraded_reason": degraded_reason,
                "pressure": pressure,
                "availability": availability,
                "providers": {
                    "ops-mon": ops_mon,
                    "resource-cop": resource_cop,
                    "sleepi": sleepi,
                },
                "error": tracked.last_error,
            }));
        }

        let summary = json!({
            "total": rows.len(),
            "fresh": fresh,
            "stale": stale,
            "expired": expired,
            "malformed": malformed,
            "unavailable": unavailable,
        });
        (rows, summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE_09D0941: &[u8] = br#"{
      "version": 1,
      "peer": "7c2a9cb6-8b39-4e58-a69e-b2cb3648d799",
      "session": "e40a491c-ade4-4410-b2c6-244dd561e208",
      "seq": 42,
      "providers": {
        "ops-mon": {"age_ms": 100, "cpu_percent": 18.5, "memory_available_bytes": 4294967296},
        "resource-cop": {"age_ms": 200, "pressure": "normal"},
        "sleepi": {"age_ms": 250, "awake": 2, "asleep": 3}
      }
    }"#;

    #[test]
    fn parses_09d0941_example_and_keeps_missing_unknown() {
        let parsed = parse_summary(EXAMPLE_09D0941).unwrap();
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.seq, 42);
        assert_eq!(
            parsed.providers.ops_mon.as_ref().unwrap().cpu_percent,
            Some(18.5)
        );
        assert_eq!(
            parsed.providers.resource_cop.as_ref().unwrap().pressure,
            Some(Pressure::Normal)
        );
        assert_eq!(parsed.providers.sleepi.as_ref().unwrap().awake, Some(2));

        let partial = br#"{
          "version": 1,
          "peer": "peer-a",
          "session": "sess-1",
          "seq": 1,
          "providers": {
            "ops-mon": {"age_ms": 100},
            "sleepi": {}
          }
        }"#;
        let mut tracker = MeshTracker::default();
        assert_eq!(
            tracker.apply_frame(partial, 10_000).unwrap(),
            ApplyOutcome::Accepted
        );
        let (rows, _) = tracker.peers_json(10_000);
        assert!(rows[0]["providers"]["ops-mon"]["cpu_percent"].is_null());
        assert!(rows[0]["providers"]["ops-mon"]["memory_available_bytes"].is_null());
        assert!(rows[0]["providers"]["sleepi"]["awake"].is_null());
        assert!(rows[0]["providers"]["sleepi"]["asleep"].is_null());
        assert_eq!(
            rows[0]["providers"]["resource-cop"]["availability"],
            "unavailable"
        );
        assert!(rows[0]["pressure"].is_null());
    }

    #[test]
    fn rejects_oversized_unknown_raw_version_and_nonfinite() {
        let oversized = vec![b' '; MAX_FRAME_BYTES + 1];
        assert_eq!(parse_summary(&oversized), Err(MeshError::Oversized));

        let unknown = br#"{"version":1,"peer":"p","session":"s","seq":1,"providers":{},"extra":1}"#;
        assert!(matches!(
            parse_summary(unknown),
            Err(MeshError::UnknownField(_))
        ));

        let raw_host =
            br#"{"version":1,"peer":"p","session":"s","seq":1,"providers":{},"hostname":"fixture.example"}"#;
        assert!(matches!(
            parse_summary(raw_host),
            Err(MeshError::ForbiddenRawField(_))
        ));

        let major2 = br#"{"version":2,"peer":"p","session":"s","seq":1,"providers":{}}"#;
        assert_eq!(parse_summary(major2), Err(MeshError::UnsupportedVersion(2)));

        let nan_json = br#"{"version":1,"peer":"p","session":"s","seq":1,"providers":{"ops-mon":{"cpu_percent":NaN}}}"#;
        assert!(matches!(
            parse_summary(nan_json),
            Err(MeshError::Malformed(_))
        ));

        let bad_cpu = br#"{"version":1,"peer":"p","session":"s","seq":1,"providers":{"ops-mon":{"cpu_percent":150.0}}}"#;
        assert!(matches!(
            parse_summary(bad_cpu),
            Err(MeshError::InvalidUnit(_))
        ));

        let bad_pressure = br#"{"version":1,"peer":"p","session":"s","seq":1,"providers":{"resource-cop":{"pressure":"panic"}}}"#;
        assert!(matches!(
            parse_summary(bad_pressure),
            Err(MeshError::InvalidUnit(_))
        ));
    }

    #[test]
    fn monotonic_seq_session_reset_and_expiry() {
        let mut tracker = MeshTracker::default();
        let f1 = br#"{"version":1,"peer":"p1","session":"s1","seq":10,"providers":{"sleepi":{"age_ms":50,"awake":1}}}"#;
        let f_dup = br#"{"version":1,"peer":"p1","session":"s1","seq":10,"providers":{"sleepi":{"age_ms":50,"awake":9}}}"#;
        let f_old = br#"{"version":1,"peer":"p1","session":"s1","seq":9,"providers":{"sleepi":{"age_ms":50,"awake":9}}}"#;
        let f2 = br#"{"version":1,"peer":"p1","session":"s1","seq":11,"providers":{"sleepi":{"age_ms":50,"awake":2}}}"#;
        let f_new_sess = br#"{"version":1,"peer":"p1","session":"s2","seq":1,"providers":{"sleepi":{"age_ms":50,"awake":3}}}"#;

        assert_eq!(
            tracker.apply_frame(f1, 100_000).unwrap(),
            ApplyOutcome::Accepted
        );
        assert_eq!(
            tracker.apply_frame(f_dup, 101_000).unwrap(),
            ApplyOutcome::DiscardedDuplicateOrStaleSeq
        );
        assert_eq!(
            tracker.apply_frame(f_old, 101_000).unwrap(),
            ApplyOutcome::DiscardedDuplicateOrStaleSeq
        );
        assert_eq!(
            tracker.peers_json(101_000).0[0]["providers"]["sleepi"]["awake"],
            1
        );

        assert_eq!(
            tracker.apply_frame(f2, 102_000).unwrap(),
            ApplyOutcome::Accepted
        );
        assert_eq!(
            tracker.peers_json(102_000).0[0]["providers"]["sleepi"]["awake"],
            2
        );

        assert_eq!(
            tracker.apply_frame(f_new_sess, 103_000).unwrap(),
            ApplyOutcome::SessionReset
        );
        assert_eq!(
            tracker.peers_json(103_000).0[0]["providers"]["sleepi"]["awake"],
            3
        );
        assert_eq!(tracker.peers_json(103_000).0[0]["freshness"], "fresh");
        assert_eq!(
            tracker.peers_json(103_000 + STALE_AFTER_MS).0[0]["freshness"],
            "stale"
        );
        assert_eq!(
            tracker.peers_json(103_000 + EXPIRE_AFTER_MS).0[0]["freshness"],
            "expired"
        );
    }

    #[test]
    fn connection_health_pressure_independence_expiry_and_replay_isolation() {
        let mut tracker = MeshTracker::default();
        let high_f1 = br#"{"version":1,"peer":"p-high","session":"s1","seq":1,"providers":{"ops-mon":{"age_ms":50,"cpu_percent":95.0,"memory_available_bytes":1024},"resource-cop":{"age_ms":50,"pressure":"critical"},"sleepi":{"age_ms":50,"awake":2,"asleep":0}}}"#;
        let high_f2 = br#"{"version":1,"peer":"p-high","session":"s1","seq":2,"providers":{"ops-mon":{"age_ms":50,"cpu_percent":96.0,"memory_available_bytes":1024},"resource-cop":{"age_ms":50,"pressure":"critical"},"sleepi":{"age_ms":50,"awake":2,"asleep":0}}}"#;
        assert_eq!(
            tracker.apply_frame(high_f1, 100_000).unwrap(),
            ApplyOutcome::Accepted
        );
        assert_eq!(
            tracker.apply_frame(high_f2, 105_000).unwrap(),
            ApplyOutcome::Accepted
        );
        let (rows, _) = tracker.peers_json(105_000);
        assert_eq!(rows[0]["pressure"], "critical");
        assert_eq!(rows[0]["availability"], "available");
        assert_eq!(rows[0]["transport"], "local_ipc");
        assert_eq!(rows[0]["last_valid_age"], 0);
        assert_eq!(rows[0]["retries"], 0);
        assert_eq!(rows[0]["rate"], 0.2);
        assert!(rows[0]["degraded_reason"].is_null());

        // After expiry (12 missed intervals), provider metrics become null while connection health is preserved.
        let expired_now = 105_000 + EXPIRE_AFTER_MS;
        let (exp_rows, _) = tracker.peers_json(expired_now);
        assert_eq!(exp_rows[0]["freshness"], "expired");
        assert_eq!(exp_rows[0]["availability"], "expired");
        assert!(exp_rows[0]["pressure"].is_null());
        assert!(exp_rows[0]["providers"]["ops-mon"]["cpu_percent"].is_null());
        assert!(exp_rows[0]["providers"]["ops-mon"]["memory_available_bytes"].is_null());
        assert!(exp_rows[0]["providers"]["resource-cop"]["pressure"].is_null());
        assert!(exp_rows[0]["providers"]["sleepi"]["awake"].is_null());
        assert_eq!(exp_rows[0]["transport"], "local_ipc");
        assert_eq!(exp_rows[0]["last_valid_age"], EXPIRE_AFTER_MS);
        assert_eq!(exp_rows[0]["retries"], 0);
        assert_eq!(exp_rows[0]["rate"], 0.2);
        assert_eq!(exp_rows[0]["degraded_reason"], "expired_telemetry");

        // Replaying a stale/duplicate seq frame must NEVER recover an expired peer.
        assert_eq!(
            tracker.apply_frame(high_f2, expired_now + 1_000).unwrap(),
            ApplyOutcome::DiscardedDuplicateOrStaleSeq
        );
        let (after_replay, _) = tracker.peers_json(expired_now + 1_000);
        assert_eq!(after_replay[0]["freshness"], "expired");
        assert!(after_replay[0]["pressure"].is_null());
    }
}
