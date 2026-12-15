use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_ndx-dev-utils")
}

fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("ndu-s04-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    base
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("sha256:{}", hex::encode(h.finalize()))
}

fn host_target() -> String {
    let os = if env::consts::OS == "macos" { "darwin" } else { "linux" };
    let arch = env::consts::ARCH;
    format!("{os}-{arch}")
}

use std::env;

fn setup_stub_env(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let home = root.join("home");
    let stub_bin = root.join("stub_bin");
    let ctl_log = root.join("ctl.log");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&stub_bin).unwrap();

    // Stub systemctl
    let systemctl = stub_bin.join("systemctl");
    fs::write(
        &systemctl,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in\n  *show-environment*) exit 0 ;;\n  *is-active*) exit 0 ;;\nesac\nexit 0\n",
            ctl_log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();

    // Stub uv (simulates isolated venv + sleepi binary without network)
    let uv = stub_bin.join("uv");
    fs::write(
        &uv,
        "#!/bin/sh\nif [ \"$1\" = \"venv\" ]; then\n  eval \"last=\\${$#}\"\n  mkdir -p \"$last/bin\"\n  printf '#!/bin/sh\\nexit 0\\n' > \"$last/bin/python\"\n  printf '#!/bin/sh\\nexit 0\\n' > \"$last/bin/sleepi\"\n  chmod 755 \"$last/bin/python\" \"$last/bin/sleepi\"\nfi\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&uv, fs::Permissions::from_mode(0o755)).unwrap();

    // Stub pgrep (isolates from host processes)
    let pgrep = stub_bin.join("pgrep");
    fs::write(&pgrep, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&pgrep, fs::Permissions::from_mode(0o755)).unwrap();

    (home, stub_bin, ctl_log)
}

fn write_manifest_with_payload(
    dir: &Path,
    name: &str,
    version: &str,
    payload: &[u8],
    installer_url: Option<String>,
) -> PathBuf {
    let host = host_target();
    let dig = sha256_hex(payload);
    let whl_name = format!("sleepi-{version}-py3-none-any.whl");

    let mut inst_targets = BTreeMap::new();
    inst_targets.insert(
        host.clone(),
        serde_json::json!({
            "asset": format!("ndx-dev-utils-{host}"),
            "sha256": dig,
            "url": installer_url.unwrap_or_else(|| format!("file://{}", dir.join("payload.bin").display()))
        }),
    );

    let payload_path = dir.join("payload.bin");
    fs::write(&payload_path, payload).unwrap();
    let payload_url = format!("file://{}", payload_path.display());

    let mut tools = serde_json::Map::new();
    for (repo, bins) in [
        ("resource-cop", vec!["rcop", "resource-copd", "resource-cop-ui", "resource-cop-tray"]),
        ("ops-mon", vec!["ops-mon"]),
        ("ops-man", vec!["ops-man"]),
    ] {
        let mut t_map = serde_json::Map::new();
        for b in bins {
            // Note: updater reads asset from local path if url omitted, so write each asset file in CWD or use manifest's file://
            let asset_file = dir.join(b);
            fs::write(&asset_file, payload).unwrap();
            t_map.insert(b.to_string(), serde_json::Value::String(dig.clone()));
        }
        let mut plat_map = serde_json::Map::new();
        plat_map.insert(host.clone(), serde_json::Value::Object(t_map));
        tools.insert(
            repo.to_string(),
            serde_json::json!({
                "version": version,
                "publisher": format!("ndx-au/{repo}"),
                "targets": plat_map
            }),
        );
    }
    tools.insert(
        "sleepi".to_string(),
        serde_json::json!({
            "version": version,
            "publisher": "ndx-au/sleepi",
            "asset": whl_name,
            "sha256": dig,
            "url": payload_url
        }),
    );

    let manifest = serde_json::json!({
        "schema": 3,
        "tag": format!("v{version}"),
        "installer": {
            "version": version,
            "publisher": "ndx-au/ndu",
            "targets": inst_targets
        },
        "tools": tools
    });
    let m_path = dir.join(name);
    fs::write(&m_path, serde_json::to_string(&manifest).unwrap()).unwrap();
    m_path
}

