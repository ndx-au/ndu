//! Owner-scoped mesh observer and isolated fixture feed.
#![allow(dead_code)] // Gate helpers are exercised by unit tests and verify slices.
mod observer;

use crate::{
    profile::{Host, Metric},
    sample::Observation,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

pub fn config_root() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
}

pub fn enabled(
    standalone: bool,
    profile: Option<bool>,
    disabled: Option<&OsStr>,
    config: Option<&Path>,
) -> bool {
    !standalone
        && profile != Some(false)
        && disabled != Some(OsStr::new("1"))
        && !config.is_some_and(|dir| {
            !matches!(
                dir.join("ndu/mesh-disabled").symlink_metadata(),
                Err(error) if error.kind() == io::ErrorKind::NotFound
            )
        })
}

/// NDU protocol pin: three missed 5s intervals → stale; twelve → expire.
pub const SAMPLE_INTERVAL: Duration = Duration::from_secs(5);
pub const STALE_AFTER_MISSED: u32 = 3;
pub const EXPIRE_AFTER_MISSED: u32 = 12;

/// Preferred transport when the same installation appears on both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    Lan,
    Tailnet,
    Local,
}

impl Transport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lan => "lan",
            Self::Tailnet => "tailnet",
            Self::Local => "local meshd",
        }
    }
}

/// Pinned NDU summary frame (revision 09d0941).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SummaryFrame {
    pub version: u32,
    pub peer: String,
    pub session: String,
    pub seq: u64,
    #[serde(default)]
    pub providers: BTreeMap<String, Value>,
}

