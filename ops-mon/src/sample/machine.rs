//! Versioned machine-readable local samples for meshd adapters.
//! Field names carry units. Missing stays absent and listed under unavailable.
use super::{Observation, Reading};
use crate::profile::Metric;
use serde::Serialize;
use std::time::Duration;

/// Schema version for the ops-mon local sample document.
pub const SCHEMA_VERSION: u32 = 1;

/// Aggregate counters only. Aligns with ndx-au/ndu@09d0941 provider fields
/// (`age_ms`, `cpu_percent`, `memory_available_bytes`) and extends them with
/// the remaining R3 metrics under explicit unit suffixes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MachineSample {
    pub version: u32,
    pub age_ms: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub warming_up: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_available_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_used_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swap_used_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swap_total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_used_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_pressure_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_pressure_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_1m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uptime_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network_rx_bytes_per_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network_tx_bytes_per_sec: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub disabled: Vec<&'static str>,
}

impl MachineSample {
    /// Reject a sample that fabricates a numeric zero for an unavailable field
    /// or emits `cpu_percent` while `warming_up` is true.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != SCHEMA_VERSION {
            return Err("unsupported schema version");
        }
        if self.warming_up && self.cpu_percent.is_some() {
            return Err("cpu_percent must be absent while warming_up");
        }
        for name in &self.unavailable {
            let fabricated = match *name {
                "cpu_percent" => self.cpu_percent == Some(0.),
                "memory_available_bytes" => self.memory_available_bytes == Some(0),
                "memory_used_bytes" => self.memory_used_bytes == Some(0),
                "memory_total_bytes" => self.memory_total_bytes == Some(0),
                "swap_used_bytes" => self.swap_used_bytes == Some(0),
                "swap_total_bytes" => self.swap_total_bytes == Some(0),
                "disk_used_bytes" => self.disk_used_bytes == Some(0),
                "disk_total_bytes" => self.disk_total_bytes == Some(0),
                "io_pressure_percent" => self.io_pressure_percent == Some(0.),
                "memory_pressure_percent" => self.memory_pressure_percent == Some(0.),
                "load_1m" => self.load_1m == Some(0.),
                "uptime_seconds" => self.uptime_seconds == Some(0),
                "network_rx_bytes_per_sec" => self.network_rx_bytes_per_sec == Some(0.),
                "network_tx_bytes_per_sec" => self.network_tx_bytes_per_sec == Some(0.),
                _ => false,
            };
            if fabricated {
                return Err("fabricated zero for unavailable field");
            }
        }
        Ok(())
    }
}

impl Observation {
    /// Project the shared observation into the versioned machine document.
    pub fn machine(&self, now: Duration) -> MachineSample {
        let age_ms = self
            .last
            .as_ref()
            .map(|(_, then)| now.saturating_sub(*then).as_millis() as u64)
            .unwrap_or(0);
        let cpu_reading = self.reading(Metric::Cpu);
        let mut sample = MachineSample {
            version: SCHEMA_VERSION,
            age_ms,
            warming_up: matches!(cpu_reading, Reading::Unknown),
            cpu_percent: None,
            memory_available_bytes: None,
            memory_used_bytes: None,
            memory_total_bytes: None,
            swap_used_bytes: None,
            swap_total_bytes: None,
            disk_used_bytes: None,
            disk_total_bytes: None,
            io_pressure_percent: None,
            memory_pressure_percent: None,
            load_1m: None,
            uptime_seconds: None,
            network_rx_bytes_per_sec: None,
            network_tx_bytes_per_sec: None,
            unavailable: Vec::new(),
            disabled: Vec::new(),
        };
        apply_percent(
            &mut sample.cpu_percent,
            &mut sample.unavailable,
            "cpu_percent",
            self.reading(Metric::Cpu),
        );
        match self.reading(Metric::Memory) {
            Reading::Space(u) => {
                sample.memory_used_bytes = Some(u.used);
                sample.memory_total_bytes = Some(u.total);
                sample.memory_available_bytes = Some(u.total.saturating_sub(u.used));
            }
            Reading::Unavailable | Reading::Unknown => {
                sample.unavailable.push("memory_available_bytes");
                sample.unavailable.push("memory_used_bytes");
                sample.unavailable.push("memory_total_bytes");
            }
            _ => {}
        }
        match self.reading(Metric::Swap) {
            Reading::Space(u) => {
                sample.swap_used_bytes = Some(u.used);
                sample.swap_total_bytes = Some(u.total);
            }
            Reading::Disabled => {
                sample.disabled.push("swap_used_bytes");
                sample.disabled.push("swap_total_bytes");
            }
            Reading::Unavailable | Reading::Unknown => {
                sample.unavailable.push("swap_used_bytes");
                sample.unavailable.push("swap_total_bytes");
            }
            _ => {}
        }
        match self.reading(Metric::Disk) {
            Reading::Space(u) => {
                sample.disk_used_bytes = Some(u.used);
                sample.disk_total_bytes = Some(u.total);
            }
            Reading::Unavailable | Reading::Unknown => {
                sample.unavailable.push("disk_used_bytes");
                sample.unavailable.push("disk_total_bytes");
            }
            _ => {}
        }
        apply_percent(
            &mut sample.io_pressure_percent,
            &mut sample.unavailable,
            "io_pressure_percent",
            self.reading(Metric::IoPressure),
        );
        apply_percent(
            &mut sample.memory_pressure_percent,
            &mut sample.unavailable,
            "memory_pressure_percent",
            self.reading(Metric::MemoryPressure),
        );
        match self.reading(Metric::Load) {
            Reading::Load(v) => sample.load_1m = Some(v),
            Reading::Unavailable | Reading::Unknown => sample.unavailable.push("load_1m"),
            _ => {}
        }
        match self.reading(Metric::Uptime) {
            Reading::Uptime(v) => sample.uptime_seconds = Some(v),
            Reading::Unavailable | Reading::Unknown => sample.unavailable.push("uptime_seconds"),
            _ => {}
        }
        apply_rate(
            &mut sample.network_rx_bytes_per_sec,
            &mut sample.unavailable,
            "network_rx_bytes_per_sec",
            self.reading(Metric::NetworkRx),
        );
        apply_rate(
            &mut sample.network_tx_bytes_per_sec,
            &mut sample.unavailable,
            "network_tx_bytes_per_sec",
            self.reading(Metric::NetworkTx),
        );
        sample
    }
}