#[test]
fn partial_upload_missing_config_quiet_and_recovery_gates() {
    let dir = temp_dir("gates");
    let (home, stub_bin, ctl_log) = setup_stub_env(&dir);
    let path_env = format!("{}:{}", stub_bin.display(), env::var("PATH").unwrap_or_default());

    let payload_v1 = b"#!/bin/sh\necho v1\n";
    let m1 = write_manifest_with_payload(&dir, "m1.json", "0.2.0", payload_v1, None);

    // 1. Clean install with missing ~/.sleepi/config.json + --quiet
    let out1 = Command::new(bin_path())
        .args(["--manifest", m1.to_str().unwrap(), "--quiet"])
        .current_dir(&dir)
        .env("HOME", &home)
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(out1.status.success(), "stderr: {}", String::from_utf8_lossy(&out1.stderr));
    // --quiet emits 0 bytes on stdout on success
    assert_eq!(out1.stdout.len(), 0, "expected 0 stdout bytes on --quiet");

    // Missing ~/.sleepi/config.json: binaries installed, zero ndx-sleepi.service starts
    let current = home.join(".local/share/ndx-dev-utils/current");
    assert!(current.is_symlink());
    let v1_target = fs::canonicalize(&current).unwrap();
    assert!(home.join(".local/bin/ops-man").is_symlink());
    let ctl_txt = fs::read_to_string(&ctl_log).unwrap_or_default();
    assert!(!ctl_txt.contains("ndx-sleepi.service"), "sleepi started without config: {ctl_txt}");

    // Also verify non-quiet missing config diagnostic cites ~/.sleepi/config.json
    let out_diag = Command::new(bin_path())
        .args(["--manifest", m1.to_str().unwrap()])
        .current_dir(&dir)
        .env("HOME", &home)
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(out_diag.status.success());
    let stdout_diag = String::from_utf8_lossy(&out_diag.stdout);
    assert!(stdout_diag.contains(".sleepi/config.json"), "stdout: {stdout_diag}");

    // 2. Partial upload / truncated HTTP stream fails closed, cleans staging, preserves current
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            // Declare Content-Length: 100 but send only 5 bytes!
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nhello");
        }
    });

    let payload_v2 = b"#!/bin/sh\necho v2\n";
    let m2_bad = write_manifest_with_payload(
        &dir,
        "m2_bad.json",
        "0.2.1",
        payload_v2,
        Some(format!("http://127.0.0.1:{port}/ndx-dev-utils")),
    );
    let out_partial = Command::new(bin_path())
        .args(["--manifest", m2_bad.to_str().unwrap(), "--quiet"])
        .current_dir(&dir)
        .env("HOME", &home)
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(!out_partial.status.success());
    assert!(String::from_utf8_lossy(&out_partial.stderr).contains("Truncated"));
    // current is unchanged
    assert_eq!(fs::canonicalize(&current).unwrap(), v1_target);
    // no leftover v0.2.1 staging dir
    let share_root = home.join(".local/share/ndx-dev-utils");
    let leftover: Vec<_> = fs::read_dir(&share_root)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("v0.2.1"))
        .collect();
    assert!(leftover.is_empty(), "leftover staging dirs: {leftover:?}");

    // 3. Upgrade to v0.2.1 cleanly, then test recovery & --rollback
    let m2_ok = write_manifest_with_payload(&dir, "m2_ok.json", "0.2.1", payload_v2, None);
    let out2 = Command::new(bin_path())
        .args(["--manifest", m2_ok.to_str().unwrap(), "--quiet"])
        .current_dir(&dir)
        .env("HOME", &home)
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(out2.status.success(), "stderr: {}", String::from_utf8_lossy(&out2.stderr));
    assert_eq!(out2.stdout.len(), 0);
    let v2_target = fs::canonicalize(&current).unwrap();
    assert_ne!(v2_target, v1_target);

    // Simulate leftover .next symlink from mid-activation interruption
    let _ = symlink(&v1_target, share_root.join(".next"));
    // --rollback recovers cleanly and restores v1_target
    let out_rb = Command::new(bin_path())
        .args(["--rollback", "--quiet"])
        .env("HOME", &home)
        .env("PATH", "") // zero Python needed for rollback!
        .output()
        .unwrap();
    assert!(out_rb.status.success(), "stderr: {}", String::from_utf8_lossy(&out_rb.stderr));
    assert_eq!(out_rb.stdout.len(), 0);
    assert_eq!(fs::canonicalize(&current).unwrap(), v1_target);

    // 4. --quiet refuses unmanaged file replacement without --replace
    let unmanaged = home.join(".local/bin/ops-man");
    fs::remove_file(&unmanaged).unwrap();
    fs::write(&unmanaged, b"unmanaged").unwrap();
    let out_conflict = Command::new(bin_path())
        .args(["--manifest", m2_ok.to_str().unwrap(), "--quiet"])
        .current_dir(&dir)
        .env("HOME", &home)
        .env("PATH", &path_env)
        .output()
        .unwrap();
    assert!(!out_conflict.status.success());
    assert_eq!(fs::read(&unmanaged).unwrap(), b"unmanaged");

    // 5. Offline -rm uninstall restores and cleans up
    let mut child = Command::new(bin_path())
        .args(["-rm"])
        .env("HOME", &home)
        .env("PATH", &path_env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(b"y\n").unwrap();
    let rm_out = child.wait_with_output().unwrap();
    assert!(rm_out.status.success(), "stderr: {}", String::from_utf8_lossy(&rm_out.stderr));
    assert!(!current.exists());

    let _ = fs::remove_dir_all(&dir);
}
