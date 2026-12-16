use super::*;
use crate::profile::{
    Metric::{Cpu, Disk, IoPressure, Memory, MemoryPressure, NetworkRx, NetworkTx, Swap},
    Profile,
};
use Reading::*;
use Status::*;
use std::fs;

fn host() -> Host {
    Profile::parse(crate::LOCAL).unwrap().hosts.remove(0)
}

fn fixture() -> Raw<'static> {
    Raw {
        stat: "cpu 100 10 5 30 20 0 0 0 10 1",
        meminfo: "MemTotal: 100 kB\nMemFree: 1 kB\nMemAvailable: 25 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
        io_pressure: "some avg10=2.25 avg60=2.9\nfull avg10=0.50",
        memory_pressure: "some avg10=0.00",
        loadavg: "1.23 4.00 9.00",
        uptime: "300.02 700",
        net_dev: "lo: 300 0 0 0 0 0 0 0 500\na: 100 0 0 0 0 0 0 0 50\nb: 700 0 0 0 0 0 0 0 0",
        boot_id: "boot-a",
        disk: Some(Usage { used: 5, total: 10 }),
    }
}

fn next() -> Raw<'static> {
    Raw {
        stat: "cpu 110 15 10 80 40 2 3 5 20 4",
        uptime: "302.02 702",
        net_dev: "lo: 999 0 0 0 0 0 0 0 999\na: 1124 0 0 0 0 0 0 0 50\nb: 1724 0 0 0 0 0 0 0 4096",
        ..fixture()
    }
}

fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn kernel_counters() {
    let mut obs = Observation::default();
    let host = host();
    obs.record(fixture().parse(&host), seconds(0));
    assert_eq!(obs.reading(Cpu), Unknown);
    assert_eq!(obs.reading(NetworkRx), Unknown);
    assert_eq!(
        obs.reading(Memory),
        Space(Usage {
            used: 75 * 1024,
            total: 100 * 1024
        })
    );
    assert_eq!(obs.reading(Swap), Disabled);
    assert_eq!(obs.reading(Disk), Space(Usage { used: 5, total: 10 }));
    assert_eq!(obs.reading(IoPressure), Percent(2.25));
    assert_eq!(obs.reading(MemoryPressure), Percent(0.));
    assert_eq!(obs.reading(Metric::Load), Load(1.23));
    assert_eq!(obs.reading(Metric::Uptime), Uptime(300));
    obs.record(next().parse(&host), seconds(2));
    assert_eq!(obs.reading(Cpu), Percent(30.));
    assert_eq!(obs.reading(NetworkRx), Rate(1024.));
    assert_eq!(obs.reading(NetworkTx), Rate(2048.));
    obs.record(next().parse(&host), seconds(4));
    assert_eq!(obs.reading(Cpu), Unknown);
    assert_eq!(obs.reading(NetworkRx), Rate(0.));
}

#[test]
fn resets_and_disappearing_devices() {
    let mut obs = Observation::default();
    let mut host = host();
    for changed in [
        Raw {
            boot_id: "boot-b",
            ..next()
        },
        Raw {
            uptime: "1",
            ..next()
        },
        Raw {
            uptime: "304",
            ..fixture()
        },
    ] {
        obs.record(next().parse(&host), seconds(1));
        obs.record(changed.parse(&host), seconds(2));
        assert_eq!(obs.reading(Cpu), Unknown);
        assert_eq!(obs.reading(NetworkRx), Unknown);
    }
    obs.record(fixture().parse(&host), seconds(3));
    let new_set = Raw {
        net_dev: "a: 1200 0 0 0 0 0 0 0 900",
        ..next()
    };
    obs.record(new_set.parse(&host), seconds(4));
    assert_eq!(obs.reading(NetworkRx), Unknown);
    host.interface = Some("a".into());
    obs.record(fixture().parse(&host), seconds(5));
    obs.record(next().parse(&host), seconds(7));
    assert_eq!(obs.reading(NetworkRx), Rate(512.));
    assert_eq!(obs.reading(NetworkTx), Rate(0.));
    host.interface = Some("missing".into());
    let missing = Raw {
        meminfo: "",
        io_pressure: "",
        ..next()
    };
    obs.record(missing.parse(&host), seconds(9));
    for m in [NetworkRx, NetworkTx, IoPressure, Memory, Swap] {
        assert_eq!(obs.reading(m), Unavailable);
    }
}

