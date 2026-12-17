use ed25519_dalek::{Signer, SigningKey};
use ndx_dev_utils::manifest::{
    ActiveManifest, MeshDaemonInfo, SignatureInfo, SignedManifest, TargetArtifact,
    canonical_signing_bytes, sha256_file,
};
use ndx_dev_utils::updater::target_host;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const UPDATER: &str = env!("CARGO_BIN_EXE_ndx-dev-utils");
const MESHD: &str = env!("CARGO_BIN_EXE_meshd");
const SOURCE: &str = env!("CARGO_MANIFEST_DIR");

struct Fixture {
    root: PathBuf,
    home: PathBuf,
    runtime: PathBuf,
    stubs: PathBuf,
    log: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!("p04-{}-{label}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let home = root.join("home");
        let runtime = root.join("run");
        let stubs = root.join("bin");
        let log = root.join("manager.log");
        for path in [&home, &runtime, &stubs] {
            fs::create_dir(path).unwrap();
        }
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
        script(
            &stubs.join("systemctl"),
            "printf '%s\\n' \"$*\" >> \"$P04_MANAGER_LOG\"",
        );
        script(
            &stubs.join("launchctl"),
            "printf '%s\\n' \"$*\" >> \"$P04_MANAGER_LOG\"",
        );
        script(&stubs.join("pgrep"), "exit 1");
        script(
            &stubs.join("gh"),
            "printf 'unauthorized gh\\n' >> \"$P04_MANAGER_LOG\"; exit 99",
        );
        script(
            &stubs.join("uv"),
            r#"case $1 in
  venv) executable="$5/bin/python"; mkdir -p "$5/bin" ;;
  pip) executable="${5%/*}/sleepi" ;;
  *) exit 99 ;;