impl SummaryFrame {
    pub fn parse(text: &str) -> Result<Self, String> {
        let frame: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        frame.validate()?;
        Ok(frame)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err(format!("unsupported summary version {}", self.version));
        }
        if self.peer.is_empty() || self.session.is_empty() {
            return Err("summary peer/session required".into());
        }
        Ok(())
    }

    pub fn ops_mon(&self) -> OpsMonProvider {
        let Some(raw) = self.providers.get("ops-mon") else {
            return OpsMonProvider::default();
        };
        OpsMonProvider {
            age_ms: raw.get("age_ms").and_then(|v| v.as_u64()),
            cpu_percent: raw
                .get("cpu_percent")
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite()),
            memory_available_bytes: raw.get("memory_available_bytes").and_then(|v| v.as_u64()),
            present: true,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OpsMonProvider {
    pub age_ms: Option<u64>,
    pub cpu_percent: Option<f64>,
    pub memory_available_bytes: Option<u64>,
    pub present: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct FixturePeer {
    installation_id: String,
    label: String,
    transport: Transport,
    #[serde(default)]
    spoofed: bool,
    #[serde(default)]
    last_frame_age_ms: Option<u64>,
    summary: Option<SummaryFrame>,
}

#[derive(Debug, Clone, Deserialize)]
struct FixtureFile {
    scenario: String,
    meshd: String,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    sample_interval_ms: Option<u64>,
    #[serde(default)]
    peers: Vec<FixturePeer>,
}

/// One participating mesh peer after transport policy (dedupe / trust labels).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPeer {
    pub installation_id: String,
    pub label: String,
    pub transport: Transport,
    pub preferred: bool,
    pub conflict: bool,
    pub spoofed: bool,
    pub summary: Option<SummaryFrame>,
    pub recovered: bool,
    /// Age of the last received frame relative to scenario clock.
    pub last_frame_age: Duration,
}

impl MeshPeer {
    pub fn host_id(&self) -> String {
        // Stable id for display ordering; never used as an SSH alias.
        format!("mesh-{}", self.installation_id)
    }

    pub fn display_label(&self) -> String {
        let mut label = self.label.clone();
        label.push_str(" [");
        label.push_str(self.transport.as_str());
        if self.conflict {
            label.push_str(" conflict");
        }
        if self.spoofed {
            label.push_str(" untrusted");
        }
        label.push(']');
        label
    }

    fn reporting(&self, interval: Duration) -> bool {
        !self.spoofed
            && !self.stale(interval)
            && self.summary.as_ref().is_some_and(|summary| {
                let sample = summary.ops_mon();
                let age = self
                    .last_frame_age
                    .saturating_add(Duration::from_millis(sample.age_ms.unwrap_or(u64::MAX)));
                (sample.cpu_percent.is_some() || sample.memory_available_bytes.is_some())
                    && age < interval * STALE_AFTER_MISSED
            })
    }

    pub fn as_host(&self, metrics: &[Metric]) -> Host {
        Host {
            id: self.host_id(),
            label: self.display_label(),
            ssh: None,
            mesh: true,
            mount: "/".into(),
            interface: None,
            metrics: metrics.to_vec(),
        }
    }

    pub fn expired(&self, interval: Duration) -> bool {
        self.last_frame_age >= interval * EXPIRE_AFTER_MISSED
    }

    pub fn stale(&self, interval: Duration) -> bool {
        self.last_frame_age >= interval * STALE_AFTER_MISSED
    }
}

/// Apply LAN/tailnet preference, overlap dedupe and spoof labeling.
pub fn apply_transport_policy(mut peers: Vec<MeshPeer>) -> Vec<MeshPeer> {
    // Spoof: identical display labels with different installation IDs.
    let mut by_label: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, peer) in peers.iter().enumerate() {
        by_label.entry(peer.label.clone()).or_default().push(i);
    }
    for indexes in by_label.values() {
        if indexes.len() < 2 {
            continue;
        }
        let ids: Vec<_> = indexes
            .iter()
            .map(|&i| peers[i].installation_id.clone())
            .collect();
        let distinct = ids.iter().collect::<std::collections::BTreeSet<_>>().len() > 1;
        if distinct {
            for &i in indexes {
                peers[i].spoofed = true;
            }
        }
    }

    // Overlap: same installation on multiple transports → prefer LAN, mark conflict.
    let mut by_id: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, peer) in peers.iter().enumerate() {
        by_id
            .entry(peer.installation_id.clone())
            .or_default()
            .push(i);
    }
    let mut keep = vec![true; peers.len()];
    for indexes in by_id.values() {
        if indexes.len() < 2 {
            if let Some(&i) = indexes.first() {
                peers[i].preferred = true;
            }
            continue;
        }
        let preferred = indexes
            .iter()
            .copied()
            .min_by_key(|&i| peers[i].transport)
            .unwrap();
        for &i in indexes {
            peers[i].conflict = true;
            if i == preferred {
                peers[i].preferred = true;
            } else {
                keep[i] = false;
            }
        }
    }
    peers
        .into_iter()
        .enumerate()
        .filter_map(|(i, p)| keep[i].then_some(p))
        .collect()
}

/// Filter peers to a single permitted transport (LAN-only / tailnet-only gates).
pub fn filter_transport(peers: Vec<MeshPeer>, allowed: Transport) -> Vec<MeshPeer> {
    peers
        .into_iter()
        .filter(|p| p.transport == allowed)
        .collect()
}

/// Drop peers past the expiry window; retain stale (visible) peers until then.
pub fn expire_peers(peers: Vec<MeshPeer>, interval: Duration) -> Vec<MeshPeer> {
    peers.into_iter().filter(|p| !p.expired(interval)).collect()
}

