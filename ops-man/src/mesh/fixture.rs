//! Versioned synthetic mesh fixtures pinned to ndx-au/ndu@09d0941.

use super::protocol::{MeshTracker, parse_summary};
use serde_json::json;

pub fn valid_mesh_fixture(name: &str) -> bool {
    matches!(
        name,
        "demo" | "none" | "mesh-8peers" | "mesh-duplicate" | "mesh-outage" | "mesh-p12"
    )
}

pub fn load_tracker(case: &str, now_ms: u64) -> Result<MeshTracker, &'static str> {
    let mut tracker = MeshTracker::default();
    match case {
        "none" => {}
        "demo" => {
            let frames: &[(&str, &[u8], u64)] = &[
                (
                    "floor-01",
                    br#"{"version":1,"peer":"7c2a9cb6-8b39-4e58-a69e-b2cb3648d799","session":"e40a491c-ade4-4410-b2c6-244dd561e208","seq":42,"providers":{"ops-mon":{"age_ms":100,"cpu_percent":18.5,"memory_available_bytes":4294967296},"resource-cop":{"age_ms":200,"pressure":"normal"},"sleepi":{"age_ms":250,"awake":2,"asleep":3}}}"#,
                    now_ms,
                ),
                (
                    "floor-02",
                    br#"{"version":1,"peer":"2a1b3c4d-0002-4e58-a69e-b2cb3648d702","session":"sess-02","seq":17,"providers":{"ops-mon":{"age_ms":120,"cpu_percent":62.0,"memory_available_bytes":2147483648},"resource-cop":{"age_ms":180,"pressure":"elevated"},"sleepi":{"age_ms":300,"awake":1,"asleep":4}}}"#,
                    now_ms,
                ),
                (
                    "floor-03",
                    br#"{"version":1,"peer":"3b2c4d5e-0003-4e58-a69e-b2cb3648d703","session":"sess-03","seq":5,"providers":{"ops-mon":{"age_ms":90},"sleepi":{}}}"#,
                    now_ms,
                ),
            ];
            for (label, raw, ts) in frames {
                if tracker.apply_frame(raw, *ts).is_ok() {
                    let s = parse_summary(raw).unwrap();
                    tracker.set_label(&s.peer, *label);
                }
            }
        }
        "mesh-8peers" => {
            struct PeerSpec<'a>(
                &'a str,
                &'a str,
                &'a str,
                u64,
                f64,
                u64,
                &'a str,
                u64,
                u64,
                u64,
            );
            let specs = &[
                PeerSpec(
                    "node-01",
                    "p-00000001",
                    "s-01",
                    101,
                    12.5,
                    8_589_934_592,
                    "normal",
                    3,
                    1,
                    0,
                ),
                PeerSpec(
                    "node-02",
                    "p-00000002",
                    "s-02",
                    102,
                    24.0,
                    6_442_450_944,
                    "normal",
                    2,
                    2,
                    0,
                ),
                PeerSpec(
                    "node-03",
                    "p-00000003",
                    "s-03",
                    103,
                    45.5,
                    4_294_967_296,
                    "elevated",
                    4,
                    1,
                    0,
                ),
                PeerSpec(
                    "node-04",
                    "p-00000004",
                    "s-04",
                    104,
                    78.0,
                    2_147_483_648,
                    "high",
                    1,
                    5,
                    0,
                ),
                PeerSpec(
                    "node-05",
                    "p-00000005",
                    "s-05",
                    105,
                    19.2,
                    7_516_192_768,
                    "normal",
                    2,
                    3,
                    0,
                ),
                PeerSpec(
                    "node-06",
                    "p-00000006",
                    "s-06",
                    106,
                    33.4,
                    5_368_709_120,
                    "normal",
                    3,
                    2,
                    0,
                ),
                // Peer 7 is stalled (> 15s since last sample)
                PeerSpec(
                    "node-07-stalled",
                    "p-00000007",
                    "s-07",
                    88,
                    51.0,
                    3_221_225_472,
                    "elevated",
                    1,
                    1,
                    20_000,
                ),
            ];
            for PeerSpec(
                label,
                peer,
                session,
                seq,
                cpu,
                mem,
                pressure,
                awake,
                asleep,
                age_offset,
            ) in specs
            {
                let frame = json!({
                    "version": 1,
                    "peer": peer,
                    "session": session,
                    "seq": seq,
                    "providers": {
                        "ops-mon": {"age_ms": 150, "cpu_percent": cpu, "memory_available_bytes": mem},
                        "resource-cop": {"age_ms": 200, "pressure": pressure},
                        "sleepi": {"age_ms": 250, "awake": awake, "asleep": asleep}
                    }
                });
                let bytes = serde_json::to_vec(&frame).unwrap();
                let ts = now_ms.saturating_sub(*age_offset);
                let _ = tracker.apply_frame(&bytes, ts);
                tracker.set_label(peer, *label);
            }
            // Peer 8 is malformed (forbidden raw hostname field rejected before exposure)
            let bad = br#"{"version":1,"peer":"p-00000008","session":"s-08","seq":9,"hostname":"fixture.example","providers":{}}"#;
            if let Err(err) = parse_summary(bad) {
                tracker.record_peer_fault("p-00000008", &err, now_ms);
                tracker.set_label("p-00000008", "node-08-malformed");
            }
        }
        "mesh-duplicate" => {
            // Two peers sharing the same display label "alpha" (also colliding with local service "alpha")
            // and a third peer labeled "local".
            let frames: &[(&str, &[u8])] = &[
                (
                    "alpha",
                    br#"{"version":1,"peer":"dup-peer-0001","session":"s-1","seq":1,"providers":{"ops-mon":{"age_ms":100,"cpu_percent":10.0,"memory_available_bytes":4294967296},"resource-cop":{"age_ms":100,"pressure":"normal"},"sleepi":{"age_ms":100,"awake":1,"asleep":0}}}"#,
                ),
                (
                    "alpha",
                    br#"{"version":1,"peer":"dup-peer-0002","session":"s-2","seq":2,"providers":{"ops-mon":{"age_ms":120,"cpu_percent":55.0,"memory_available_bytes":2147483648},"resource-cop":{"age_ms":120,"pressure":"elevated"},"sleepi":{"age_ms":120,"awake":2,"asleep":1}}}"#,
                ),
                (
                    "local",
                    br#"{"version":1,"peer":"dup-peer-0003","session":"s-3","seq":3,"providers":{"ops-mon":{"age_ms":150,"cpu_percent":5.0,"memory_available_bytes":8589934592},"resource-cop":{"age_ms":150,"pressure":"normal"},"sleepi":{"age_ms":150,"awake":0,"asleep":2}}}"#,
                ),
            ];
            for (label, raw) in frames {
                if tracker.apply_frame(raw, now_ms).is_ok() {
                    let s = parse_summary(raw).unwrap();
                    tracker.set_label(&s.peer, *label);
                }
            }
        }
        "mesh-outage" => {
            let raw = br#"{"version":1,"peer":"outage-peer-01","session":"s-out","seq":1,"providers":{"ops-mon":{"age_ms":100,"cpu_percent":10.0},"resource-cop":{"age_ms":100,"pressure":"high"}}}"#;
            let _ = tracker.apply_frame(raw, now_ms.saturating_sub(70_000));
            tracker.set_label("outage-peer-01", "outage-node");
        }
        "mesh-p12" => {
            // Peer 1: high/critical pressure on a healthy link (must stay healthy: degraded_reason=null)
            let p1_f1 = br#"{"version":1,"peer":"p12-healthy-high","session":"s-p12-1","seq":10,"providers":{"ops-mon":{"age_ms":100,"cpu_percent":91.5,"memory_available_bytes":268435456},"resource-cop":{"age_ms":120,"pressure":"high"},"sleepi":{"age_ms":150,"awake":4,"asleep":1}}}"#;
            let p1_f2 = br#"{"version":1,"peer":"p12-healthy-high","session":"s-p12-1","seq":11,"providers":{"ops-mon":{"age_ms":90,"cpu_percent":93.0,"memory_available_bytes":268435456},"resource-cop":{"age_ms":100,"pressure":"high"},"sleepi":{"age_ms":110,"awake":4,"asleep":1}}}"#;
            let _ = tracker.apply_frame(p1_f1, now_ms.saturating_sub(5_000));
            let _ = tracker.apply_frame(p1_f2, now_ms);
            tracker.set_label("p12-healthy-high", "floor-high-p");
            tracker.set_connection_health("p12-healthy-high", Some("tailnet"), Some(0), None, None);

            // Peer 2: normal pressure on a failing/retrying link (must surface link degradation)
            let p2_f1 = br#"{"version":1,"peer":"p12-failing-norm","session":"s-p12-2","seq":4,"providers":{"ops-mon":{"age_ms":100,"cpu_percent":12.0,"memory_available_bytes":4294967296},"resource-cop":{"age_ms":100,"pressure":"normal"},"sleepi":{"age_ms":100,"awake":1,"asleep":2}}}"#;
            let _ = tracker.apply_frame(p2_f1, now_ms.saturating_sub(20_000));
            tracker.set_label("p12-failing-norm", "floor-failing");
            tracker.set_connection_health(
                "p12-failing-norm",
                Some("lan"),
                Some(4),
                Some(0.05),
                Some("transport_retrying"),
            );

            // Peer 3: expired link (12+ missed intervals) with normal pressure -> provider metrics null, connection health preserved
            let p3_f1 = br#"{"version":1,"peer":"p12-expired-norm","session":"s-p12-3","seq":7,"providers":{"ops-mon":{"age_ms":100,"cpu_percent":15.0,"memory_available_bytes":2147483648},"resource-cop":{"age_ms":100,"pressure":"normal"},"sleepi":{"age_ms":100,"awake":2,"asleep":1}}}"#;
            let _ = tracker.apply_frame(p3_f1, now_ms.saturating_sub(70_000));
            tracker.set_label("p12-expired-norm", "floor-expired");
            tracker.set_connection_health(
                "p12-expired-norm",
                Some("lan"),
                Some(7),
                Some(0.0),
                Some("expired_telemetry"),
            );
        }
        _ => return Err("Unknown mesh fixture"),
    }
    Ok(tracker)
}