esac
printf '#!/bin/sh\nexit 0\n' > "$executable"
chmod 700 "$executable""#,
        );
        Self {
            root,
            home,
            runtime,
            stubs,
            log,
        }
    }

    fn installed(&self, name: &str) -> PathBuf {
        self.home.join(".local/bin").join(name)
    }

    fn current(&self) -> PathBuf {
        self.home.join(".local/share/ndx-dev-utils/current")
    }

    fn command(&self, program: impl AsRef<Path>) -> Command {
        let mut command = Command::new(program.as_ref());
        command
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", self.stubs.display()))
            .env("HOME", &self.home)
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("P04_MANAGER_LOG", &self.log);
        command
    }

    fn write_release(&self, name: &str, version: &str, bundle: Bundle) -> PathBuf {
        self.write_release_with_ndu(name, version, bundle, false)
    }

    fn write_release_with_ndu(
        &self,
        name: &str,
        version: &str,
        bundle: Bundle,
        ndu: bool,
    ) -> PathBuf {
        let release = self.root.join(name);
        fs::create_dir(&release).unwrap();
        let host = target_host().unwrap();
        let mut manifest: SignedManifest = serde_json::from_str(include_str!(
            "../scripts/fixtures/p01-synthetic-release.json"
        ))
        .unwrap();
        manifest.tag = Some(format!("v{version}"));
        manifest.installer.version = version.into();
        manifest.installer.compatible_range = None;
        manifest.installer.targets = Some(BTreeMap::from([(
            host.clone(),
            artifact(Path::new(UPDATER), format!("ndx-dev-utils-{host}")),
        )]));
        if ndu {
            let package = self.root.join("package");
            let descriptor: Value =
                serde_json::from_slice(&fs::read(package.join("packaging-manifest.json")).unwrap())
                    .unwrap();
            if descriptor["ndu_command"] == true {
                manifest.installer.ndu_command = Some(true);
                let native = format!("ndx-dev-utils-{host}");
                manifest
                    .installer
                    .targets
                    .as_mut()
                    .unwrap()
                    .insert(host.clone(), artifact(&package.join(&native), native));
            }
        }
        for (tool, files) in [
            ("resource-cop", &["rcop", "resource-copd"][..]),
            ("ops-mon", &["ops-mon"][..]),
            ("sleepi", &["sleepi"][..]),
            ("ops-man", &["ops-man"][..]),
        ] {
            let mut hashes = BTreeMap::new();
            for file in files {
                let path = release.join(file);
                fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
                hashes.insert((*file).into(), sha256_file(&path).unwrap());
            }
            manifest.tools.get_mut(tool).unwrap().targets =
                Some(BTreeMap::from([(host.clone(), hashes)]));
        }
        if !matches!(bundle, Bundle::Absent) {
            let target = if matches!(bundle, Bundle::ForeignTarget) {
                if host == "linux-x86_64" {
                    "darwin-aarch64".into()
                } else {
                    "linux-x86_64".into()
                }
            } else {
                host
            };
            let asset = format!("meshd-{target}");
            let package = self.root.join("package");
            let path = package.join(&asset);
            let descriptor: Value =
                serde_json::from_slice(&fs::read(package.join("packaging-manifest.json")).unwrap())
                    .unwrap();
            let mut entry = artifact(Path::new(MESHD), asset);
            if !matches!(bundle, Bundle::ForeignTarget) {
                assert_eq!(descriptor["meshd"]["version"], env!("CARGO_PKG_VERSION"));
                assert_eq!(
                    descriptor["meshd"]["targets"][&target]["sha256"],
                    entry.sha256
                );
            }
            entry.url = Some(format!("file://{}", path.display()));
            if matches!(bundle, Bundle::BadDigest) {
                entry.sha256 = format!("sha256:{}", "f".repeat(64));
            }
            manifest.meshd = Some(MeshDaemonInfo {
                version: version.into(),
                targets: BTreeMap::from([(target, entry)]),
            });
        }
        let key = SigningKey::from_bytes(&[41; 32]);
        manifest.signature = Some(SignatureInfo {
            algorithm: "ed25519".into(),
            key_id: "p04-fixture".into(),
            public_key: hex::encode(key.verifying_key().to_bytes()),
            sig: hex::encode(
                key.sign(&canonical_signing_bytes(&manifest).unwrap())
                    .to_bytes(),
            ),
        });
        fs::write(
            release.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        release
    }

    fn package(&self) -> PathBuf {
        let dest = self.root.join("package");
        let result = self
            .command(Path::new(SOURCE).join("scripts/package-release.sh"))
            .arg(&dest)
            .env("NDU_PREBUILT_BIN", UPDATER)
            .env("NDU_PREBUILT_MESHD", MESHD)
            .output()
            .unwrap();
        success(result);
        dest
    }

    fn install(&self, release: &Path, additional: &[&str]) -> Output {
        let public_key = hex::encode(SigningKey::from_bytes(&[41; 32]).verifying_key().to_bytes());
        self.command(UPDATER)
            .current_dir(release)
            .args(["--manifest", "manifest.json", "--pinned-key", &public_key])
            .args(additional)
            .output()
            .unwrap()
    }

    fn uninstall(&self) -> Output {
        let mut command = self
            .command(UPDATER)
            .arg("--uninstall")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        command.stdin.take().unwrap().write_all(b"yes\n").unwrap();
        command.wait_with_output().unwrap()
    }

    fn linked_mesh_version(&self) -> String {
        let manifest: ActiveManifest =
            serde_json::from_slice(&fs::read(self.current().join("release.json")).unwrap())
                .unwrap();
        let mesh = manifest.meshd.unwrap();
        assert_eq!(
            fs::read_link(self.installed("meshd")).unwrap(),
            self.current().join("meshd")
        );
        assert_eq!(sha256_file(&self.installed("meshd")).unwrap(), mesh.digest);
        mesh.version
    }

    fn quiet_mesh(&self) {
        let report: Value = serde_json::from_slice(
            &success(
                self.command(self.installed("meshd"))
                    .args(["status", "--json"])
                    .output()
                    .unwrap(),
            )
            .stdout,
        )
        .unwrap();
        assert_eq!(report["state"], "disabled", "package must not start meshd");
        assert_eq!(report["persistent"], false);
        assert!(report["interfaces"].as_array().unwrap().is_empty());
        assert!(!self.runtime.join("ndu/meshd.sock").exists());
        assert!(
            !self
                .home
                .join(".config/systemd/user/ndu-meshd.service")
                .exists()
        );
        let manager_calls = fs::read_to_string(&self.log).unwrap_or_default();
        assert!(
            !manager_calls.contains("meshd"),
            "installer invoked the Mesh service manager"
        );
        assert!(
            !manager_calls.contains("unauthorized gh"),
            "local fixture contacted the release CLI"
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[derive(Clone, Copy)]
enum Bundle {
    Present,
    Absent,
    BadDigest,
    ForeignTarget,
}

fn artifact(path: &Path, asset: String) -> TargetArtifact {
    TargetArtifact {
        asset,
        sha256: sha256_file(path).unwrap(),
        url: Some(format!("file://{}", path.display())),
    }
}

fn script(path: &Path, source: &str) {
    fs::write(path, format!("#!/bin/sh\nset -eu\n{source}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn success(output: Output) -> Output {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn failure(output: Output, diagnostic: &str) {
    assert!(!output.status.success(), "expected {diagnostic}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(diagnostic),
        "expected {diagnostic}, got {stderr}"
    );
}

#[test]
fn edited_provider_unit_blocks_activation_before_release_switch() {
    let fixture = Fixture::new("provider-edit");
    fixture.package();
    let v1 = fixture.write_release("first", "0.2.0", Bundle::Present);
    let v2 = fixture.write_release("second", "0.2.1", Bundle::Present);
    success(fixture.install(&v1, &["--standalone"]));
    let unit = fixture.home.join(if cfg!(target_os = "macos") {
        "Library/LaunchAgents/au.ndx.dev-utils.resource-copd.plist"
    } else {
        ".config/systemd/user/ndx-resource-copd.service"
    });
    let original = fs::read_to_string(&unit).unwrap();
    let edited = format!("{original}# local change\n");
    fs::write(&unit, &edited).unwrap();
    let current = fs::read_link(fixture.current()).unwrap();
    let calls = fs::read(&fixture.log).unwrap();
    failure(fixture.install(&v2, &[]), "Service definition changed");
    assert_eq!(fs::read_link(fixture.current()).unwrap(), current);
    assert_eq!(fixture.linked_mesh_version(), "0.2.0");
    assert_eq!(fs::read_to_string(&unit).unwrap(), edited);
    assert_eq!(fs::read(&fixture.log).unwrap(), calls);
    fs::write(&unit, original).unwrap();
    success(fixture.install(&v2, &[]));
    assert_eq!(fixture.linked_mesh_version(), "0.2.1");
}

#[test]
fn signed_optional_mesh_release_preserves_standalone_and_rolls_back() {
    let fixture = Fixture::new("off");
    let package = fixture.package();
    let host = target_host().unwrap();
    assert_eq!(
        sha256_file(&package.join(format!("meshd-{host}"))).unwrap(),
        sha256_file(Path::new(MESHD)).unwrap()
    );
    let sums = fs::read_to_string(package.join("SHA256SUMS")).unwrap();
    assert!(sums.contains(&format!("  meshd-{host}\n")));
    let absent_package = fixture
        .command(Path::new(SOURCE).join("scripts/package-release.sh"))
        .arg(fixture.root.join("missing-package"))
        .env("NDU_PREBUILT_BIN", UPDATER)
        .env("NDU_PREBUILT_MESHD", fixture.root.join("absent"))
        .output()
        .unwrap();
    failure(absent_package, "Missing meshd binary");

    let v1 = fixture.write_release("first", "0.2.0", Bundle::Present);
    let v2 = fixture.write_release("second", "0.2.1", Bundle::Present);
    let bad = fixture.write_release("bad", "0.2.2", Bundle::BadDigest);
    let missing = fixture.write_release("missing", "0.2.2", Bundle::ForeignTarget);
    let legacy = fixture.write_release("legacy", "0.2.2", Bundle::Absent);
    success(fixture.install(&v1, &["--standalone"]));
    fixture.quiet_mesh();
    assert!(
        fs::read_to_string(&fixture.log)
            .unwrap()
            .contains("resource-copd"),
        "exercise ordinary sibling service handling through the stub manager"
    );
    assert_eq!(fixture.linked_mesh_version(), "0.2.0");
    let before = fs::read_link(fixture.current()).unwrap();
    let noop = success(fixture.install(&v1, &[]));
    assert!(String::from_utf8_lossy(&noop.stdout).contains("already current"));
    assert_eq!(fs::read_link(fixture.current()).unwrap(), before);
    failure(fixture.install(&bad, &[]), "SHA-256 mismatch for meshd");
    failure(fixture.install(&missing, &[]), "No meshd target");
    assert_eq!(fs::read_link(fixture.current()).unwrap(), before);
    fixture.quiet_mesh();

    success(fixture.install(&v2, &[]));
    assert_eq!(fixture.linked_mesh_version(), "0.2.1");
    fixture.quiet_mesh();
    success(fixture.command(UPDATER).arg("--rollback").output().unwrap());
    assert_eq!(fixture.linked_mesh_version(), "0.2.0");
    fixture.quiet_mesh();
    success(fixture.install(&legacy, &[]));
    assert!(fs::symlink_metadata(fixture.installed("meshd")).is_err());
    success(fixture.command(UPDATER).arg("--rollback").output().unwrap());
    assert_eq!(fixture.linked_mesh_version(), "0.2.0");
    fixture.quiet_mesh();
}

#[cfg(target_os = "linux")]
#[test]
fn upgrade_and_removal_preserve_only_user_owned_mesh_state() {
    let fixture = Fixture::new("owned");
    fixture.package();
    let v1 = fixture.write_release("first", "0.2.0", Bundle::Present);
    let v2 = fixture.write_release("second", "0.2.1", Bundle::Present);
    let legacy = fixture.write_release("legacy", "0.2.2", Bundle::Absent);
    let unit = fixture.home.join(".config/systemd/user/ndu-meshd.service");
    fs::create_dir_all(unit.parent().unwrap()).unwrap();
    fs::create_dir_all(fixture.installed("meshd").parent().unwrap()).unwrap();
    fs::write(fixture.installed("meshd"), b"pre-existing user file").unwrap();
    let provider_data = fixture.home.join(".local/share/sleepi/user-history");
    fs::create_dir_all(provider_data.parent().unwrap()).unwrap();
    fs::write(&provider_data, b"provider-owned state").unwrap();
    let history_digest = sha256_file(&provider_data).unwrap();

    success(fixture.install(&v1, &["--replace", "--no-services"]));
    fixture.quiet_mesh();
    success(
        fixture
            .command(fixture.installed("meshd"))
            .arg("enable")
            .output()
            .unwrap(),
    );
    let opt_in = fs::read_to_string(&unit).unwrap();
    assert!(opt_in.contains(&format!(
        "ExecStart=\"{}\"",
        fixture.installed("meshd").display()
    )));
    let calls = fs::read_to_string(&fixture.log).unwrap();
    assert!(calls.contains("--user enable --now ndu-meshd.service"));
    success(fixture.install(&v2, &["--no-services"]));
    assert_eq!(fs::read_to_string(&unit).unwrap(), opt_in);
    assert_eq!(fs::read_to_string(&fixture.log).unwrap(), calls);
    failure(
        fixture.install(&legacy, &["--no-services"]),
        "Disable the installed meshd",
    );
    assert_eq!(fixture.linked_mesh_version(), "0.2.1");
    success(fixture.uninstall());
    assert_eq!(
        fs::read(fixture.installed("meshd")).unwrap(),
        b"pre-existing user file"
    );
    assert_eq!(sha256_file(&provider_data).unwrap(), history_digest);
    assert!(!unit.exists());
    assert!(
        fs::read_to_string(&fixture.log)
            .unwrap()
            .contains("--user disable --now ndu-meshd.service")
    );

    fs::write(&unit, format!("{opt_in}# locally edited\n")).unwrap();
    success(fixture.install(&v1, &["--replace", "--no-services"]));
    fs::remove_file(fixture.installed("meshd")).unwrap();
    fs::write(fixture.installed("meshd"), b"new user contents").unwrap();
    let manager_before = fs::read_to_string(&fixture.log).unwrap();
    success(fixture.uninstall());
    assert_eq!(
        fs::read(fixture.installed("meshd")).unwrap(),
        b"new user contents"
    );
    assert_eq!(
        fs::read_to_string(&unit).unwrap(),
        format!("{opt_in}# locally edited\n")
    );
    assert_eq!(fs::read_to_string(&fixture.log).unwrap(), manager_before);
    assert_eq!(sha256_file(&provider_data).unwrap(), history_digest);
}

#[test]
fn packaged_daemon_passes_eight_peer_loopback_fleet() {
    let fixture = Fixture::new("fleet");
    fixture.package();
    let release = fixture.write_release("fleet", "0.2.0", Bundle::Present);
    success(fixture.install(&release, &["--no-services"]));
    fixture.quiet_mesh();
    let result = success(
        fixture
            .command("python3")
            .arg("-B")
            .arg(Path::new(SOURCE).join("protocol/packaged_fleet.py"))
            .arg("run")
            .arg("--meshd")
            .arg(fixture.installed("meshd"))
            .arg("--runtime")
            .arg(&fixture.runtime)
            .output()
            .unwrap(),
    );
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        report["peer_telemetry"],
        serde_json::json!({"healthy":6,"recovered":1,"rejected":1})
    );
    assert_eq!(
        report["viewer_deliveries"],
        serde_json::json!({"ops-mon":4,"ops-man":10})
    );
    assert_eq!(
        report["meshd_sha256"],
        &sha256_file(&fixture.installed("meshd")).unwrap()[7..]
    );
    assert_eq!(
        report["healthy_peer_revisions"],
        serde_json::json!({"0.2.0":3,"0.2.1":3})
    );
    assert!(report["fixture_versions"].as_array().unwrap().len() >= 2);
    println!("{report}");
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "exports a signed disposable meshd fixture for isolated P08 trials"]
fn export_p08_signed_package() {
    let export = PathBuf::from(std::env::var_os("NDU_P08_EXPORT").expect("set NDU_P08_EXPORT"));
    fs::create_dir(&export).unwrap();
    let fixture = Fixture::new("p08-export");
    fixture.package();
    let release = fixture.write_release("p08", env!("CARGO_PKG_VERSION"), Bundle::Present);
    success(fixture.install(&release, &["--no-services"]));
    fixture.quiet_mesh();
    fs::copy(fixture.installed("meshd"), export.join("meshd")).unwrap();
    fs::copy(release.join("manifest.json"), export.join("manifest.json")).unwrap();
}

#[test]
fn p09_packaged_build_cli_and_ownership() {
    let fixture = Fixture::new("p09");
    let package = fixture.package();
    let legacy = fixture.write_release("legacy", "0.2.0", Bundle::Absent);
    let first = fixture.write_release_with_ndu("first", "0.2.1", Bundle::Absent, true);
    let next = fixture.write_release_with_ndu("next", "0.2.2", Bundle::Absent, true);
    let ssh_config = fixture.home.join(".ssh/config");
    fs::create_dir(ssh_config.parent().unwrap()).unwrap();
    fs::write(&ssh_config, "user-owned config").unwrap();
    success(fixture.install(&legacy, &["--no-services"]));
    let ndu = fixture.installed("ndu");
    assert!(!ndu.exists());
    success(fixture.install(&first, &["--no-services"]));
    assert!(ndu.exists(), "packaged ndu alias missing");
    assert!(
        String::from_utf8_lossy(
            &success(
                fixture
                    .command(&ndu)
                    .args(["build", "--help"])
                    .output()
                    .unwrap(),
            )
            .stdout
        )
        .contains("usage: ndu build")
    );
    let historical = fixture.installed("ndx-dev-utils");
    assert!(
        String::from_utf8_lossy(
            &success(fixture.command(&historical).arg("--help").output().unwrap(),).stdout
        )
        .contains("usage: ndx-dev-utils")
    );
    let worker = fixture.stubs.join("ndu-build-ssh");
    script(
        &worker,
        r#"printf '%s
' "$PWD" "$@" >&2
printf '{"status":"fixture"}
'
exit "${FIXTURE_STATUS:-0}""#,
    );
    for (task, code) in [("check", 0), ("test", 75), ("release", 124)] {
        let reply = fixture
            .command(&ndu)
            .current_dir(&fixture.root)
            .env("NDU_BUILD_WORKER", "worker-default")
            .env("FIXTURE_STATUS", code.to_string())
            .args(["build", task])
            .output()
            .unwrap();
        assert_eq!(reply.status.code(), Some(code));
        assert_eq!(reply.stdout, b"{\"status\":\"fixture\"}\n");
        assert_eq!(
            String::from_utf8_lossy(&reply.stderr),
            format!(
                "{}\nsubmit\nworker-default\n{task}\n",
                fixture.root.display()
            )
        );
    }
    let release = success(
        fixture
            .command(&ndu)
            .env("NDU_BUILD_WORKER", "other")
            .args([
                "build",
                "release",
                "--worker",
                "preferred",
                "--include",
                "src/file with spaces.rs",
                "--include",
                "src/extra.rs",
                "--artifact",
                "sample",
                "--output",
                "local out",
            ])
            .output()
            .unwrap(),
    );
    assert!(String::from_utf8_lossy(&release.stderr).contains(
        "\nsubmit\npreferred\nrelease\n--include\nsrc/file with spaces.rs\n--include\nsrc/extra.rs\n--artifact\nsample\n--output\nlocal out\n"));
    for args in [
        vec!["build", "check"],
        vec!["build", "check", "--worker", "-oProxyCommand=bad"],
        vec!["build", "check", "--worker", "bad;alias"],
        vec!["build", "build", "--worker", "fixture"],
        vec![
            "build",
            "test",
            "--worker",
            "fixture",
            "--artifact",
            "sample",
            "--output",
            "a",
        ],
        vec!["build", "release", "--worker", "fixture", "--output", "a"],
        vec![
            "build",
            "test",
            "--worker",
            "fixture",
            "--include",
            "../outside",
        ],
    ] {
        let rejected = fixture.command(&ndu).args(&args).output().unwrap();
        assert_eq!(rejected.status.code(), Some(2), "{args:?}");
        assert!(rejected.stdout.is_empty());
    }
    let missing = fixture
        .command(&ndu)
        .env("PATH", &fixture.root)
        .args(["build", "check", "--worker", "fixture"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Install the pinned client"));
    success(
        fixture
            .command(&historical)
            .arg("--rollback")
            .output()
            .unwrap(),
    );
    assert!(fs::symlink_metadata(&ndu).is_err());
    success(
        fixture
            .command(&historical)
            .arg("--rollback")
            .output()
            .unwrap(),
    );
    assert!(ndu.exists());
    success(fixture.install(&next, &["--no-services"]));
    assert!(ndu.exists());
    success(fixture.uninstall());
    assert!(fs::symlink_metadata(&ndu).is_err());
    assert_eq!(fs::read_to_string(ssh_config).unwrap(), "user-owned config");
    assert!(worker.exists());
    assert!(package.join("packaging-manifest.json").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn piped_bootstrap_uses_foreground_terminal_for_optional_setup() {
    let fixture = Fixture::new("piped-setup");
    fixture.package();
    let release = fixture.write_release_with_ndu("alpha", "0.2.0-alpha.6", Bundle::Present, true);
    let pin = hex::encode(SigningKey::from_bytes(&[41; 32]).verifying_key().to_bytes());
    // The production bootstrap changes to /. Its downloaded fixture switches
    // back to the signed local component assets without replacing stdin.
    let bootstrap_installer = fixture.stubs.join("bootstrap-installer");
    script(
        &bootstrap_installer,
        r#"cd "$NDU_TEST_RELEASE"
exec "$NDU_TEST_INSTALLER" "$@""#,
    );
    let digest = sha256_file(&bootstrap_installer).unwrap();
    fs::create_dir(fixture.home.join(".claude")).unwrap();
    script(
        &fixture.stubs.join("curl"),
        r#"while [ "$#" -gt 0 ]; do
    if [ "$1" = --output ]; then
        cp "$NDU_TEST_BOOTSTRAP" "$2"
        exit
    fi
    shift
done
exit 98"#,
    );
    script(
        &fixture.stubs.join("systemctl"),
        r#"printf '%s\n' "$*" >> "$P04_MANAGER_LOG"
case "$2:${3-}" in
    enable:--now)
        if [ "$4" = ndu-meshd.service ]; then : > "$HOME/mesh-active"; fi
        ;;
    is-active:--quiet|is-enabled:--quiet)
        if [ "$4" = ndu-meshd.service ]; then [ -f "$HOME/mesh-active" ]; fi
        ;;
    disable:--now)
        if [ "$4" = ndu-meshd.service ]; then rm -f "$HOME/mesh-active"; fi
        ;;
esac"#,
    );
    let output = fixture
        .command("python3")
        .args(["-B", "-c", include_str!("p04_tty.py")])
        .arg(Path::new(SOURCE).join("install.sh"))
        .current_dir(&release)
        .env("TMPDIR", &fixture.root)
        .env("SHELL", "/bin/bash")
        .env("TERM", "dumb")
        .env("NDU_TEST_INSTALLER", UPDATER)
        .env("NDU_TEST_BOOTSTRAP", bootstrap_installer)
        .env("NDU_TEST_RELEASE", release)
        .env("NDU_TEST_PIN", pin)
        .env("NDU_RELEASE_TAG", "v0.2.0-alpha.6")
        .env("NDU_INSTALLER_SHA256", digest.trim_start_matches("sha256:"))
        .output()
        .unwrap();
    success(output);
    let calls = fs::read_to_string(&fixture.log).unwrap();
    assert_eq!(
        calls
            .matches("--user enable --now ndu-meshd.service")
            .count(),
        2
    );
    assert!(calls.contains("--user is-active --quiet ndu-meshd.service"));
    assert!(fixture.home.join(".claude/skills/ndu/SKILL.md").is_file());
    let unit = fixture.home.join(".config/systemd/user/ndu-meshd.service");
    let contents = fs::read_to_string(&unit).unwrap();
    assert!(contents.contains("run --auto --persistent"));
    assert!(!contents.contains("--listen"));
}

#[cfg(target_os = "linux")]
#[test]
fn standalone_install_withdraws_managed_mesh_and_survives_refresh() {
    let fixture = Fixture::new("mesh-standalone");
    fixture.package();
    let release = fixture.write_release_with_ndu("suite", "0.2.0", Bundle::Present, true);
    let unit = fixture.home.join(".config/systemd/user/ndu-meshd.service");
    let marker = fixture.home.join(".config/ndu/mesh-disabled");
    let ndu = fixture.installed("ndu");

    success(fixture.install(&release, &["--quiet"]));
    assert!(unit.exists());
    success(fixture.install(&release, &["--standalone", "--quiet"]));
    assert!(marker.is_file());
    assert!(!unit.exists());
    let manager_calls = fs::read_to_string(&fixture.log).unwrap();
    assert!(manager_calls.contains("--user disable --now ndu-meshd.service"));

    success(fixture.install(&release, &["--quiet"]));
    let calls_after_refresh = fs::read_to_string(&fixture.log).unwrap();
    assert_eq!(
        calls_after_refresh
            .matches("--user enable --now ndu-meshd.service")
            .count(),
        1
    );
    let report = fixture
        .command(&ndu)
        .args(["mesh", "status", "--json"])
        .output()
        .unwrap();
    assert!(report.status.success());
    let status: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(status["policy"]["reason"], "user-disabled");
    assert_eq!(status["broker"]["state"], "stopped");

    let report = fixture
        .command(&ndu)
        .args(["mesh", "enable", "--json"])
        .output()
        .unwrap();
    assert!(report.status.success());
    assert!(!marker.exists());
    assert!(unit.exists());

    let report = fixture
        .command(&ndu)
        .args(["mesh", "status", "--json"])
        .env("NDU_MESH_DISABLED", "1")
        .output()
        .unwrap();
    assert!(report.status.success());
    let status: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(status["policy"]["reason"], "administratively-disabled");
}
