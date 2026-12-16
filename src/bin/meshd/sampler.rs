use super::ingress::Ingress;
use ndx_dev_utils::mesh::decode_summary;
use serde_json::{Map, Value, json};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[path = "live.rs"]
mod live;

pub const PROVIDERS: [&str; 3] = ["ops-mon", "resource-cop", "sleepi"];
const MAX_FIXTURE_BYTES: u64 = 4096;
const MAX_AGE_MS: u64 = 86_400_000;
const STALE_AGE_MS: u64 = 15_000;
const EXPIRED_AGE_MS: u64 = 60_000;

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
    live: live::Live,
    awaiting_live: bool,
    last: Option<Snapshot>,
    pub latest: Option<Snapshot>,
}

pub struct Snapshot {
    sequence: u64,
    observed: Instant,
    cpu_warmup: Option<u64>,
    frame: Value,
}

impl Snapshot {
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn encode(&self, scope: &[bool; PROVIDERS.len()]) -> Vec<u8> {
        encode_frame(&self.frame, scope)
    }
}

pub fn encode_frame(frame: &Value, scope: &[bool; PROVIDERS.len()]) -> Vec<u8> {
    let mut frame = frame.clone();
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

// Restrict the public v1 vocabulary without losing unrelated providers.
pub fn legacy_pressure(bytes: &mut Vec<u8>) {
    if !bytes.windows(10).any(|s| s == b"\"pressure\"") {
        return;
    }
    let mut frame: Value = serde_json::from_slice(bytes).expect("encoded snapshot");
    if frame["providers"]["resource-cop"]["pressure"]
        .as_str()
        .is_some_and(|band| band != "normal")
    {
        frame["providers"]
            .as_object_mut()
            .unwrap()
            .remove("resource-cop");
        *bytes = format!("{frame}\n").into_bytes();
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
            live: live::Live::default(),
            awaiting_live: false,
            last: None,
            latest: None,
        })
    }

    pub fn identity(&self) -> (&str, &str) {
        (&self.peer, &self.session)
    }

    pub fn deactivate(&mut self) {
        self.next = None;
        if let Some(snapshot) = self.latest.take() {
            self.last = Some(snapshot);
        }
        if self.awaiting_live {
            // Dropping the old worker cancels and joins it before a new lease.
            self.live = Default::default();
            self.awaiting_live = false;
        }
    }

    pub fn status(&self, now: Instant) -> Value {
        let snapshot = self.latest.as_ref().or(self.last.as_ref());
        let report = |provider: &str, field: Option<&str>| {
            let Some(snapshot) = snapshot else {
                return json!({"state":"unavailable","reason":"no-sample"});
            };
            let elapsed = now.saturating_duration_since(snapshot.observed).as_millis();
            if provider == "ops-mon"
                && (field == Some("cpu_percent")
                    || (field.is_none() && snapshot.frame["providers"].get(provider).is_none()))
                && let Some(warmup) = snapshot.cpu_warmup
                && u128::from(warmup) + elapsed <= u128::from(STALE_AGE_MS)
            {
                return json!({"state":"warming"});
            }
            let sample = &snapshot.frame["providers"][provider];
            let Some(age) = sample["age_ms"].as_u64() else {
                return json!({"state":"unavailable","reason":"provider-absent"});
            };
            let age = u128::from(age) + elapsed;
            if age > u128::from(EXPIRED_AGE_MS) {
                return json!({"state":"unavailable","reason":"sample-expired"});
            }
            let state = if age > u128::from(STALE_AGE_MS) {
                "stale"
            } else {
                "reporting"
            };
            if let Some(field) = field {
                if let Some(value) = sample.get(field) {
                    return json!({"state":state,"age_ms":age as u64,"value":value});
                }
                return json!({"state":"unavailable","reason":"metric-absent"});
            }
            if sample.as_object().is_some_and(|fields| fields.len() > 1) {
                json!({"state":state,"age_ms":age as u64})
            } else {
                json!({"state":"unavailable","reason":"empty-provider"})
            }
        };
        let providers: Map<String, Value> = PROVIDERS
            .iter()
            .map(|name| ((*name).into(), report(name, None)))
            .collect();
        let mut result = json!({
            "state": "available",
            "peer": self.peer,
            "cpu_percent": report("ops-mon", Some("cpu_percent")),
            "memory_available_bytes": report("ops-mon", Some("memory_available_bytes")),
            "providers": providers,
        });
        if providers
            .values()
            .any(|provider| provider["state"] == "reporting" || provider["state"] == "stale")
        {
            return result;
        }
        if providers
            .values()
            .any(|provider| provider["state"] == "warming")
        {
            result["state"] = json!("warming");
        } else {
            result["state"] = json!("unavailable");
            result["reason"] = json!(if snapshot.is_some() {
                "no-usable-measurements"
            } else {
                "no-sample"
            });
        }
        result
    }

    pub fn tick(&mut self, now: Instant, ingress: Option<&Ingress>) {
        if !self.awaiting_live {
            if self.next.is_some_and(|next| now < next) {
                return;
            }
            self.next = Some(now + self.interval);
            if self.fixtures.is_none() {
                self.live.start();
                self.awaiting_live = true;
            }
        }
        let mut frame = json!({
            "version": 1, "peer": self.peer, "session": self.session,
            "seq": self.sequence, "providers": {},
        });
        let mut cpu_warmup = None;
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
                    if decode_summary(&bytes).is_ok()
                        && let Ok(mut value) = serde_json::from_slice::<Value>(&raw)
                        && let Some(age) = value["age_ms"].as_u64()
                    {
                        value["age_ms"] = json!(age.saturating_add(age_delta).min(MAX_AGE_MS));
                        providers.insert((*name).into(), value);
                    }
                }
            }
            frame["providers"] = Value::Object(providers);
        } else {
            let Some(samples) = self.live.take(now) else {
                return;
            };
            self.awaiting_live = false;
            cpu_warmup = samples.cpu_warmup;
            for (name, sample) in [("ops-mon", samples.ops_mon), ("sleepi", samples.sleepi)] {
                if let Some(value) = sample {
                    frame["providers"][name] = value;
                }
            }
        }
        if let Some(value) = ingress.and_then(|ingress| ingress.project(now))
            && (self.fixtures.is_some() || value.get("pressure").is_some())
        {
            frame["providers"]["resource-cop"] = value;
        }
        self.latest = Some(Snapshot {
            sequence: self.sequence,
            observed: now,
            cpu_warmup,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_preserves_zero_ages_through_idle_and_expires() {
        let now = Instant::now();
        let mut sampler = Sampler::new(None, Duration::from_secs(5)).unwrap();
        assert_eq!(sampler.status(now)["reason"], "no-sample");
        sampler.latest = Some(Snapshot {
            sequence: 0,
            observed: now,
            cpu_warmup: None,
            frame: json!({"providers":{"ops-mon":{"age_ms":2,"cpu_percent":0}}}),
        });
        sampler.deactivate();
        assert_eq!(
            sampler.status(now)["cpu_percent"],
            json!({"state":"reporting","value":0,"age_ms":2}),
        );
        assert_eq!(
            sampler.status(now + Duration::from_secs(15))["cpu_percent"]["state"],
            "stale",
        );
        assert_eq!(
            sampler.status(now + Duration::from_secs(60))["cpu_percent"],
            json!({"state":"unavailable","reason":"sample-expired"}),
        );
    }
}