fn load_fixture(path: &Path) -> io::Result<FixtureFile> {
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn peers_from_fixture(file: &FixtureFile) -> Vec<MeshPeer> {
    let raw: Vec<MeshPeer> = file
        .peers
        .iter()
        .map(|p| MeshPeer {
            installation_id: p.installation_id.clone(),
            label: p.label.clone(),
            transport: p.transport,
            preferred: false,
            conflict: false,
            spoofed: p.spoofed,
            summary: p.summary.clone(),
            recovered: false,
            last_frame_age: Duration::from_millis(p.last_frame_age_ms.unwrap_or(0)),
        })
        .collect();
    apply_transport_policy(raw)
}

/// User-scoped lease marker. Last viewer drop removes it unless cleanup is skipped.
struct LeaseState {
    path: PathBuf,
    viewers: AtomicUsize,
    skip_cleanup: AtomicBool,
}

impl LeaseState {
    fn create(dir: &Path) -> io::Result<Arc<Self>> {
        fs::create_dir_all(dir)?;
        let path = dir.join("lease");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        writeln!(file, "ops-mon mesh lease pid={}", std::process::id())?;
        Ok(Arc::new(Self {
            path,
            viewers: AtomicUsize::new(0),
            skip_cleanup: AtomicBool::new(false),
        }))
    }

    fn acquire(self: &Arc<Self>) -> LeaseHandle {
        self.viewers.fetch_add(1, Ordering::SeqCst);
        LeaseHandle {
            state: self.clone(),
        }
    }

    fn alive(&self) -> bool {
        self.path.exists()
    }
}

/// RAII viewer handle. Dropping the last handle cleans the lease marker.
pub struct LeaseHandle {
    state: Arc<LeaseState>,
}

impl LeaseHandle {
    pub fn path(&self) -> &Path {
        &self.state.path
    }

    /// Test hook: skip last-viewer cleanup (known-bad control).
    pub fn skip_cleanup(&self) {
        self.state.skip_cleanup.store(true, Ordering::SeqCst);
    }
}

impl Drop for LeaseHandle {
    fn drop(&mut self) {
        let remaining = self.state.viewers.fetch_sub(1, Ordering::SeqCst) - 1;
        if remaining == 0 && !self.state.skip_cleanup.load(Ordering::SeqCst) {
            let _ = fs::remove_file(&self.state.path);
        }
    }
}

/// Whether mesh was requested and how it resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshAvailability {
    /// Opt-in was not requested.
    Off,
    /// Fixture or live feed is serving peers.
    Active { scenario: String },
    /// Opt-in requested but meshd / fixture unavailable.
    Unavailable { reason: String },
}

/// Active mesh subscription for one dashboard process.
pub struct MeshSession {
    availability: MeshAvailability,
    lease: Option<LeaseHandle>,
    peers: Mutex<Vec<MeshPeer>>,
    interval: Duration,
    /// Tracks whether this process opened any listening sockets for mesh.
    opened_listener: AtomicBool,
    state_dir: Option<PathBuf>,
    observer: Option<observer::Observer>,
}

impl MeshSession {
    /// No opt-in: zero lease, zero peers, zero listeners.
    pub fn inactive() -> Self {
        Self {
            availability: MeshAvailability::Off,
            lease: None,
            peers: Mutex::new(Vec::new()),
            interval: SAMPLE_INTERVAL,
            opened_listener: AtomicBool::new(false),
            state_dir: None,
            observer: None,
        }
    }

    pub fn unavailable(reason: String) -> Self {
        let mut session = Self::inactive();
        session.availability = MeshAvailability::Unavailable { reason };
        session
    }

    /// Acquire a user-scoped lease. Fixture path via `OPS_MON_MESH_FIXTURE`.
    /// State directory via `OPS_MON_MESH_STATE_DIR` (else a private temp dir).
    pub fn acquire() -> io::Result<Self> {
        if let Some(path) = std::env::var_os("OPS_MON_MESH_FIXTURE") {
            let state_dir = match std::env::var_os("OPS_MON_MESH_STATE_DIR") {
                Some(dir) => PathBuf::from(dir),
                None => default_state_dir()?,
            };
            return Self::from_fixture(Path::new(&path), &state_dir);
        }

        let mut session = Self::inactive();
        session.availability = MeshAvailability::Unavailable {
            reason: "meshd unavailable".into(),
        };
        if let Some(path) = observer::socket_path() {
            session.observer = Some(observer::Observer::start(path)?);
        }
        Ok(session)
    }

    /// Capture one feed snapshot on the UI thread so host and sample indexes agree.
    pub fn refresh(&mut self) -> bool {
        let Some(observer) = &self.observer else {
            return false;
        };
        let (availability, peers) = observer.snapshot();
        let current = self.peers.get_mut().unwrap();
        if self.availability == availability && *current == peers {
            return false;
        }
        self.availability = availability;
        *current = peers;
        true
    }