fn apply_percent(
    slot: &mut Option<f64>,
    unavailable: &mut Vec<&'static str>,
    name: &'static str,
    reading: Reading,
) {
    match reading {
        Reading::Percent(v) => *slot = Some(v),
        Reading::Unavailable | Reading::Unknown => unavailable.push(name),
        _ => {}
    }
}

fn apply_rate(
    slot: &mut Option<f64>,
    unavailable: &mut Vec<&'static str>,
    name: &'static str,
    reading: Reading,
) {
    match reading {
        Reading::Rate(v) => *slot = Some(v),
        Reading::Unavailable | Reading::Unknown => unavailable.push(name),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;
    use crate::sample::{Raw, Usage};

    fn host() -> crate::profile::Host {
        Profile::parse(crate::LOCAL).unwrap().hosts.remove(0)
    }

    fn fixture() -> Raw<'static> {
        Raw {
            stat: "cpu 100 10 5 30 20 0 0 0 10 1",
            meminfo: "MemTotal: 100 kB\nMemFree: 1 kB\nMemAvailable: 25 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
            io_pressure: "",
            memory_pressure: "",
            loadavg: "1.23 4.00 9.00",
            uptime: "300.02 700",
            net_dev: "",
            boot_id: "boot-a",
            disk: None,
        }
    }

    #[test]
    fn machine_sample_marks_unavailable_without_zeros() {
        let mut obs = Observation::default();
        let host = host();
        obs.record(fixture().parse(&host), Duration::from_secs(1));
        let sample = obs.machine(Duration::from_secs(2));
        assert_eq!(sample.version, SCHEMA_VERSION);
        assert_eq!(sample.age_ms, 1000);
        assert!(sample.warming_up);
        assert_eq!(sample.cpu_percent, None);
        assert!(sample.unavailable.contains(&"cpu_percent"));
        assert_eq!(sample.memory_available_bytes, Some(25 * 1024));
        assert_eq!(sample.memory_used_bytes, Some(75 * 1024));
        assert_eq!(sample.memory_total_bytes, Some(100 * 1024));
        assert!(sample.disabled.iter().any(|f| f.starts_with("swap_")));
        assert!(sample.unavailable.contains(&"disk_used_bytes"));
        assert!(sample.unavailable.contains(&"io_pressure_percent"));
        assert!(sample.unavailable.contains(&"network_rx_bytes_per_sec"));
        assert_eq!(sample.load_1m, Some(1.23));
        assert_eq!(sample.uptime_seconds, Some(300));
        sample.validate().unwrap();

        // Known-bad: fabricating a zero for an unavailable field must fail validation.
        let mut bad = sample.clone();
        bad.cpu_percent = Some(0.);
        assert_eq!(
            bad.validate(),
            Err("cpu_percent must be absent while warming_up")
        );

        let mut bad_unavailable = sample.clone();
        bad_unavailable.warming_up = false;
        bad_unavailable.cpu_percent = Some(0.);
        assert_eq!(
            bad_unavailable.validate(),
            Err("fabricated zero for unavailable field")
        );

        // Known-bad: silent root mount substitution is rejected by disk() itself.
        assert!(crate::sample::disk("/missing-ops-mon-mount-xyz").is_none());
    }

    #[test]
    fn machine_sample_reports_rates_after_delta() {
        let mut obs = Observation::default();
        let host = host();
        let first = Raw {
            net_dev: "a: 100 0 0 0 0 0 0 0 50",
            disk: Some(Usage { used: 5, total: 10 }),
            io_pressure: "some avg10=2.25 avg60=2.9",
            ..fixture()
        };
        let second = Raw {
            stat: "cpu 110 15 10 80 40 2 3 5 20 4",
            uptime: "302.02 702",
            net_dev: "a: 1124 0 0 0 0 0 0 0 50",
            disk: Some(Usage { used: 5, total: 10 }),
            io_pressure: "some avg10=2.25 avg60=2.9",
            ..fixture()
        };
        obs.record(first.parse(&host), Duration::from_secs(0));
        obs.record(second.parse(&host), Duration::from_secs(2));
        let sample = obs.machine(Duration::from_secs(2));
        assert!(!sample.warming_up);
        assert_eq!(sample.cpu_percent, Some(30.));
        assert_eq!(sample.network_rx_bytes_per_sec, Some(512.));
        assert_eq!(sample.disk_used_bytes, Some(5));
        assert_eq!(sample.io_pressure_percent, Some(2.25));
        assert!(!sample.unavailable.contains(&"cpu_percent"));
        sample.validate().unwrap();
    }

    #[test]
    fn pinned_ndu_summary_fixture_names_ops_mon_fields() {
        for text in [
            include_str!("../../fixtures/ndu-09d0941/summary.json"),
            include_str!("../../fixtures/ndu-1a5dc00/summary.json"),
        ] {
            let value: serde_json::Value = serde_json::from_str(text).unwrap();
            let ops = &value["providers"]["ops-mon"];
            assert!(ops.get("age_ms").is_some());
            assert!(ops.get("cpu_percent").is_some());
            assert!(ops.get("memory_available_bytes").is_some());
        }
    }

    #[test]
    fn darwin_machine_sample_marks_warming_up_and_unavailable_without_zeros() {
        let mut obs = Observation::default();
        let mem = Some(Usage {
            used: 4 * 1024,
            total: 16 * 1024,
        });
        let s1 = crate::sample::from_darwin_counters(
            1700000000,
            120.0,
            [100, 20, 80, 0],
            mem,
            None,
            None,
            Some(1.5),
        );
        obs.record(Ok(s1), Duration::from_secs(0));
        let first = obs.machine(Duration::from_secs(0));
        assert!(first.warming_up);
        assert_eq!(first.cpu_percent, None);
        for field in [
            "cpu_percent",
            "io_pressure_percent",
            "memory_pressure_percent",
            "network_rx_bytes_per_sec",
            "network_tx_bytes_per_sec",
            "disk_used_bytes",
            "swap_used_bytes",
        ] {
            assert!(
                first.unavailable.contains(&field),
                "missing {field} in {:?}",
                first.unavailable
            );
        }
        assert_eq!(first.io_pressure_percent, None);
        assert_eq!(first.memory_pressure_percent, None);
        assert_eq!(first.network_rx_bytes_per_sec, None);
        assert_eq!(first.network_tx_bytes_per_sec, None);
        first.validate().unwrap();

        // Known-bad: fabricating 0.0 for macOS unavailable PSI must fail validation.
        let mut bad_psi = first.clone();
        bad_psi.io_pressure_percent = Some(0.0);
        assert_eq!(
            bad_psi.validate(),
            Err("fabricated zero for unavailable field")
        );

        let s2 = crate::sample::from_darwin_counters(
            1700000000,
            122.0,
            [125, 25, 130, 0],
            mem,
            None,
            Some(Usage {
                used: 50,
                total: 100,
            }),
            Some(1.6),
        );
        obs.record(Ok(s2), Duration::from_secs(2));
        let second = obs.machine(Duration::from_secs(2));
        assert!(!second.warming_up);
        assert_eq!(second.cpu_percent, Some(37.5));
        assert!(!second.unavailable.contains(&"cpu_percent"));
        assert!(second.unavailable.contains(&"io_pressure_percent"));
        assert!(second.unavailable.contains(&"memory_pressure_percent"));
        assert!(second.unavailable.contains(&"network_rx_bytes_per_sec"));
        assert!(second.unavailable.contains(&"network_tx_bytes_per_sec"));
        second.validate().unwrap();
    }
}
