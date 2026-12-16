use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const INSTALLER_PUBLISHER: &str = "ndx-au/ndu";
pub const TARGETS: [&str; 4] = [
    "linux-x86_64",
    "linux-aarch64",
    "darwin-x86_64",
    "darwin-aarch64",
];
pub const TOOL_REPOS: [&str; 4] = ["resource-cop", "sleepi", "ops-mon", "ops-man"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetArtifact {
    pub asset: String,
    pub sha256: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallerInfo {
    pub version: String,
    pub publisher: String,
    #[serde(default)]
    pub compatible_range: Option<String>,
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub targets: Option<BTreeMap<String, TargetArtifact>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ndu_command: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MeshDaemonInfo {
    pub version: String,
    pub targets: BTreeMap<String, TargetArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolInfo {
    pub version: String,
    pub publisher: String,
    #[serde(default)]
    pub compatible_range: Option<String>,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub hashes: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub targets: Option<BTreeMap<String, BTreeMap<String, String>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignatureInfo {
    pub algorithm: String,
    pub key_id: String,
    pub public_key: String,
    pub sig: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Wsl2Info {
    pub target_platform: String,
    #[serde(default)]
    pub detection_env: Vec<String>,
    #[serde(default)]
    pub proc_version_markers: Vec<String>,
    #[serde(default)]
    pub service_manager: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignedManifest {
    pub schema: u32,
    #[serde(default)]
    pub synthetic: Option<bool>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    pub installer: InstallerInfo,
    pub tools: BTreeMap<String, ToolInfo>,
    #[serde(default)]
    pub wsl2: Option<Wsl2Info>,
    #[serde(default)]
    pub signature: Option<SignatureInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meshd: Option<MeshDaemonInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveTool {
    pub version: String,
    pub publisher: String,
    pub hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveManifest {
    pub schema: u32,
    pub host: String,
    pub installer: ActiveInstaller,
    pub tools: BTreeMap<String, ActiveTool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meshd: Option<ActiveMeshDaemon>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveMeshDaemon {
    pub version: String,
    pub digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveInstaller {
    #[serde(default)]
    pub ndu_command: bool,
    pub version: String,
    pub publisher: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre_rank: u8, // 0 = alpha, 1 = dev, 2 = beta, 3 = rc, 4 = stable
    pub pre_num: u64,
}

pub fn parse_semver(raw: &str) -> Result<SemVer, String> {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    if trimmed.is_empty() {
        return Err("Empty version string".to_string());
    }
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (trimmed, None),
    };
    let mut parts = core.split('.');
    let major = parts
        .next()
        .ok_or_else(|| format!("Invalid version: {raw}"))?
        .parse::<u64>()
        .map_err(|_| format!("Invalid major version in {raw}"))?;
    let minor = parts
        .next()
        .ok_or_else(|| format!("Invalid version: {raw}"))?
        .parse::<u64>()
        .map_err(|_| format!("Invalid minor version in {raw}"))?;
    let patch = parts
        .next()
        .ok_or_else(|| format!("Invalid version: {raw}"))?
        .parse::<u64>()
        .map_err(|_| format!("Invalid patch version in {raw}"))?;
    if parts.next().is_some() {
        return Err(format!("Extra version components in {raw}"));
    }

    let (pre_rank, pre_num) = match pre {
        None => (4u8, 0u64),
        Some(p) => {
            if let Some(n) = p.strip_prefix("alpha.") {
                (
                    0,
                    n.parse::<u64>()
                        .map_err(|_| format!("Invalid alpha prerelease in {raw}"))?,
                )
            } else if let Some(n) = p.strip_prefix("dev.") {
                (
                    1,
                    n.parse::<u64>()
                        .map_err(|_| format!("Invalid dev prerelease in {raw}"))?,
                )
            } else if let Some(n) = p.strip_prefix("beta.") {
                (
                    2,
                    n.parse::<u64>()
                        .map_err(|_| format!("Invalid beta prerelease in {raw}"))?,
                )
            } else if let Some(n) = p.strip_prefix("rc.") {
                (
                    3,
                    n.parse::<u64>()
                        .map_err(|_| format!("Invalid rc prerelease in {raw}"))?,
                )
            } else {
                return Err(format!("Unsupported prerelease tag in {raw}"));
            }
        }
    };

    Ok(SemVer {
        major,
        minor,
        patch,
        pre_rank,
        pre_num,
    })
}

pub fn satisfies_range(ver: &SemVer, range: &str) -> Result<bool, String> {
    let clauses: Vec<&str> = range
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if clauses.is_empty() {
        return Err("Empty compatibility range".to_string());
    }
    for clause in clauses {
        let (op, target_str) = if let Some(rest) = clause.strip_prefix(">=") {
            (">=", rest.trim())
        } else if let Some(rest) = clause.strip_prefix("<=") {
            ("<=", rest.trim())
        } else if let Some(rest) = clause.strip_prefix('>') {
            (">", rest.trim())
        } else if let Some(rest) = clause.strip_prefix('<') {
            ("<", rest.trim())
        } else if let Some(rest) = clause.strip_prefix('=') {
            ("=", rest.trim())
        } else {
            ("=", clause.trim())
        };
        let target = parse_semver(target_str)?;
        let ok = match op {
            ">=" => ver >= &target,
            "<=" => ver <= &target,
            ">" => ver > &target,
            "<" => ver < &target,
            "=" => ver == &target,
            _ => unreachable!(),
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn validate_digest(digest: &str, label: &str) -> Result<(), String> {
    let hex_part = digest
        .strip_prefix("sha256:")
        .ok_or_else(|| format!("Malformed sha256 digest for {label}"))?;
    if hex_part.len() != 64
        || !hex_part
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(format!("Malformed sha256 digest for {label}"));
    }
    Ok(())
}

pub fn validate_asset_path(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Asset path must not be empty".to_string());
    }
    if name.bytes().any(|b| b == 0) {
        return Err(format!(
            "Malicious asset path contains NUL byte: {:?}",
            name
        ));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(format!("Malicious absolute asset path rejected: {name}"));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!(
            "Malicious path separator in asset name rejected: {name}"
        ));
    }
    let path = Path::new(name);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(format!("Malicious path component rejected: {name}")),
        }
    }
    Ok(())
}

pub fn validate_staging_target(staging_root: &Path, candidate: &Path) -> Result<PathBuf, String> {
    let root_canon = fs::canonicalize(staging_root)
        .map_err(|e| format!("Failed to canonicalize staging root: {e}"))?;
    if let Ok(meta) = fs::symlink_metadata(candidate)
        && meta.file_type().is_symlink()
    {
        let resolved = fs::canonicalize(candidate).map_err(|_| {
            format!(
                "Symlink escape or dangling symlink rejected: {}",
                candidate.display()
            )
        })?;
        if !resolved.starts_with(&root_canon) {
            return Err(format!(
                "Symlink escape outside staging rejected: {}",
                candidate.display()
            ));
        }
    }
    let parent = candidate
        .parent()
        .ok_or_else(|| "Candidate has no parent".to_string())?;
    let parent_canon =
        fs::canonicalize(parent).map_err(|e| format!("Failed to canonicalize parent: {e}"))?;
    if !parent_canon.starts_with(&root_canon) {
        return Err(format!(
            "Path escape outside staging rejected: {}",
            candidate.display()
        ));
    }
    let file_name = candidate
        .file_name()
        .ok_or_else(|| "Candidate has no filename".to_string())?;
    Ok(parent_canon.join(file_name))
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Read error {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("sha256:{}", hex::encode(hasher.finalize())))
}

pub fn canonical_signing_bytes(manifest: &SignedManifest) -> Result<Vec<u8>, String> {
    let mut unsigned = manifest.clone();
    unsigned.signature = None;
    serde_json::to_vec(&unsigned).map_err(|e| format!("Failed to serialize manifest: {e}"))
}

pub fn verify_manifest_signature(
    manifest: &SignedManifest,
    pinned_pub_hex: &str,
) -> Result<(), String> {
    let sig_info = manifest
        .signature
        .as_ref()
        .ok_or_else(|| "Missing manifest signature".to_string())?;
    if sig_info.algorithm != "ed25519" {
        return Err(format!(
            "Unsupported signature algorithm: {}",
            sig_info.algorithm
        ));
    }
    if sig_info.public_key != pinned_pub_hex {
        return Err("Untrusted manifest signing key (does not match pinned key)".to_string());
    }
    let pk_bytes =
        hex::decode(&sig_info.public_key).map_err(|_| "Malformed public_key hex".to_string())?;
    let pk_arr: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| "Public key must be 32 bytes".to_string())?;
    let verifying_key =
        VerifyingKey::from_bytes(&pk_arr).map_err(|_| "Invalid Ed25519 public key".to_string())?;

    let sig_bytes =
        hex::decode(&sig_info.sig).map_err(|_| "Malformed signature hex".to_string())?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "Signature must be 64 bytes".to_string())?;
    let signature = Signature::from_bytes(&sig_arr);

    let payload = canonical_signing_bytes(manifest)?;
    verifying_key
        .verify(&payload, &signature)
        .map_err(|_| "Manifest signature verification failed".to_string())
}

pub fn validate_manifest_full(
    manifest: &SignedManifest,
    pinned_pub_hex: Option<&str>,
    active: Option<&ActiveManifest>,
) -> Result<(), String> {
    if manifest.schema != 2 && manifest.schema != 3 {
        return Err(format!("Unsupported manifest schema: {}", manifest.schema));
    }
    if let Some(pinned) = pinned_pub_hex {
        verify_manifest_signature(manifest, pinned)?;
    } else if manifest.signature.is_some() {
        return Err("Signed manifest requires a pinned public key for verification".to_string());
    }

    if manifest.installer.publisher != INSTALLER_PUBLISHER
        && manifest.installer.publisher != "ndx-au/ops-man"
    {
        return Err(format!(
            "Untrusted installer publisher: {}",
            manifest.installer.publisher
        ));
    }
    let inst_ver = parse_semver(&manifest.installer.version)?;
    if let Some(range) = &manifest.installer.compatible_range
        && !satisfies_range(&inst_ver, range)?
    {
        return Err(format!(
            "Installer version {} is incompatible with declared range {}",
            manifest.installer.version, range
        ));
    }
    if let Some(dig) = &manifest.installer.digest {
        validate_digest(dig, "installer")?;
    }
    if let Some(targets) = &manifest.installer.targets {
        for (plat, art) in targets {
            if !TARGETS.contains(&plat.as_str()) {
                return Err(format!("Unsupported target platform: {plat}"));
            }
            validate_asset_path(&art.asset)?;
            validate_digest(&art.sha256, &format!("installer/{plat}"))?;
        }
    }

    if manifest.installer.ndu_command == Some(true)
        && (manifest.schema != 3
            || manifest.installer.publisher != INSTALLER_PUBLISHER
            || pinned_pub_hex.is_none()
            || manifest
                .installer
                .targets
                .as_ref()
                .is_none_or(BTreeMap::is_empty))
    {
        return Err(
            "ndu command requires signed schema 3 NDU installer targets and a pinned key".into(),
        );
    }
    if let Some(meshd) = &manifest.meshd {
        if manifest.schema != 3
            || manifest.installer.publisher != INSTALLER_PUBLISHER
            || pinned_pub_hex.is_none()
        {
            return Err("meshd requires a signed schema 3 NDU manifest and pinned key".into());
        }
        let version = parse_semver(&meshd.version)?;
        if let Some(previous) = active.and_then(|installed| installed.meshd.as_ref())
            && version < parse_semver(&previous.version)?
        {
            return Err(format!(
                "Refusing to downgrade meshd from {} to {}",
                previous.version, meshd.version
            ));
        }
        if meshd.targets.is_empty() {
            return Err("Missing meshd targets".into());
        }
        for (platform, artifact) in &meshd.targets {
            if !TARGETS.contains(&platform.as_str()) {
                return Err(format!("Unsupported meshd target platform: {platform}"));
            }
            if artifact.asset != format!("meshd-{platform}") {
                return Err(format!("Unexpected meshd asset name for {platform}"));
            }
            validate_digest(&artifact.sha256, &format!("meshd/{platform}"))?;
        }
    }

    for repo in TOOL_REPOS {
        let tool = manifest
            .tools
            .get(repo)
            .ok_or_else(|| format!("Missing tool entry: {repo}"))?;
        let expected_pub = format!("ndx-au/{repo}");
        if tool.publisher != expected_pub {
            return Err(format!(
                "Untrusted publisher for {repo}: {}",
                tool.publisher
            ));
        }
        let tool_ver = parse_semver(&tool.version)?;
        if let Some(range) = &tool.compatible_range
            && !satisfies_range(&tool_ver, range)?
        {
            return Err(format!(
                "Tool {repo} version {} is incompatible with declared range {}",
                tool.version, range
            ));
        }
        if let Some(asset) = &tool.asset {
            if matches!(asset.as_str(), "ndu" | "meshd") {
                return Err(format!("{asset} is reserved for the signed NDU component"));
            }
            validate_asset_path(asset)?;
        }
        if let Some(dig) = &tool.sha256 {
            validate_digest(dig, repo)?;
        }
        if let Some(hashes) = &tool.hashes {
            for (name, dig) in hashes {
                validate_asset_path(name)?;
                validate_digest(dig, &format!("{repo}/{name}"))?;
            }
        }
        if let Some(targets) = &tool.targets {
            for (plat, assets) in targets {
                if !TARGETS.contains(&plat.as_str()) {
                    return Err(format!("Unsupported target platform {plat} in {repo}"));
                }
                for (name, dig) in assets {
                    if matches!(name.as_str(), "ndu" | "meshd") {
                        return Err(format!("{name} is reserved for the signed NDU component"));
                    }
                    validate_asset_path(name)?;
                    validate_digest(dig, &format!("{repo}/{plat}/{name}"))?;
                }
            }
        }
    }

    if let Some(act) = active {
        let act_inst = parse_semver(&act.installer.version)?;
        if inst_ver < act_inst {
            return Err(format!(
                "Refusing to downgrade installer from {} to {}",
                act.installer.version, manifest.installer.version
            ));
        }
        for repo in TOOL_REPOS {
            if let (Some(cand_tool), Some(act_tool)) =
                (manifest.tools.get(repo), act.tools.get(repo))
            {
                let cand_v = parse_semver(&cand_tool.version)?;
                let act_v = parse_semver(&act_tool.version)?;
                if cand_v < act_v {
                    return Err(format!(
                        "Refusing to downgrade {repo} from {} to {}",
                        act_tool.version, cand_tool.version
                    ));
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn test_signing_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn sign_manifest(mut m: SignedManifest, key: &SigningKey) -> SignedManifest {
        m.signature = None;
        let bytes = canonical_signing_bytes(&m).unwrap();
        let sig = key.sign(&bytes);
        m.signature = Some(SignatureInfo {
            algorithm: "ed25519".to_string(),
            key_id: "test-key".to_string(),
            public_key: hex::encode(key.verifying_key().to_bytes()),
            sig: hex::encode(sig.to_bytes()),
        });
        m
    }

    fn sample_manifest() -> SignedManifest {
        let raw = include_str!("../scripts/fixtures/p01-synthetic-release.json");
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn signed_manifest_verifies_and_tamper_fails_closed() {
        let key = test_signing_key();
        let pub_hex = hex::encode(key.verifying_key().to_bytes());
        let signed = sign_manifest(sample_manifest(), &key);
        assert!(validate_manifest_full(&signed, Some(&pub_hex), None).is_ok());

        // Known-bad control 1: 1-byte tampered manifest fails closed.
        let mut tampered = signed.clone();
        tampered.tools.get_mut("ops-mon").unwrap().version = "0.2.9".to_string();
        let err = validate_manifest_full(&tampered, Some(&pub_hex), None).unwrap_err();
        assert!(err.contains("signature verification failed"), "got: {err}");

        // Known-bad control 2: untrusted key fails closed.
        let other_pub = hex::encode([9u8; 32]);
        let err = validate_manifest_full(&signed, Some(&other_pub), None).unwrap_err();
        assert!(err.contains("Untrusted manifest signing key"), "got: {err}");
    }

    #[test]
    fn mixed_compatible_versions_and_incompatible_range_rejection() {
        let key = test_signing_key();
        let pub_hex = hex::encode(key.verifying_key().to_bytes());
        let signed = sign_manifest(sample_manifest(), &key);
        assert!(validate_manifest_full(&signed, Some(&pub_hex), None).is_ok());

        // Known-bad control: incompatible tool version fails closed.
        let mut bad = sample_manifest();
        bad.tools.get_mut("sleepi").unwrap().version = "0.3.1".to_string();
        let bad_signed = sign_manifest(bad, &key);
        let err = validate_manifest_full(&bad_signed, Some(&pub_hex), None).unwrap_err();
        assert!(err.contains("incompatible"), "got: {err}");
    }

    #[test]
    fn downgrade_refusal_rejects_older_installer_or_tool() {
        let key = test_signing_key();
        let pub_hex = hex::encode(key.verifying_key().to_bytes());
        let signed = sign_manifest(sample_manifest(), &key);

        let active = ActiveManifest {
            schema: 2,
            host: "linux-x86_64".to_string(),
            installer: ActiveInstaller {
                ndu_command: false,
                version: "0.2.5".to_string(),
                publisher: INSTALLER_PUBLISHER.to_string(),
                digest: "sha256:".to_string() + &"1".repeat(64),
            },
            tools: BTreeMap::new(),
            meshd: None,
        };
        let err = validate_manifest_full(&signed, Some(&pub_hex), Some(&active)).unwrap_err();
        assert!(err.contains("downgrade"), "got: {err}");
    }

    #[test]
    fn malicious_paths_rejected_before_staging() {
        for bad in ["../../etc/passwd", "/tmp/evil", "sub/file", "bad\0name", ""] {
            assert!(
                validate_asset_path(bad).is_err(),
                "expected rejection for {bad:?}"
            );
        }
        assert!(validate_asset_path("ops-man-linux-x86_64").is_ok());
    }
}