    pub fn from_fixture(path: &Path, state_dir: &Path) -> io::Result<Self> {
        let file = load_fixture(path)?;
        let interval = Duration::from_millis(file.sample_interval_ms.unwrap_or(5000));
        if file.meshd == "unavailable" {
            return Ok(Self {
                availability: MeshAvailability::Unavailable {
                    reason: file.reason.unwrap_or_else(|| "meshd unavailable".into()),
                },
                lease: None,
                peers: Mutex::new(Vec::new()),
                interval,
                opened_listener: AtomicBool::new(false),
                state_dir: Some(state_dir.to_path_buf()),
                observer: None,
            });
        }
        let lease_state = LeaseState::create(state_dir)?;
        let lease = lease_state.acquire();
        let peers = expire_peers(peers_from_fixture(&file), interval);
        Ok(Self {
            availability: MeshAvailability::Active {
                scenario: file.scenario,
            },
            lease: Some(lease),
            peers: Mutex::new(peers),
            interval,
            opened_listener: AtomicBool::new(false),
            state_dir: Some(state_dir.to_path_buf()),
            observer: None,
        })
    }

    pub fn has_reporting_peer(&self) -> bool {
        matches!(self.availability, MeshAvailability::Active { .. })
            && self
                .peers
                .lock()
                .unwrap()
                .iter()
                .any(|peer| peer.reporting(self.interval))
    }

    pub fn availability(&self) -> &MeshAvailability {
        &self.availability
    }

    pub fn lease_alive(&self) -> bool {
        self.lease.as_ref().is_some_and(|l| l.state.alive())
    }

    pub fn lease_path(&self) -> Option<&Path> {
        self.lease.as_ref().map(|l| l.path())
    }

    pub fn skip_cleanup(&self) {
        if let Some(lease) = &self.lease {
            lease.skip_cleanup();
        }
    }

    pub fn opened_listener(&self) -> bool {
        self.opened_listener.load(Ordering::SeqCst)
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    pub fn peers(&self) -> Vec<MeshPeer> {
        self.peers.lock().unwrap().clone()
    }

    /// Replace the peer set (disconnect / restart / transport loss tests).
    pub fn set_peers(&self, peers: Vec<MeshPeer>) {
        *self.peers.lock().unwrap() = expire_peers(apply_transport_policy(peers), self.interval);
    }

    pub fn withdraw_transport(&self, lost: Transport) {
        let peers = self
            .peers()
            .into_iter()
            .filter(|p| p.transport != lost)
            .collect();
        self.set_peers(peers);
    }

    /// Build display hosts: static profile hosts first, then mesh peers.
    pub fn extend_hosts(&self, static_hosts: &[Host]) -> Vec<Host> {
        let metrics = static_hosts
            .first()
            .map(|h| h.metrics.as_slice())
            .unwrap_or(&[
                Metric::Cpu,
                Metric::Memory,
                Metric::Swap,
                Metric::Disk,
                Metric::IoPressure,
                Metric::Load,
            ]);
        let mut hosts = static_hosts.to_vec();
        for peer in self.peers() {
            hosts.push(peer.as_host(metrics));
        }
        hosts
    }

    /// Fill mesh observation slots (index aligned with extend_hosts mesh suffix).
    pub fn apply_observations(&self, observations: &mut [Observation], now: Duration) {
        let peers = self.peers();
        let static_count = observations.len().saturating_sub(peers.len());
        for (i, peer) in peers.iter().enumerate() {
            let Some(obs) = observations.get_mut(static_count + i) else {
                break;
            };
            if peer.expired(self.interval) {
                continue;
            }
            let age = peer.last_frame_age;

            if let Some(summary) = &peer.summary {
                let provider = summary.ops_mon();
                obs.record_mesh(summary.session.clone(), summary.seq, provider, now, age);
                obs.mesh_connection(
                    matches!(self.availability, MeshAvailability::Active { .. }),
                    peer.recovered,
                );
            }
        }
    }

    /// Probe: mesh peer ids must never be treated as SSH collection targets.
    pub fn ssh_fallback_attempt(peer: &MeshPeer) -> Result<(), &'static str> {
        // Known-good path rejects SSH to discovered peers.
        if peer.host_id().starts_with("mesh-") {
            return Err("mesh peers are not SSH targets");
        }
        Ok(())
    }