#[test]
fn failure_age_and_recovery() {
    let mut obs = Observation::default();
    let failed = || Err(io::Error::other("offline"));
    assert_eq!(obs.status(seconds(0), 10), (Waiting, None));
    obs.record(failed(), seconds(0));
    assert_eq!(obs.status(seconds(0), 10), (Offline, None));
    obs.record(fixture().parse(&host()), seconds(1));
    assert_eq!(obs.status(seconds(1), 10), (Recovered, Some(0)));
    obs.record(next().parse(&host()), seconds(3));
    assert_eq!(obs.status(seconds(4), 10), (Fresh, Some(1)));
    obs.record(failed(), seconds(6));
    assert_eq!(obs.status(seconds(12), 10), (Failed, Some(9)));
    assert_eq!(obs.status(seconds(13), 10), (Stale, Some(10)));
    assert_eq!(obs.reading(Cpu), Percent(30.));
    obs.record(next().parse(&host()), seconds(14));
    assert_eq!(obs.status(seconds(14), 10), (Recovered, Some(0)));
}

#[test]
fn exact_mount() {
    let mut host = host();
    assert!(disk(&host.mount).is_some());
    host.mount = "/missing-ops-mon-mount".into();
    assert!(disk(&host.mount).is_none());
    // An existing path inside a filesystem is also not a mount.
    let dir = std::env::temp_dir().join(format!("ops-mon-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    host.mount = dir.to_string_lossy().into_owned();
    let result = disk(&host.mount);
    fs::remove_dir(dir).unwrap();
    assert!(result.is_none());
}

#[test]
fn per_host_telemetry_tracks_bytes_age_and_retries() {
    let mut obs = Observation::default();
    assert_eq!(obs.age_ms(seconds(5)), None);
    let s1 = fixture().parse(&host()).unwrap();
    obs.record_with_bytes(Ok((s1, 412)), 412, seconds(2));
    assert_eq!(obs.age_ms(seconds(5)), Some(3000));
    assert_eq!(
        obs.telemetry(),
        HostTelemetry {
            bytes_delivered: 412,
            bytes_attempted: 412,
            last_sample_bytes: Some(412),
            retry_count: 0,
            consecutive_failures: 0,
            poll_count: 1,
            success_count: 1,
        }
    );
    obs.record_with_bytes(Err(io::Error::other("timeout")), 128, seconds(7));
    assert_eq!(obs.age_ms(seconds(7)), Some(5000));
    assert_eq!(
        obs.telemetry(),
        HostTelemetry {
            bytes_delivered: 412,
            bytes_attempted: 540,
            last_sample_bytes: Some(412),
            retry_count: 1,
            consecutive_failures: 1,
            poll_count: 2,
            success_count: 1,
        }
    );
    let s2 = next().parse(&host()).unwrap();
    obs.record_with_bytes(Ok((s2, 398)), 398, seconds(10));
    assert_eq!(obs.age_ms(seconds(11)), Some(1000));
    assert_eq!(
        obs.telemetry(),
        HostTelemetry {
            bytes_delivered: 810,
            bytes_attempted: 938,
            last_sample_bytes: Some(398),
            retry_count: 1,
            consecutive_failures: 0,
            poll_count: 3,
            success_count: 2,
        }
    );
}

#[test]
fn darwin_counters_warmup_and_reset() {
    let mut obs = Observation::default();
    let mem = Some(Usage {
        used: 8 * 1024,
        total: 16 * 1024,
    });
    let swap = Some(Usage { used: 0, total: 0 });
    obs.record(
        Ok(from_darwin_counters(
            1700000000,
            60.0,
            [100, 50, 250, 0],
            mem,
            swap,
            None,
            Some(0.75),
        )),
        seconds(0),
    );
    assert_eq!(obs.reading(Cpu), Unknown);
    assert_eq!(obs.reading(IoPressure), Unavailable);
    assert_eq!(obs.reading(MemoryPressure), Unavailable);
    assert_eq!(obs.reading(NetworkRx), Unavailable);
    assert_eq!(obs.reading(NetworkTx), Unavailable);
    assert_eq!(obs.reading(Disk), Unavailable);
    assert_eq!(obs.reading(Swap), Disabled);

    obs.record(
        Ok(from_darwin_counters(
            1700000000,
            62.0,
            [130, 60, 310, 0],
            mem,
            swap,
            Some(Usage {
                used: 20,
                total: 100,
            }),
            Some(0.80),
        )),
        seconds(2),
    );
    assert_eq!(obs.reading(Cpu), Percent(40.0));
    assert_eq!(
        obs.reading(Disk),
        Space(Usage {
            used: 20,
            total: 100
        })
    );
    assert_eq!(obs.reading(IoPressure), Unavailable);
    assert_eq!(obs.reading(MemoryPressure), Unavailable);

    // Reboot / boot_sec change returns to warming_up (Unknown), never negative or fabricated zero.
    obs.record(
        Ok(from_darwin_counters(
            1700000999,
            3.0,
            [10, 5, 85, 0],
            mem,
            swap,
            None,
            Some(0.10),
        )),
        seconds(4),
    );
    assert_eq!(obs.reading(Cpu), Unknown);
    assert!(obs.machine(seconds(4)).warming_up);
}
