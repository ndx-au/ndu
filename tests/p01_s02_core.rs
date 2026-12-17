use ed25519_dalek::{Signer, SigningKey};
use ndx_dev_utils::manifest::{
    SignatureInfo, SignedManifest, canonical_signing_bytes, validate_staging_target,
};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Command;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_ndx-dev-utils")
}

fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("ndu-s02-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    base
}

fn signed_sample(key: &SigningKey) -> SignedManifest {
    let raw = include_str!("../scripts/fixtures/p01-synthetic-release.json");
    let mut m: SignedManifest = serde_json::from_str(raw).unwrap();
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

#[test]
fn cli_runs_without_python_or_uv_in_path() {
    let dir = temp_dir("nopy");
    let key = SigningKey::from_bytes(&[11u8; 32]);
    let pub_hex = hex::encode(key.verifying_key().to_bytes());
    let manifest_path = dir.join("manifest.json");
    fs::write(
        &manifest_path,
        serde_json::to_string(&signed_sample(&key)).unwrap(),
    )
    .unwrap();

    // --help with empty PATH (no python3, no uv)
    let help = Command::new(bin_path())
        .arg("--help")
        .env("PATH", "")
        .env("HOME", &dir)
        .output()
        .unwrap();
    assert!(
        help.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&help.stderr)
    );
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("https://github.com/ndx-au/ndu/wiki"));

    // --validate-manifest with empty PATH (no python3, no uv)
    let val = Command::new(bin_path())
        .args([
            "--validate-manifest",
            manifest_path.to_str().unwrap(),
            "--pinned-key",
            &pub_hex,
        ])
        .env("PATH", "")
        .env("HOME", &dir)
        .output()
        .unwrap();
    assert!(
        val.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&val.stderr)
    );

    // Known-bad control: 1-byte tampered manifest fails closed.
    let mut raw_bytes = fs::read(&manifest_path).unwrap();
    let idx = raw_bytes.windows(5).position(|w| w == b"0.2.1").unwrap();
    raw_bytes[idx + 4] = b'9';
    let tampered_path = dir.join("tampered.json");
    fs::write(&tampered_path, &raw_bytes).unwrap();
    let bad = Command::new(bin_path())
        .args([
            "--validate-manifest",
            tampered_path.to_str().unwrap(),
            "--pinned-key",
            &pub_hex,
        ])
        .env("PATH", "")
        .env("HOME", &dir)
        .output()
        .unwrap();
    assert!(!bad.status.success());

    // Known-bad control: ../../etc/passwd and /tmp/evil rejected.
    for bad_asset in ["../../etc/passwd", "/tmp/evil"] {
        let mut m = signed_sample(&key);
        m.installer
            .targets
            .as_mut()
            .unwrap()
            .get_mut("linux-x86_64")
            .unwrap()
            .asset = bad_asset.to_string();
        m.signature = None;
        let bytes = canonical_signing_bytes(&m).unwrap();
        let sig = key.sign(&bytes);
        m.signature = Some(SignatureInfo {
            algorithm: "ed25519".to_string(),
            key_id: "test-key".to_string(),
            public_key: pub_hex.clone(),
            sig: hex::encode(sig.to_bytes()),
        });
        let p = dir.join("bad_path.json");
        fs::write(&p, serde_json::to_string(&m).unwrap()).unwrap();
        let out = Command::new(bin_path())
            .args([
                "--validate-manifest",
                p.to_str().unwrap(),
                "--pinned-key",
                &pub_hex,
            ])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(!out.status.success(), "expected failure for {bad_asset}");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn symlink_escape_in_staging_is_rejected() {
    let dir = temp_dir("syml");
    let staging = dir.join("staging");
    let outside = dir.join("outside");
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let esc = staging.join("escape");
    symlink(&outside, &esc).unwrap();
    let res = validate_staging_target(&staging, &esc);
    assert!(res.is_err());
    let _ = fs::remove_dir_all(&dir);
}