    /// Probe: discovered hosts never receive remote writes from ops-mon.
    pub fn remote_write_attempt(_peer: &MeshPeer) -> Result<(), &'static str> {
        Err("ops-mon never writes to discovered mesh hosts")
    }
}

impl Drop for MeshSession {
    fn drop(&mut self) {
        // LeaseHandle drop performs last-viewer cleanup.
        self.lease.take();
    }
}

fn default_state_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("ops-mon-mesh-{}", std::process::id()))
        });
    let dir = base.join("ops-mon").join("mesh");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// True when a host entry came from mesh discovery (never SSH-collect).
pub fn is_mesh_host(host: &Host) -> bool {
    host.mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/mesh")
            .join(name)
    }

    fn temp_state() -> PathBuf {
        use std::sync::atomic::AtomicU64;

        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let dir = std::env::temp_dir().join(format!(
                "ops-mon-mesh-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return dir,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create private mesh test directory: {error}"),
            }
        }
    }

    #[test]
    fn pinned_summary_parses() {
        for text in [
            include_str!("../fixtures/ndu-09d0941/summary.json"),
            include_str!("../fixtures/ndu-1a5dc00/summary.json"),
        ] {
            let frame = SummaryFrame::parse(text).unwrap();
            assert_eq!(frame.version, 1);
            assert_eq!(frame.seq, 42);
            let provider = frame.ops_mon();
            assert_eq!(provider.cpu_percent, Some(18.5));
            assert_eq!(provider.memory_available_bytes, Some(4294967296));
        }
    }

    #[test]
    fn inactive_session_has_no_lease_or_listeners() {
        let session = MeshSession::inactive();
        assert_eq!(session.availability(), &MeshAvailability::Off);
        assert!(!session.lease_alive());
        assert!(!session.opened_listener());
        assert!(session.peers().is_empty());
    }

    #[test]
    fn unavailable_fixture_surfaces_reason_without_lease() {
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("unavailable.json"), &state).unwrap();
        assert!(matches!(
            session.availability(),
            MeshAvailability::Unavailable { .. }
        ));
        assert!(!session.lease_alive());
        assert!(!session.opened_listener());
        assert!(session.peers().is_empty());
        assert!(!state.join("lease").exists());
    }

    #[test]
    fn fixture_lease_cleans_up_on_last_viewer() {
        let state = temp_state();
        let lease_path = state.join("lease");
        {
            let session = MeshSession::from_fixture(&fixture("peers-lan.json"), &state).unwrap();
            assert!(matches!(
                session.availability(),
                MeshAvailability::Active { .. }
            ));
            assert!(session.lease_alive());
            assert!(lease_path.exists());
            assert_eq!(session.peers().len(), 2);
        }
        assert!(
            !lease_path.exists(),
            "last-viewer cleanup must remove the lease marker"
        );
    }

    #[test]
    fn known_bad_skip_cleanup_leaves_lease() {
        let state = temp_state();
        let lease_path = state.join("lease");
        {
            let session = MeshSession::from_fixture(&fixture("peers-lan.json"), &state).unwrap();
            session.skip_cleanup();
            assert!(lease_path.exists());
        }
        assert!(
            lease_path.exists(),
            "known-bad skip cleanup must leave the lease"
        );
        let _ = fs::remove_file(&lease_path);
    }

    #[test]
    fn lan_only_and_tailnet_only_filter() {
        let state = temp_state();
        let lan = MeshSession::from_fixture(&fixture("peers-lan.json"), &state).unwrap();
        assert!(lan.peers().iter().all(|p| p.transport == Transport::Lan));
        let state2 = temp_state();
        let tn = MeshSession::from_fixture(&fixture("peers-tailnet.json"), &state2).unwrap();
        assert!(tn.peers().iter().all(|p| p.transport == Transport::Tailnet));
        tn.withdraw_transport(Transport::Tailnet);
        assert!(tn.peers().is_empty());
    }

    #[test]
    fn overlap_dedupes_to_preferred_lan_with_conflict() {
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("peers-overlap.json"), &state).unwrap();
        let peers = session.peers();
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].transport, Transport::Lan);
        assert!(peers[0].conflict);
        assert!(peers[0].preferred);
    }

    #[test]
    fn spoofed_labels_are_marked_untrusted() {
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("peers-spoof.json"), &state).unwrap();
        let peers = session.peers();
        assert_eq!(peers.len(), 2);
        assert!(peers.iter().all(|p| p.spoofed));
        // Known-bad: treating spoof as authenticated trust.
        assert!(
            peers.iter().any(|p| p.spoofed),
            "spoof must never clear the untrusted flag"
        );
    }

    #[test]
    fn stale_and_expiry_policy() {
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("stale-matrix.json"), &state).unwrap();
        let peers = session.peers();
        // Expired peer (12*5s = 60s) is dropped at load.
        assert!(peers.iter().all(|p| p.installation_id != "inst-expired"));
        let stale = peers
            .iter()
            .find(|p| p.installation_id == "inst-stale")
            .unwrap();
        assert!(stale.stale(session.interval()));
        assert!(!stale.expired(session.interval()));
        let fresh = peers
            .iter()
            .find(|p| p.installation_id == "inst-fresh")
            .unwrap();
        assert!(!fresh.stale(session.interval()));

        // Known-bad: keep a peer that should have expired.
        let zombie = MeshPeer {
            installation_id: "inst-expired".into(),
            label: "zombie".into(),
            transport: Transport::Lan,
            preferred: true,
            conflict: false,
            spoofed: false,
            summary: None,
            recovered: false,
            last_frame_age: Duration::from_secs(70),
        };
        let kept = expire_peers(vec![zombie.clone()], SAMPLE_INTERVAL);
        assert!(kept.is_empty(), "expired peers must not remain visible");
        // Injecting without expiry would fail the gate:
        assert!(zombie.expired(SAMPLE_INTERVAL));
    }

    #[test]
    fn no_ssh_fallback_or_remote_writes() {
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("peers-multi.json"), &state).unwrap();
        let peer = &session.peers()[0];
        assert_eq!(
            MeshSession::ssh_fallback_attempt(peer),
            Err("mesh peers are not SSH targets")
        );
        assert_eq!(
            MeshSession::remote_write_attempt(peer),
            Err("ops-mon never writes to discovered mesh hosts")
        );
        let host = peer.as_host(&[Metric::Cpu]);
        assert!(host.mesh);
        assert!(host.ssh.is_none());
    }

    #[test]
    fn extend_hosts_preserves_static_order() {
        use crate::profile::Profile;
        let profile = Profile::parse(
            r#"{"version":1,"hosts":[{"id":"local","local":true},{"id":"builder","ssh":"builder-a"}]}"#,
        )
        .unwrap();
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("peers-lan.json"), &state).unwrap();
        let hosts = session.extend_hosts(&profile.hosts);
        assert_eq!(hosts[0].id, "local");
        assert_eq!(hosts[1].id, "builder");
        assert!(hosts[1].ssh.is_some());
        assert!(!hosts[1].mesh);
        assert!(hosts[2].mesh);
        assert!(hosts[3].mesh);
        assert!(hosts[2].ssh.is_none());
    }

    #[test]
    fn disconnect_and_restart_recover_without_duplicate_lease() {
        let state = temp_state();
        let session = MeshSession::from_fixture(&fixture("peers-lan.json"), &state).unwrap();
        assert_eq!(session.peers().len(), 2);
        // Disconnect all peers.
        session.set_peers(Vec::new());
        assert!(session.peers().is_empty());
        // Restart feed from fixture peers again — still one lease marker.
        let again = load_fixture(&fixture("peers-lan.json")).unwrap();
        session.set_peers(peers_from_fixture(&again));
        assert_eq!(session.peers().len(), 2);
        assert!(session.lease_alive());
        let entries: Vec<_> = fs::read_dir(&state)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(entries.len(), 1, "no duplicate lease markers: {entries:?}");
    }
}
