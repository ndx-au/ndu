//! Private producer contract pinned to Resource Cop 0358205.
use super::local::{Endpoint, bind_socket, check_dir, same_user};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs::{self, DirBuilder};
use std::io::{self, BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LIMIT: usize = 16 * 1024;
const IDLE: Duration = Duration::from_secs(30);
const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
const CONNECTION_LIMIT: Duration = Duration::from_secs(120);
const EXPIRY_MS: u64 = 60_000;
const RETIRED_SESSIONS: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    peer: String,
    session: String,
    seq: u64,
    providers: Providers,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Providers {
    #[serde(rename = "resource-cop")]
    resource_cop: Sample,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    // The wire key is mandatory, but a producer can explicitly report null.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    age_ms: Option<u64>,
    pressure: Pressure,
    #[serde(rename = "governor_level")]
    _governor: Governor,
    #[serde(rename = "capacity")]
    _capacity: Capacity,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Pressure {
    BelowAdvisory,
    Advisory,
    Containment,
    Emergency,
    Unknown,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Governor {
    L0Healthy,
    L1Advisory,
    L2Containment,
    L3SurgicalEmergency,
    Unknown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capacity {
    #[serde(rename = "ram")]
    _ram: Headroom,
    #[serde(rename = "disk")]
    _disk: Headroom,
    #[serde(rename = "build_slots")]
    _build_slots: BuildSlots,
    #[serde(rename = "startup_slot")]
    _startup_slot: StartupSlot,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Headroom {
    Ample,
    Moderate,
    Low,
    Critical,
    Unknown,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum BuildSlots {
    Available,
    Constrained,
    Exhausted,
    Unknown,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum StartupSlot {
    Available,
    Busy,
    Unknown,
}

#[derive(Default)]
struct Latest {
    current: Option<(Envelope, Instant)>,
    retired: VecDeque<String>,
}

impl Latest {
    fn ingest(&mut self, line: &[u8], now: Instant) -> bool {
        let Ok(next) = serde_json::from_slice::<Envelope>(line) else {
            return false;
        };
        if next.version != 1 || !uuid(&next.peer) || !uuid(&next.session) {
            return false;
        }
        if self.retired.contains(&next.session)
            || self.current.as_ref().is_some_and(|(previous, _)| {
                previous.session == next.session
                    && (previous.peer != next.peer || previous.seq >= next.seq)
            })
        {
            return false;
        }
        if let Some((previous, _)) = self.current.replace((next, now))
            && self
                .current
                .as_ref()
                .is_some_and(|(next, _)| previous.session != next.session)
        {
            if self.retired.len() == RETIRED_SESSIONS {
                self.retired.pop_front();
            }
            self.retired.push_back(previous.session);
        }
        true
    }

    fn project(&self, now: Instant) -> Option<Value> {
        let (envelope, receipt) = self.current.as_ref()?;
        let sample = &envelope.providers.resource_cop;
        let elapsed = now.saturating_duration_since(*receipt).as_millis();
        let age = u128::from(sample.age_ms?) + elapsed;
        if age > u128::from(EXPIRY_MS) {
            return None;
        }
        let mut view = json!({"age_ms": age as u64});
        let band = match sample.pressure {
            Pressure::BelowAdvisory => "normal",
            Pressure::Advisory => "elevated",
            Pressure::Containment => "high",
            Pressure::Emergency => "critical",
            Pressure::Unknown => return Some(view),
        };
        view["pressure"] = json!(band);
        Some(view)
    }
}

fn uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                matches!(byte, b'0'..=b'9' | b'a'..=b'f')
            }
        })
}

struct Producer {
    stream: BufReader<UnixStream>,
    input: Vec<u8>,
    connected: Instant,
    activity: Instant,
    partial: Option<Instant>,
}

impl Producer {
    fn step(&mut self, now: Instant, latest: &mut Latest) -> bool {
        if now >= self.connected + CONNECTION_LIMIT
            || now >= self.activity + IDLE
            || self
                .partial
                .is_some_and(|start| now >= start + FRAME_TIMEOUT)
        {
            return false;
        }
        let chunk = match self.stream.fill_buf() {
            Ok([]) => return false,
            Ok(chunk) => chunk,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return true,
            Err(_) => return false,
        };
        let newline = chunk.iter().position(|byte| *byte == b'\n');
        let count = newline.unwrap_or(chunk.len());
        if self.input.len() + count > LIMIT {
            return false;
        }
        self.input.extend_from_slice(&chunk[..count]);
        self.stream.consume(count + usize::from(newline.is_some()));
        self.activity = now;
        if newline.is_some() {
            latest.ingest(&self.input, now);
            self.input.clear();
            self.partial = None;
        } else {
            self.partial.get_or_insert(now);
        }
        true
    }
}

pub struct Ingress {
    listener: UnixListener,
    _endpoint: Endpoint,
    producer: Option<Producer>,
    latest: Latest,
}

impl Ingress {
    pub fn bind_default(runtime: &std::path::Path) -> io::Result<Self> {
        let directory = runtime.join("resource-cop");
        match DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error),
        }
        check_dir(&directory)?;
        let (listener, endpoint) = bind_socket(directory.join("mesh-summary.sock"))?;
        Ok(Self::new(listener, endpoint))
    }

    pub fn bind(path: PathBuf) -> io::Result<Self> {
        let invalid_path = || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid Resource Cop ingress path",
            )
        };
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(invalid_path());
        }
        check_dir(path.parent().ok_or_else(invalid_path)?)?;
        // Unlike the instance sockets, the producer path is operator supplied
        // and might belong to another service. Never reclaim an occupied path.
        let listener = UnixListener::bind(&path)?;
        let metadata = fs::symlink_metadata(&path)?;
        let identity = (metadata.dev(), metadata.ino());
        let endpoint = Endpoint { path, identity };
        fs::set_permissions(&endpoint.path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Self::new(listener, endpoint))
    }

    fn new(listener: UnixListener, endpoint: Endpoint) -> Self {
        Self {
            listener,
            _endpoint: endpoint,
            producer: None,
            latest: Latest::default(),
        }
    }

    pub fn poll_fd(&self) -> libc::pollfd {
        let file = match &self.producer {
            Some(producer) => producer.stream.get_ref().as_raw_fd(),
            None => self.listener.as_raw_fd(),
        };
        libc::pollfd {
            fd: file,
            events: libc::POLLIN,
            revents: 0,
        }
    }

    pub fn step(&mut self, now: Instant) {
        if let Some(producer) = &mut self.producer {
            if !producer.step(now, &mut self.latest) {
                self.producer = None;
            }
        } else if let Ok((stream, _)) = self.listener.accept()
            && same_user(&stream)
            && stream.set_nonblocking(true).is_ok()
        {
            self.producer = Some(Producer {
                stream: BufReader::with_capacity(4096, stream),
                input: Vec::with_capacity(LIMIT),
                connected: now,
                activity: now,
                partial: None,
            });
        }
    }

    pub fn project(&self, now: Instant) -> Option<Value> {
        self.latest.project(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(sequence: u64, age: Value, pressure: &str) -> Value {
        json!({
            "version": 1,
            "peer": "11111111-1111-1111-1111-111111111111",
            "session": "22222222-2222-2222-2222-222222222222",
            "seq": sequence,
            "providers": {"resource-cop": {
                "age_ms": age,
                "pressure": pressure,
                "governor_level": "l0_healthy",
                "capacity": {
                    "ram": "ample", "disk": "low", "build_slots": "available",
                    "startup_slot": "busy"
                }
            }}
        })
    }

    #[test]
    fn replay_does_not_refresh_age_and_public_projection_is_allowlisted() {
        let mut latest = Latest::default();
        let now = Instant::now();
        let initial = sample(2, json!(59_998), "below_advisory");
        assert!(latest.ingest(initial.to_string().as_bytes(), now));
        let later = now + Duration::from_millis(2);
        assert!(!latest.ingest(initial.to_string().as_bytes(), later));
        assert!(!latest.ingest(
            sample(1, json!(0), "below_advisory").to_string().as_bytes(),
            later
        ));
        assert_eq!(
            latest.project(later),
            Some(json!({"age_ms": 60_000, "pressure": "normal"}))
        );
        assert_eq!(latest.project(later + Duration::from_millis(1)), None);
        let mut restart = sample(0, json!(2), "advisory");
        restart["session"] = json!("33333333-3333-3333-3333-333333333333");
        assert!(latest.ingest(restart.to_string().as_bytes(), later));
        assert_eq!(
            latest.project(later),
            Some(json!({"age_ms": 2,"pressure":"elevated"}))
        );
        assert!(!latest.ingest(
            sample(3, json!(0), "below_advisory").to_string().as_bytes(),
            later
        ));
        restart["seq"] = json!(1);
        restart["providers"]["resource-cop"]["age_ms"] = Value::Null;
        assert!(latest.ingest(restart.to_string().as_bytes(), later));
        assert_eq!(latest.project(later), None);
    }

    #[test]
    fn pressure_extension_preserves_legacy_decoding_and_unrelated_providers() {
        use ndx_dev_utils::mesh::{decode_summary, valid_pressure_v2_summary};
        let now = Instant::now();
        for (band, visible) in [
            ("below_advisory", "normal"),
            ("advisory", "elevated"),
            ("containment", "high"),
            ("emergency", "critical"),
        ] {
            let mut latest = Latest::default();
            assert!(latest.ingest(sample(1, json!(0), band).to_string().as_bytes(), now));
            let mut frame: Value =
                serde_json::from_str(include_str!("../../../protocol/examples/summary.json"))
                    .unwrap();
            let providers = &mut frame["providers"];
            providers["resource-cop"] = latest.project(now).unwrap();
            assert_eq!(providers["resource-cop"]["pressure"], visible);
            let mut raw = frame.to_string().into_bytes();
            assert!(valid_pressure_v2_summary(&raw));
            assert_eq!(decode_summary(&raw).is_ok(), visible == "normal");
            crate::sampler::legacy_pressure(&mut raw);
            assert!(decode_summary(&raw).is_ok());
            let legacy: Value = serde_json::from_slice(&raw).unwrap();
            assert_eq!(
                legacy["providers"].get("resource-cop").is_some(),
                visible == "normal"
            );
            assert_eq!(
                legacy["providers"]["ops-mon"],
                frame["providers"]["ops-mon"]
            );
            frame["providers"]["resource-cop"]["pressure"] = json!("unbounded");
            assert!(!valid_pressure_v2_summary(frame.to_string().as_bytes()));
        }
    }

    #[test]
    fn rejects_any_unknown_duplicate_incomplete_or_invalid_metadata() {
        let mut latest = Latest::default();
        let now = Instant::now();
        let initial = sample(2, json!(5), "below_advisory").to_string();
        for bad in [
            initial.replace(r#""version":1"#, r#""version":1,"version":1"#),
            initial.replace(r#""version":1"#, r#""version":2"#),
            initial.replace(r#""age_ms":5,"#, ""),
            initial.replace(r#""age_ms":5"#, r#""age_ms":5,"age_ms":5"#),
            initial.replace(r#""age_ms":5"#, r#""age_ms":5,"host":"private""#),
            initial.replace("11111111-1111-1111-1111-111111111111", "not-a-uuid"),
            initial.replace("l0_healthy", "fake"),
            initial.replace("below_advisory", "normal"),
            initial.replace(r#""startup_slot":"busy""#, r#""startup_slot":"ample""#),
            r#"{"command":"stop"}"#.into(),
        ] {
            assert!(!latest.ingest(bad.as_bytes(), now), "accepted {bad}");
            assert!(latest.current.is_none());
        }
    }
}
