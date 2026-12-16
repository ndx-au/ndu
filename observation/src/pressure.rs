use serde_json::{Value, json};
use std::fs;

// PSI "some" is percentage of time at least one task was stalled.
fn cpu_psi() -> Option<f64> {
    fs::read_to_string("/proc/pressure/cpu")
        .ok()?
        .lines()
        .find(|s| s.starts_with("some "))?
        .split_whitespace()
        .find_map(|s| s.strip_prefix("avg10=")?.parse().ok())
}

fn thermal() -> Option<f64> {
    fs::read_dir("/sys/class/thermal")
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| {
            fs::read_to_string(e.path().join("temp"))
                .ok()?
                .trim()
                .parse::<i64>()
                .ok()
        })
        .filter(|v| (-50000..=200000).contains(v))
        .max()
        .map(|v| v as f64 / 1000.)
}

pub(super) fn observe(data: &mut Value, alarms: &mut Vec<Value>, gaps: &mut Vec<Value>) {
    if let Some(hosts) = data.get_mut("hosts").and_then(Value::as_array_mut) {
        for host in hosts {
            let id = host["id"].clone();
            let age = host["sampled_at_unix_ms"]
                .as_u64()
                .and_then(|v| super::now().checked_sub(v));
            if host["freshness"] != "fresh"
                || age.is_none_or(|v| v >= 10000)
                || !host["sample"].is_object()
            {
                let reason = if host["freshness"] == "stale" || age.is_some_and(|v| v >= 10000) {
                    "stale"
                } else {
                    "unavailable"
                };
                gaps.push(json!({"source":"ops-mon","host":id,"reason":reason,"age_ms":age,"outcome":host["outcome"]}));
                host["freshness"] = json!(reason);
                host["sample"] = Value::Null;
                continue;
            }
            let source = host["source"].as_str().unwrap_or("unknown").to_owned();
            if !matches!(source.as_str(), "local" | "ssh") {
                gaps.push(json!({"source":"ops-mon","host":id,"reason":"unknown_provenance"}));
            }
            sample(&mut host["sample"], id, &source, alarms, gaps);
        }
    } else if data.is_object() {
        sample(data, json!("local"), "local", alarms, gaps)
    }
}
fn sample(
    value: &mut Value,
    id: Value,
    source: &str,
    alarms: &mut Vec<Value>,
    gaps: &mut Vec<Value>,
) {
    if source == "local" {
        value["cpu_pressure_percent"] = json!(cpu_psi());
        value["thermal_zone_max_c"] = json!(thermal());
    }
    if let Some(reading) = value.as_object_mut() {
        reading.retain(|k, _| {
            !matches!(
                k.as_str(),
                "version"
                    | "uptime_seconds"
                    | "disk_total_bytes"
                    | "disk_used_bytes"
                    | "memory_used_bytes"
            )
        });
    }
    let mut states = json!({});
    for key in [
        "cpu_pressure_percent",
        "memory_pressure_percent",
        "io_pressure_percent",
        "thermal_zone_max_c",
        "cpu_percent",
        "load_1m",
    ] {
        let Some(n) = value[key]
            .as_f64()
            .filter(|n| !key.ends_with("_pressure_percent") || (0.0..=100.0).contains(n))
        else {
            states[key] = json!("unavailable");
            value[key] = Value::Null;
            gaps.push(json!({"source":"ops-mon","host":id,"metric":key,"reason":"unavailable"}));
            continue;
        };
        states[key] = json!(if n == 0. { "live_zero" } else { "live" });
        if key.ends_with("_pressure_percent") && n >= 10. {
            alarms.push(json!({"source":source,"host":id,"metric":key,"value":n,"threshold":10,"relationship":"observed_overlap","recommendation":"Inspect workloads before reducing build parallelism"}));
        }
    }
    value["states"] = states;
}

/// Share the metric names across hosts. A fresh zero retains its exact value.
/// Failed and stale hosts remain addressable, with no current sample.
pub(super) fn compact(data: &mut Value, gaps: &mut Vec<Value>) {
    let Some(hosts) = data.get_mut("hosts").and_then(Value::as_array_mut) else {
        return;
    };
    const COLUMNS: [&str; 12] = [
        "cpu_percent",
        "load_1m",
        "cpu_pressure_percent",
        "memory_pressure_percent",
        "io_pressure_percent",
        "thermal_zone_max_c",
        "memory_available_bytes",
        "memory_total_bytes",
        "swap_used_bytes",
        "swap_total_bytes",
        "network_rx_bytes_per_sec",
        "network_tx_bytes_per_sec",
    ];
    let mut missing = std::collections::BTreeMap::<String, Vec<Value>>::new();
    gaps.retain(|gap| {
        if gap["source"] == "ops-mon"
            && gap["reason"] == "unavailable"
            && let Some(metric) = gap["metric"].as_str()
        {
            missing
                .entry(metric.into())
                .or_default()
                .push(gap["host"].clone());
            return false;
        }
        true
    });
    for (metric, hosts) in missing {
        gaps.push(json!({"source":"ops-mon","metric":metric,"hosts":hosts,"reason":"unavailable"}))
    }
    for host in hosts {
        if host["sample"].is_object() {
            let values = COLUMNS.map(|key| host["sample"][key].clone());
            host["sample"] = json!(values);
        }
        if let Some(fields) = host.as_object_mut() {
            if fields.get("label") == fields.get("id") {
                fields.remove("label");
            }
            if fields.get("ssh_alias") == fields.get("id") {
                fields.remove("ssh_alias");
            }
            if fields.get("outcome").is_some_and(|v| v == "ok") {
                fields.remove("outcome");
            }
        }
    }
    data["columns"] = json!(COLUMNS);
    data["states"] = json!({"zero":"live_zero","null":"unavailable"});
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_pressure_never_triggers_recovery() {
        let mut d = json!({"hosts":[{"id":"old","freshness":"fresh","sampled_at_unix_ms":1,"sample":{"memory_pressure_percent":90}},{"id":"current","freshness":"fresh","sampled_at_unix_ms":crate::now(),"sample":{"memory_pressure_percent":0,"io_pressure_percent":11}}]});
        let (mut alarms, mut gaps) = (vec![], vec![]);
        observe(&mut d, &mut alarms, &mut gaps);
        assert_eq!(alarms.len(), 1);
        assert_eq!(alarms[0]["host"], "current");
        assert_eq!(alarms[0]["source"], "unknown");
        assert_eq!(gaps[0]["reason"], "stale");
        assert_eq!(
            d["hosts"][1]["sample"]["states"]["memory_pressure_percent"],
            "live_zero"
        );
        assert!(d["hosts"][1]["sample"]["cpu_pressure_percent"].is_null());
    }
}
