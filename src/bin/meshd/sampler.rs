use super::ingress::Ingress;
use ndx_dev_utils::mesh::decode_summary;
use serde_json::{json, Map, Value};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const PROVIDERS: [&str; 3] = ["ops-mon", "resource-cop", "sleepi"];
const MAX_FIXTURE_BYTES: u64 = 4096;
const MAX_AGE_MS: u64 = 86_400_000;

type FileVersion = (u64, u64, i64, i64);

#[derive(Default)]
struct Provider {
    observed: Option<(FileVersion, Instant)>,
}

pub struct Sampler {
    fixtures: Option<PathBuf>,
    peer: String,
    session: String,
    interval: Duration,
    next: Option<Instant>,
    sequence: u64,
    providers: [Provider; PROVIDERS.len()],
    pub latest: Option<Snapshot>,
}

pub struct Snapshot {
    sequence: u64,
    frame: Value,
}

impl Snapshot {
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn encode(&self, scope: &[bool; PROVIDERS.len()]) -> Vec<u8> {
        let mut frame = self.frame.clone();
        if let Some(providers) = frame["providers"].as_object_mut() {
            providers.retain(|name, _| {
                PROVIDERS
                    .iter()
                    .zip(scope)
                    .any(|(item, allowed)| name == item && *allowed)
            });
        }
        let mut bytes = frame.to_string().into_bytes();
        bytes.push(b'\n');
        bytes
    }
}

impl Sampler {
    pub fn new(fixtures: Option<PathBuf>, interval: Duration) -> io::Result<Self> {
        Ok(Self {
            fixtures,
            peer: random_id()?,
            session: random_id()?,
            interval,
            next: None,
            sequence: 0,
            providers: Default::default(),
            latest: None,
        })
    }

    pub fn identity(&self) -> (&str, &str) {
        (&self.peer, &self.session)
    }

    pub fn deactivate(&mut self) {
        self.next = None;
        self.latest = None;
    }

    pub fn tick(&mut self, now: Instant, ingress: Option<&Ingress>) {
        if self.next.is_some_and(|next| now < next) {
            return;
        }
        self.next = Some(now + self.interval);
        let mut frame = json!({
            "version": 1, "peer": self.peer, "session": self.session,
            "seq": self.sequence, "providers": {},
        });
        if let Some(directory) = &self.fixtures {
            let mut providers = Map::new();
            for (name, state) in PROVIDERS.iter().zip(&mut self.providers) {
                if *name == "resource-cop" && ingress.is_some() {
                    continue;
                }
                let mut original = directory.join(name);
                original.set_extension("json");
                if let Some((raw, age_delta)) = state.read(original, now) {
                    // Validate the original provider JSON before materializing a serde
                    // Value so duplicate keys and private fields cannot be normalized away.
                    let mut bytes = format!(
                        "{{\"version\":1,\"peer\":\"{}\",\"session\":\"{}\",\"seq\":{},\"providers\":{{\"{name}\":",
                        self.peer, self.session, self.sequence
                    ).into_bytes();
                    bytes.extend_from_slice(&raw);
                    bytes.extend_from_slice(b"}}");
                    if decode_summary(&bytes).is_ok() {
                        if let Ok(mut value) = serde_json::from_slice::<Value>(&raw) {
                            if let Some(age) = value["age_ms"].as_u64() {
                                value["age_ms"] =
                                    json!(age.saturating_add(age_delta).min(MAX_AGE_MS));
                                providers.insert((*name).into(), value);
                            }
                        }
                    }
                }
            }
            frame["providers"] = Value::Object(providers);
        }
        if let Some(value) = ingress.and_then(|ingress| ingress.project(now)) {
            frame["providers"]["resource-cop"] = value;
        }
        self.latest = Some(Snapshot {
            sequence: self.sequence,
            frame,
        });
        self.sequence += 1;
    }
}

impl Provider {
    fn read(&mut self, path: PathBuf, now: Instant) -> Option<(Vec<u8>, u64)> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .ok()?;
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() || metadata.len() > MAX_FIXTURE_BYTES {
            return None;
        }
        let version = (
            metadata.dev(),
            metadata.ino(),
            metadata.mtime(),
            metadata.mtime_nsec(),
        );
        let (_, first) = self
            .observed
            .filter(|(recorded, _)| version == *recorded)
            .unwrap_or((version, now));
        self.observed = Some((version, first));
        let mut raw = Vec::new();
        file.take(MAX_FIXTURE_BYTES + 1)
            .read_to_end(&mut raw)
            .ok()?;
        if raw.len() as u64 > MAX_FIXTURE_BYTES {
            return None;
        }
        Some((
            raw,
            now.saturating_duration_since(first)
                .as_millis()
                .min(u128::from(MAX_AGE_MS)) as u64,
        ))
    }
}

fn random_id() -> io::Result<String> {
    let mut bytes = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex::encode(bytes);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}
