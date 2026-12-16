use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::channel::which_in_path;
use crate::manifest::{
    ActiveInstaller, ActiveManifest, ActiveMeshDaemon, ActiveTool, INSTALLER_PUBLISHER,
    SignedManifest, TOOL_REPOS, sha256_file, validate_asset_path, validate_digest,
    validate_manifest_full, validate_staging_target,
};

use crate::mesh_unit;

#[cfg(target_os = "linux")]
mod elf_compat;
mod progress;
mod release;

pub use progress::Progress;

pub const WIKI_URL: &str = "https://github.com/ndx-au/ndu/wiki";

const MARKS: [(u16, &str, &str); 3] = [
    (
        80,
        include_str!("../branding/v1/80-ascii.txt"),
        include_str!("../branding/v1/80-unicode.txt"),
    ),
    (
        48,
        include_str!("../branding/v1/48-ascii.txt"),
        include_str!("../branding/v1/48-unicode.txt"),
    ),
    (
        24,
        include_str!("../branding/v1/24-ascii.txt"),
        include_str!("../branding/v1/24-unicode.txt"),
    ),
];

fn print_mark(out: &mut (impl Write + AsRawFd), plain: bool) -> bool {
    if plain || env::var("TERM").as_deref() == Ok("dumb") {
        return false;
    }
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // TIOCGWINSZ succeeds only on a terminal and fills the initialized window size.
    if unsafe { libc::ioctl(out.as_raw_fd(), libc::TIOCGWINSZ, &mut size) } == -1 {
        return false;
    }
    let Some((_, ascii, unicode)) = MARKS.iter().find(|(width, _, _)| *width <= size.ws_col) else {
        return false;
    };
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|name| env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let language = locale.split(['_', '@', '.']).next().unwrap_or_default();
    let no_color = env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let mark = if no_color
        || matches!(language, "ja" | "ko" | "zh")
        || !locale.replace('-', "").contains("utf8")
    {
        ascii
    } else {
        unicode
    };
    out.write_all(mark.as_bytes())
        .and_then(|()| out.flush())
        .is_ok()
}

#[derive(Debug, Clone)]
pub struct Options {
    pub quiet: bool,
    pub plain: bool,
    pub replace: bool,
    pub force: bool,
    pub no_services: bool,
    pub standalone: bool,
    pub no_skills: bool,
    pub rollback: bool,
    pub uninstall: bool,
    pub manifest: Option<String>,
    pub validate_manifest: Option<String>,
    pub pinned_key: Option<String>,
    pub channel: String,
    pub version: Option<String>,
    pub visibility: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            quiet: false,
            plain: false,
            replace: false,
            force: false,
            no_services: false,
            standalone: false,
            no_skills: false,
            rollback: false,
            uninstall: false,
            manifest: None,
            validate_manifest: None,
            pinned_key: None,
            channel: env::var("NDU_CHANNEL").unwrap_or_default(),
            version: None,
            visibility: env::var("NDU_REPO_VISIBILITY").unwrap_or_else(|_| "public".to_string()),
        }
    }
}

pub fn home_dir() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())
}

pub fn target_host() -> Result<String, String> {
    let os = match env::consts::OS {
        "linux" => "linux",
        "macos" => "darwin",
        _ => return Err("Requires Linux, WSL 2 or macOS on x86_64 or arm64".to_string()),
    };
    let arch = match env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        _ => return Err("Requires Linux, WSL 2 or macOS on x86_64 or arm64".to_string()),
    };
    Ok(format!("{os}-{arch}"))
}

pub fn detect_wsl2() -> bool {
    if env::var_os("WSL_DISTRO_NAME").is_some() || env::var_os("WSL_INTEROP").is_some() {
        return true;
    }
    if let Ok(proc_ver) = fs::read_to_string("/proc/version") {
        let lower = proc_ver.to_lowercase();
        return lower.contains("microsoft") || lower.contains("wsl");
    }
    false
}

pub(crate) struct FileLock {
    file: File,
}

impl FileLock {
    pub(crate) fn acquire(path: &Path) -> Result<Self, String> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("Cannot open lock {}: {e}", path.display()))?;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
        if rc != 0 {
            return Err(format!("Failed to lock {}", path.display()));
        }
        Ok(Self { file })
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

fn atomic_symlink(target: &Path, link_path: &Path, temp_name: &str) -> Result<(), String> {
    let parent = link_path
        .parent()
        .ok_or_else(|| "Symlink has no parent".to_string())?;
    let pending = parent.join(temp_name);
    let _ = fs::remove_file(&pending);
    symlink(target, &pending)
        .map_err(|e| format!("Failed to create symlink {}: {e}", pending.display()))?;
    fs::rename(&pending, link_path)
        .map_err(|e| format!("Failed to replace {}: {e}", link_path.display()))
}

pub(crate) fn create_unique_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    let pid = std::process::id();
    for seq in 0..10000u32 {
        let candidate = parent.join(format!("{prefix}{pid}-{seq}"));
        match fs::create_dir(&candidate) {
            Ok(()) => {
                let _ = fs::set_permissions(&candidate, fs::Permissions::from_mode(0o700));
                return Ok(candidate);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create dir {}: {e}", candidate.display())),
        }
    }
    Err("Exhausted unique directory attempts".to_string())
}

pub fn http_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    if let Some(path_str) = url.strip_prefix("file://") {
        return fs::read(path_str).map_err(|e| format!("Cannot read {path_str}: {e}"));
    }
    if url.starts_with("https://") {
        // A retry must discard partial stdout before reading a new response.
        for attempt in 0..3 {
            let out = Command::new("curl")
                .args([
                    "-q",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--connect-timeout",
                    "15",
                    "--max-time",
                    "300",
                    "--",
                    url,
                ])
                .output()
                .map_err(|e| format!("Failed to execute curl: {e}"))?;
            if out.status.success() {
                return Ok(out.stdout);
            }
            if attempt == 2 || !matches!(out.status.code(), Some(6 | 7 | 18 | 28 | 52 | 55 | 56)) {
                return Err(format!("Download failed for {url} ({})", out.status));
            }
            std::thread::sleep(std::time::Duration::from_secs(1 << attempt));
        }
        unreachable!("the third attempt always returns");
    }
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("Unsupported URL scheme: {url}"))?;
    let (host_port, req_path) = match rest.split_once('/') {
        Some((hp, p)) => (hp, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let mut stream = TcpStream::connect(host_port)
        .map_err(|e| format!("Failed to connect to {host_port}: {e}"))?;
    let req = format!("GET {req_path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("HTTP write error: {e}"))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("HTTP read error: {e}"))?;

    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Malformed HTTP response (missing header terminator)".to_string())?;
    let headers = String::from_utf8_lossy(&raw[..header_end]);
    let body = &raw[header_end + 4..];

    let mut lines = headers.lines();
    let status_line = lines.next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status_code != 200 {
        return Err(format!("HTTP {status_code} for {url}"));
    }
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("Content-Length")
            && let Ok(expected) = v.trim().parse::<usize>()
            && body.len() != expected
        {
            return Err(format!(
                "Truncated download for {url}: expected {expected} bytes, got {}",
                body.len()
            ));
        }
    }
    Ok(body.to_vec())
}

fn gh_api_bytes(path: &str, accept_octets: bool) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("gh");
    cmd.env("GH_HOST", "github.com")
        .env("GH_PROMPT_DISABLED", "1")
        .args(["api", "--hostname", "github.com"]);
    if accept_octets {
        cmd.args(["-H", "Accept: application/octet-stream"]);
    }
    cmd.arg(path);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke gh: {e}"))?;
    if !out.status.success() {
        return Err(format!("gh api failed for {path}"));
    }
    Ok(out.stdout)
}

fn fetch_asset(
    source: &str,
    staging_root: &Path,
    filename: &str,
    expected_digest: &str,
    progress: &Progress,
) -> Result<PathBuf, String> {
    validate_asset_path(filename)?;
    validate_digest(expected_digest, filename)?;
    let dest = validate_staging_target(staging_root, &staging_root.join(filename))?;
    let remote = source.starts_with("http://")
        || source.starts_with("https://")
        || source.starts_with("repos/");
    let action = if remote { "Downloading" } else { "Reading" };
    let bytes = progress.activity(format_args!("{action} {filename}"), || {
        if source.starts_with("repos/") {
            gh_api_bytes(source, true)
        } else if remote || source.starts_with("file://") {
            http_get_bytes(source)
        } else {
            fs::read(source).map_err(|e| format!("Cannot read asset {source}: {e}"))
        }
    })?;
    progress.step(format_args!("{filename} received ({} bytes)", bytes.len()));

    let actual = progress.activity(format_args!("Verifying SHA-256 for {filename}"), || {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .map_err(|e| format!("Cannot create {}: {e}", dest.display()))?;
        file.write_all(&bytes)
            .map_err(|e| format!("Cannot write {}: {e}", dest.display()))?;
        drop(file);
        sha256_file(&dest)
    })?;
    if actual != expected_digest {
        return Err(format!("SHA-256 mismatch for {filename}"));
    }
    if !filename.ends_with(".whl") {
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
    }
    progress.step(format_args!("Verified {filename}"));
    Ok(dest)
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    id: u64,
    state: String,
    digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct AlphaVer(u64, u64, u64, u64);

fn parse_alpha_tag(tag: &str) -> Option<AlphaVer> {
    let rest = tag.strip_prefix('v')?;
    let (core, alpha) = rest.split_once("-alpha.")?;
    let mut nums = core.split('.');
    let maj = nums.next()?.parse().ok()?;
    let min = nums.next()?.parse().ok()?;
    let pat = nums.next()?.parse().ok()?;
    if nums.next().is_some() {
        return None;
    }
    let a = alpha.parse().ok()?;
    Some(AlphaVer(maj, min, pat, a))
}

type ReleaseAssets = BTreeMap<String, (String, String)>;

const NATIVE_TOOL_BINS: [(&str, &[&str]); 4] = [
    (
        "resource-cop",
        &[
            "rcop",
            "resource-copd",
            "resource-cop-ui",
            "resource-cop-tray",
        ],
    ),
    ("sleepi", &["sleepi"]),
    ("ops-mon", &["ops-mon"]),
    ("ops-man", &["ops-man"]),
];

const CONSOLIDATED_MARKER: &str = "ndu-consolidated-v1.json";

fn consolidated_assets(
    release: &GhRelease,
    host: &str,
) -> Result<(ReleaseAssets, BTreeMap<String, String>), String> {
    let mut files = ReleaseAssets::new();
    let mut versions = BTreeMap::new();
    for (repo, names) in NATIVE_TOOL_BINS {
        versions.insert(repo.to_string(), release.tag_name.clone());
        for name in names {
            record_release_asset(
                &mut files,
                "ndu",
                &release.assets,
                name,
                &format!("{name}-{host}"),
            )?;
        }
    }
    for name in ["ndx-dev-utils", "meshd"] {
        record_release_asset(
            &mut files,
            "ndu",
            &release.assets,
            name,
            &format!("{name}-{host}"),
        )?;
    }
    Ok((files, versions))
}

fn resolve_from_gh(
    host: &str,
    progress: &Progress,
) -> Result<(String, ReleaseAssets, BTreeMap<String, String>), String> {
    let membership_bytes = progress
        .activity("Checking private GitHub release access", || {
            gh_api_bytes("user/memberships/orgs/ndx-au", false)
        })
        .map_err(|_| {
            "Cannot verify ndx-au membership. Check gh auth status and read:org access.".to_string()
        })?;
    let membership: serde_json::Value = serde_json::from_slice(&membership_bytes)
        .map_err(|_| "Invalid membership JSON".to_string())?;
    if membership.get("state").and_then(|v| v.as_str()) != Some("active") {
        return Err("Active ndx-au membership required".to_string());
    }

    let release_rows = progress.activity("Fetching private NDU release metadata", || {
        gh_api_bytes("repos/ndx-au/ndu/releases?per_page=100", false)
    })?;
    let rows: Vec<GhRelease> = serde_json::from_slice(&release_rows)
        .map_err(|_| "Invalid NDU release JSON".to_string())?;
    let installer_name = format!("ndx-dev-utils-{host}");
    let pinned_tag = std::env::var("NDU_RELEASE_TAG").ok();
    let release = rows
        .iter()
        .filter(|release| {
            !release.draft
                && parse_alpha_tag(&release.tag_name).is_some()
                && pinned_tag
                    .as_ref()
                    .is_none_or(|tag| tag == &release.tag_name)
                && release.assets.iter().any(|asset| {
                    asset.state == "uploaded"
                        && (asset.name == installer_name || asset.name == CONSOLIDATED_MARKER)
                })
        })
        .max_by_key(|release| parse_alpha_tag(&release.tag_name))
        .ok_or_else(|| {
            if let Some(tag) = pinned_tag {
                format!("No native NDU installer release for {host} at {tag}")
            } else {
                format!("No native NDU installer release for {host}; retry after publication")
            }
        })?;
    if release
        .assets
        .iter()
        .any(|asset| asset.name == CONSOLIDATED_MARKER && asset.state == "uploaded")
    {
        let (files, versions) = consolidated_assets(release, host)?;
        return Ok((release.tag_name.clone(), files, versions));
    }

    let mut releases_by_repo: BTreeMap<&str, BTreeMap<String, Vec<GhAsset>>> = BTreeMap::new();
    for repo in TOOL_REPOS {
        let bytes = progress
            .activity(
                format_args!("Fetching private {repo} release metadata"),
                || gh_api_bytes(&format!("repos/ndx-au/{repo}/releases?per_page=100"), false),
            )
            .map_err(|_| format!("Check gh auth status and read access to ndx-au/{repo}"))?;
        let rows: Vec<GhRelease> = serde_json::from_slice(&bytes)
            .map_err(|_| format!("Invalid release JSON for {repo}"))?;
        let mut map = BTreeMap::new();
        for r in rows {
            if !r.draft && parse_alpha_tag(&r.tag_name).is_some() {
                map.insert(r.tag_name, r.assets);
            }
        }
        releases_by_repo.insert(repo, map);
    }

    let mut files = ReleaseAssets::new();
    let mut versions = BTreeMap::new();
    for (repo, names) in NATIVE_TOOL_BINS {
        let (tag, assets) = releases_by_repo[repo]
            .iter()
            .filter(|(_, assets)| {
                names.iter().all(|name| {
                    assets.iter().any(|asset| {
                        asset.state == "uploaded" && asset.name == format!("{name}-{host}")
                    })
                })
            })
            .max_by_key(|(tag, _)| parse_alpha_tag(tag))
            .ok_or_else(|| format!("No native release of {repo} for {host}"))?;
        versions.insert(repo.to_string(), tag.clone());
        for name in names {
            record_release_asset(&mut files, repo, assets, name, &format!("{name}-{host}"))?;
        }
    }
    record_release_asset(
        &mut files,
        "ndu",
        &release.assets,
        "ndx-dev-utils",
        &installer_name,
    )?;
    if release
        .assets
        .iter()
        .any(|asset| asset.state == "uploaded" && asset.name == format!("meshd-{host}"))
    {
        record_release_asset(
            &mut files,
            "ndu",
            &release.assets,
            "meshd",
            &format!("meshd-{host}"),
        )?;
    }
    Ok((release.tag_name.clone(), files, versions))
}

fn record_release_asset(
    files: &mut ReleaseAssets,
    repo: &str,
    assets: &[GhAsset],
    name: &str,
    expected_name: &str,
) -> Result<(), String> {
    let asset = assets
        .iter()
        .find(|asset| asset.state == "uploaded" && asset.name == expected_name)
        .ok_or_else(|| format!("Missing asset for {repo}/{expected_name}"))?;
    let digest = asset.digest.as_deref().unwrap_or_default();
    validate_digest(digest, &format!("{repo}/{expected_name}"))?;
    files.insert(
        name.to_string(),
        (
            format!("repos/ndx-au/{repo}/releases/assets/{}", asset.id),
            digest.to_string(),
        ),
    );
    Ok(())
}

fn confirm_replace(conflicts: &[PathBuf], opts: &Options, marked: bool) -> Result<bool, String> {
    let names: Vec<String> = conflicts
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let fallback = format!(
        "Existing commands in ~/.local/bin include {}. Run the installer with --replace to back them up and replace them.",
        names.join(", ")
    );
    if opts.quiet {
        return Err(fallback);
    }
    let tty_r = OpenOptions::new().read(true).open("/dev/tty");
    let tty_w = OpenOptions::new().write(true).open("/dev/tty");
    let (Ok(r_file), Ok(mut w_file)) = (tty_r, tty_w) else {
        return Err(fallback);
    };
    if !marked {
        print_mark(&mut w_file, opts.plain);
    }
    writeln!(
        w_file,
        "Found existing commands in ~/.local/bin\n  {}",
        names.join(", ")
    )
    .ok();
    writeln!(w_file, "Uninstall will restore the backups.").ok();
    let mut reader = BufReader::new(r_file);
    loop {
        write!(
            w_file,
            "Back up and replace these commands with the suite versions? [y/N] "
        )
        .ok();
        w_file.flush().ok();
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return Ok(false);
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "" | "n" | "no" => {
                writeln!(w_file, "Cancelled. Existing commands were left unchanged.").ok();
                return Ok(false);
            }
            _ => {
                writeln!(w_file, "Please enter y or n.").ok();
            }
        }
    }
}

fn run_manager(progress: &Progress, ctl: &[&str], args: &[&str], probe: bool) -> bool {
    let mut cmd = Command::new(ctl[0]);
    cmd.args(&ctl[1..]).args(args).stdout(Stdio::null());
    if probe {
        cmd.stderr(Stdio::null());
    }
    let command = ctl
        .iter()
        .chain(args)
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let result = progress.activity(format_args!("Running {command}"), || cmd.output());
    match result {
        Ok(output) => {
            if !output.stderr.is_empty() {
                let _ = io::stderr().lock().write_all(&output.stderr);
            }
            output.status.success()
        }
        Err(_) => false,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OwnedService {
    path: String,
    text: String,
}

fn unit_info(home: &Path, mac: bool, name: &str) -> (String, PathBuf) {
    let label = if mac {
        format!("au.ndx.dev-utils.{name}")
    } else {
        format!("ndx-{name}.service")
    };
    let path = if mac {
        home.join("Library/LaunchAgents")
            .join(format!("{label}.plist"))
    } else {
        let cfg = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        cfg.join("systemd/user").join(&label)
    };
    (label, path)
}

fn launch_agent(label: &str, executable: &Path, home: &Path, resource_cop: bool) -> String {
    let xml = |path: &Path| {
        path.to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let arguments = if resource_cop {
        "<string>--disable-governor</string>"
    } else {
        ""
    };
    let executable = xml(executable);
    let home = xml(home);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\n\
        <key>Label</key><string>{label}</string>\n\
        <key>ProgramArguments</key><array><string>{executable}</string>{arguments}</array>\n\
        <key>WorkingDirectory</key><string>{home}</string>\n\
        <key>RunAtLoad</key><true/>\n\
        <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>\n\
        </dict></plist>\n"
    )
}

fn read_services(registry: &Path) -> Result<BTreeMap<String, OwnedService>, String> {
    let owned = if registry.exists() {
        let txt =
            fs::read_to_string(registry).map_err(|e| format!("Cannot read services.json: {e}"))?;
        serde_json::from_str(&txt).map_err(|e| format!("Invalid services.json: {e}"))?
    } else {
        BTreeMap::new()
    };
    Ok(owned)
}

fn check_owned_services(home: &Path, owned: &BTreeMap<String, OwnedService>) -> Result<(), String> {
    let mac = env::consts::OS == "macos";
    for name in ["resource-copd", "sleepi"] {
        if let Some(entry) = owned.get(name) {
            let (_, path) = unit_info(home, mac, name);
            let is_sym = fs::symlink_metadata(&path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let changed = path.to_string_lossy() != entry.path
                || is_sym
                || (path.exists() && fs::read_to_string(&path).unwrap_or_default() != entry.text);
            if changed {
                return Err(format!(
                    "Service definition changed. Review and restore {} before retrying.",
                    path.display()
                ));
            }
        }
    }

    Ok(())
}

fn services(
    opts: &Options,
    progress: &Progress,
    root: &Path,
    changed: &BTreeSet<&str>,
    remove: bool,
) -> Result<(), String> {
    let home = home_dir()?;
    let mac = env::consts::OS == "macos";
    let uid = unsafe { libc::geteuid() };
    let domain = format!("gui/{uid}");
    let ctl: Vec<&str> = if mac {
        vec!["launchctl"]
    } else {
        vec!["systemctl", "--user"]
    };
    let registry = root.join("services.json");
    progress.step(format_args!(
        "Checking managed service definitions in {}",
        registry.display()
    ));
    let mut owned = read_services(&registry)?;
    if remove && owned.is_empty() {
        progress.step("No managed user services to remove");
        return Ok(());
    }
    let probe_args: Vec<&str> = if mac {
        vec!["print", &domain]
    } else {
        vec!["show-environment"]
    };
    let available = which_in_path(ctl[0]) && run_manager(progress, &ctl, &probe_args, true);
    if !available {
        if remove {
            return Err(
                "User service manager unavailable. Retry uninstall in a logged-in user session."
                    .to_string(),
            );
        }
        if !opts.quiet {
            println!(
                "No user service manager available. Run resource-copd --disable-governor and configured sleepi manually, or retry service setup in a logged-in user session."
            );
            if !home.join(".sleepi/config.json").is_file() {
                println!("Sleepi creates ~/.sleepi/config.json automatically on first run.");
            }
        }
        return Ok(());
    }

    let order = if remove {
        ["sleepi", "resource-copd"]
    } else {
        ["resource-copd", "sleepi"]
    };

    check_owned_services(&home, &owned)?;

    for name in order {
        let (label, path) = unit_info(&home, mac, name);
        progress.step(format_args!("Checking {label} at {}", path.display()));
        let is_owned = owned.contains_key(name);
        if !is_owned {
            if remove {
                continue;
            }
            if path.exists() || fs::symlink_metadata(&path).is_ok() {
                if !opts.quiet {
                    println!("Preserved existing {}", path.display());
                }
                continue;
            }
        }

        if remove {
            if mac {
                let target_dom = format!("{domain}/{label}");
                if run_manager(progress, &ctl, &["print", &target_dom], true)
                    && !run_manager(progress, &ctl, &["bootout", &target_dom], false)
                {
                    return Err(format!("Failed to unload {label}"));
                }
            } else if path.exists()
                && !run_manager(progress, &ctl, &["disable", "--now", &label], false)
            {
                return Err(format!("Failed to disable {label}"));
            }
            match fs::remove_file(&path) {
                Ok(()) => (),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => return Err(format!("Cannot remove {}: {error}", path.display())),
            }
            if !mac {
                run_manager(progress, &ctl, &["daemon-reload"], false);
            }
            owned.remove(name);
            let tmp = registry.with_extension("new");
            fs::write(&tmp, serde_json::to_string(&owned).unwrap()).ok();
            let _ = fs::rename(&tmp, &registry);
            println!("Removed user service {label}");
            continue;
        }

        if !is_owned && which_in_path("pgrep") {
            let uid_str = uid.to_string();
            if run_manager(progress, &["pgrep"], &["-u", &uid_str, "-x", name], true) {
                if !opts.quiet {
                    println!("Existing {name} process detected. Skipped duplicate setup.");
                }
                continue;
            }
        }

        let runtime = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if mac {
                    home.join(".local/share/resource-cop/run")
                } else {
                    PathBuf::from(format!("/run/user/{uid}"))
                }
            });

        if name == "sleepi" {
            let cfg = home.join(".sleepi/config.json");
            let valid_cfg = cfg.is_file()
                && fs::read_to_string(&cfg)
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
            if !valid_cfg {
                if !opts.quiet {
                    println!(
                        "Sleepi service deferred. First run creates {} if missing. Existing empty files are preserved.",
                        cfg.display()
                    );
                }
                continue;
            }
            let status = progress
                .activity(
                    format_args!("Validating Sleepi configuration at {}", cfg.display()),
                    || {
                        Command::new(root.join("current/sleepi"))
                            .arg("--validate-config")
                            .arg(&cfg)
                            .output()
                    },
                )
                .map_err(|e| format!("Sleepi configuration check failed: {e}"))?;
            if !status.status.success() {
                eprintln!(
                    "Sleepi setup deferred. Fix {} and rerun ndu update: {}",
                    cfg.display(),
                    String::from_utf8_lossy(&status.stderr).trim()
                );
                continue;
            }
        } else if !is_owned {
            let socket = runtime.join("resource-cop/daemon.sock");
            if socket.exists() {
                if !opts.quiet {
                    println!(
                        "Existing Resource Cop socket at {}. Skipped duplicate setup.",
                        socket.display()
                    );
                }
                continue;
            }
        }

        let refresh = changed.contains(name);
        let content = if mac {
            launch_agent(
                &label,
                &home.join(".local/bin").join(name),
                &home,
                name == "resource-copd",
            )
        } else {
            let extra = if name == "resource-copd" {
                " --disable-governor"
            } else {
                ""
            };
            format!(
                "[Unit]\nDescription=NDX {name}\n[Service]\nExecStart=\"%h/.local/bin/{name}\"{extra}\nRestart=on-failure\nRestartSec=10\n[Install]\nWantedBy=default.target\n"
            )
        };

        let is_new = !path.exists();
        let replace_placeholder = mac && path.exists() && owned.get(name).is_some_and(|entry| {
            entry.text == format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>{label}</string></dict></plist>\n"
            )
        });
        if replace_placeholder {
            let target = format!("{domain}/{label}");
            if run_manager(progress, &ctl, &["print", &target], true)
                && !run_manager(progress, &ctl, &["bootout", &target], false)
            {
                return Err(format!("Failed to unload {label}"));
            }
        }
        if is_new || replace_placeholder {
            progress.step(format_args!(
                "Writing user service definition {}",
                path.display()
            ));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
            }
            if replace_placeholder {
                let pending = path.with_extension("plist.new");
                fs::write(&pending, &content)
                    .and_then(|()| fs::rename(&pending, &path))
                    .map_err(|e| format!("Cannot replace {}: {e}", path.display()))?;
            } else {
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
                f.write_all(content.as_bytes())
                    .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
            }
            owned.insert(
                name.to_string(),
                OwnedService {
                    path: path.to_string_lossy().into_owned(),
                    text: content,
                },
            );
            let tmp = registry.with_extension("new");
            fs::write(&tmp, serde_json::to_string(&owned).unwrap())
                .map_err(|e| format!("Cannot save services.json: {e}"))?;
            fs::rename(&tmp, &registry)
                .map_err(|e| format!("Cannot replace services.json: {e}"))?;
            if !opts.quiet {
                println!("Created {}", path.display());
            }
        }

        if mac {
            let target_dom = format!("{domain}/{label}");
            let loaded = run_manager(progress, &ctl, &["print", &target_dom], true);
            if !loaded {
                if !run_manager(
                    progress,
                    &ctl,
                    &["bootstrap", &domain, &path.to_string_lossy()],
                    false,
                ) {
                    return Err(format!("Failed to bootstrap {label}"));
                }
            } else if refresh
                && !run_manager(progress, &ctl, &["kickstart", "-k", &target_dom], false)
            {
                return Err(format!("Failed to kickstart {label}"));
            }
            if !run_manager(progress, &ctl, &["print", &target_dom], false) {
                return Err(format!("Service {label} failed verification"));
            }
        } else {
            if is_new && !run_manager(progress, &ctl, &["daemon-reload"], false) {
                return Err("systemctl --user daemon-reload failed".to_string());
            }
            if !run_manager(progress, &ctl, &["--quiet", "enable", &label], false) {
                return Err(format!("Failed to enable {label}"));
            }
            if !refresh
                && !is_new
                && run_manager(progress, &ctl, &["is-active", "--quiet", &label], true)
            {
                progress.step(format_args!("{label} is already running"));
                continue;
            }
            let verb = if refresh && !is_new {
                "restart"
            } else {
                "start"
            };
            if !run_manager(progress, &ctl, &[verb, &label], false) {
                return Err(format!("Failed to {verb} {label}"));
            }
            if !run_manager(progress, &ctl, &["is-active", "--quiet", &label], false) {
                return Err(format!("Service {label} is not active"));
            }
        }
        if !opts.quiet {
            let action = if refresh && !is_new {
                "Restarted"
            } else {
                "Enabled"
            };
            let suffix = if name == "resource-copd" {
                " (observation only)"
            } else {
                ""
            };
            println!("{action} {label}{suffix}");
        }
    }

    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let pending = path.with_extension("next");
    fs::write(&pending, bytes)
        .and_then(|()| fs::rename(&pending, path))
        .map_err(|error| format!("Cannot save {}: {error}", path.display()))
}

fn swap_release(root: &Path, next: &Path, current_target: Option<&Path>) -> Result<(), String> {
    let current = root.join("current");
    let Some(current_target) = current_target else {
        return atomic_symlink(next, &current, ".next");
    };
    let previous = root.join("previous");
    let previous_target = match fs::read_link(&previous) {
        Ok(path) => Some(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Cannot inspect {}: {error}", previous.display())),
    };
    atomic_symlink(current_target, &previous, ".previous.next")?;
    if let Err(error) = atomic_symlink(next, &current, ".next") {
        let restored = if let Some(path) = previous_target {
            atomic_symlink(&path, &previous, ".previous.next")
        } else {
            fs::remove_file(&previous).map_err(|e| e.to_string())
        };
        if let Err(restore_error) = restored {
            return Err(format!(
                "{error}. Restoring previous failed: {restore_error}"
            ));
        }
        return Err(error);
    }
    Ok(())
}

fn is_managed_mesh_link(link: &Path, current: &Path) -> bool {
    fs::read_link(link).ok().as_ref() == Some(&current.join("meshd"))
}

fn check_mesh_can_be_removed(link: &Path) -> Result<(), String> {
    match mesh_unit::installed_unit_exists(link) {
        Ok(false) => Ok(()),
        Ok(true) => {
            Err("Disable the installed meshd before switching to a release without it.".into())
        }
        Err(error) => Err(format!("Cannot inspect meshd activation: {error}")),
    }
}

pub fn rollback(opts: &Options) -> Result<(), String> {
    let progress = Progress::new(opts.quiet, opts.plain);
    let home = home_dir()?;
    let root = home.join(".local/share/ndx-dev-utils");
    let current = root.join("current");
    let previous = root.join("previous");
    if !fs::symlink_metadata(&current)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
        || !fs::symlink_metadata(&previous)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    {
        return Err("No previous verified manifest available for rollback.".to_string());
    }
    let _lock = progress.activity("Acquiring the installation lock", || {
        FileLock::acquire(&root.join(".lock"))
    })?;
    progress.step("Checking the previous release");
    let managed_root = fs::canonicalize(&root)
        .map_err(|error| format!("Cannot inspect managed installation: {error}"))?;
    let curr_target =
        fs::canonicalize(&current).map_err(|_| "Current target is broken.".to_string())?;
    let prev_target = fs::canonicalize(&previous)
        .map_err(|_| "No previous verified manifest available for rollback.".to_string())?;
    if !prev_target.is_dir()
        || prev_target == curr_target
        || prev_target.parent() != Some(managed_root.as_path())
        || curr_target.parent() != Some(managed_root.as_path())
    {
        return Err("No previous verified manifest available for rollback.".to_string());
    }
    let manifest_path = prev_target.join("release.json");
    if !manifest_path.is_file() {
        return Err("Previous manifest is missing.".to_string());
    }
    let manifest = read_active_manifest(&manifest_path)?;
    validate_digest(&manifest.installer.digest, "installer")?;
    if progress.activity("Verifying previous ndx-dev-utils SHA-256", || {
        sha256_file(&prev_target.join("ndx-dev-utils"))
    })? != manifest.installer.digest
    {
        return Err("Previous manifest verification failed for ndx-dev-utils.".to_string());
    }
    for (repo, tool) in &manifest.tools {
        for (asset, dig) in &tool.hashes {
            validate_asset_path(asset)?;
            validate_digest(dig, &format!("{repo}/{asset}"))?;
            if progress.activity(format_args!("Verifying previous {asset} SHA-256"), || {
                sha256_file(&prev_target.join(asset))
            })? != *dig
            {
                return Err(format!(
                    "Previous manifest verification failed for {asset}."
                ));
            }
        }
    }
    let ndu_link = home.join(".local/bin/ndu");
    let owns_ndu = read_active_manifest(&curr_target.join("release.json"))
        .is_ok_and(|release| release.installer.ndu_command);
    let ndu_target = current.join("ndu");
    let managed_ndu = fs::read_link(&ndu_link).ok().as_ref() == Some(&ndu_target);
    if manifest.installer.ndu_command
        && fs::read_link(prev_target.join("ndu")).ok().as_deref()
            != Some(Path::new("ndx-dev-utils"))
    {
        return Err("Previous manifest verification failed for ndu command link.".into());
    }
    let mesh_link = home.join(".local/bin/meshd");
    let current_has_mesh = read_active_manifest(&curr_target.join("release.json"))
        .is_ok_and(|release| release.meshd.is_some());
    let managed_mesh_link = is_managed_mesh_link(&mesh_link, &current);
    let mut linked_mesh = false;
    let owns_automatic_mesh = mesh_unit::automatic_state(&mesh_link)
        .map_err(|error| format!("Cannot inspect managed mesh service. {error}"))?
        == "managed";
    let mut previous_automatic_mesh = false;
    if let Some(meshd) = &manifest.meshd {
        validate_digest(&meshd.digest, "meshd")?;
        if progress.activity("Verifying previous meshd SHA-256", || {
            sha256_file(&prev_target.join("meshd"))
        })? != meshd.digest
        {
            return Err("Previous manifest verification failed for meshd.".into());
        }
        previous_automatic_mesh = mesh_unit::supports_automatic(&prev_target.join("meshd"));
        if !managed_mesh_link {
            symlink(current.join("meshd"), &mesh_link)
                .map_err(|error| format!("Cannot restore managed meshd link: {error}"))?;
            linked_mesh = true;
        }
    } else if current_has_mesh && !owns_automatic_mesh {
        check_mesh_can_be_removed(&mesh_link)?;
    }
    let linked_ndu = manifest.installer.ndu_command && !managed_ndu;
    if linked_ndu && let Err(error) = symlink(&ndu_target, &ndu_link) {
        if linked_mesh {
            let _ = fs::remove_file(&mesh_link);
        }
        return Err(format!("Cannot restore managed ndu link: {error}"));
    }
    progress.step(format_args!(
        "Activating previous release at {}",
        prev_target.display()
    ));
    let suspend_mesh = owns_automatic_mesh && !previous_automatic_mesh;
    let activated = (|| {
        if suspend_mesh {
            mesh_unit::suspend_automatic(&mesh_link)
                .map_err(|error| format!("Cannot suspend the managed mesh service. {error}"))?;
        }
        swap_release(&root, &prev_target, Some(&curr_target))
    })();
    if let Err(error) = activated {
        if suspend_mesh && mesh_unit::disabled_reason().is_none() {
            let _ = mesh_unit::enable_automatic(&mesh_link, false);
        }
        if linked_ndu {
            let _ = fs::remove_file(&ndu_link);
        }
        if linked_mesh {
            let _ = fs::remove_file(&mesh_link);
        }
        return Err(error);
    }
    if current_has_mesh && manifest.meshd.is_none() && managed_mesh_link {
        fs::remove_file(&mesh_link)
            .map_err(|error| format!("Cannot remove old meshd link: {error}"))?;
    }
    if owns_ndu && !manifest.installer.ndu_command && managed_ndu {
        fs::remove_file(&ndu_link)
            .map_err(|error| format!("Cannot remove old ndu link: {error}"))?;
    }
    if owns_automatic_mesh && previous_automatic_mesh && mesh_unit::disabled_reason().is_none() {
        configure_mesh(&mesh_link, true, opts.quiet);
    }
    if !opts.quiet {
        if !previous_automatic_mesh && (current_has_mesh || manifest.meshd.is_some()) {
            println!(
                "The restored release uses legacy mesh behavior. Automatic participation is unavailable."
            );
        }
        println!("Rolled back to {}", prev_target.display());
    }
    Ok(())
}

pub fn uninstall(opts: &Options) -> Result<(), String> {
    let progress = Progress::new(opts.quiet, opts.plain);
    let home = home_dir()?;
    let root = home.join(".local/share/ndx-dev-utils");
    let current = root.join("current");
    let bindir = home.join(".local/bin");
    if !fs::symlink_metadata(&current)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        println!("No managed installation found.");
        return Ok(());
    }
    let is_tty = unsafe { libc::isatty(libc::STDIN_FILENO) == 1 };
    let answer = if !is_tty {
        let mut line = String::new();
        io::stdin().read_line(&mut line).ok();
        line.trim().to_ascii_lowercase()
    } else {
        print!(
            "Remove NDX developer utilities from {} and restore backups? [y/N] ",
            bindir.display()
        );
        io::stdout().flush().ok();
        let mut line = String::new();
        io::stdin().read_line(&mut line).ok();
        line.trim().to_ascii_lowercase()
    };
    if answer != "y" && answer != "yes" {
        println!("Cancelled.");
        return Ok(());
    }

    let _lock = progress.activity("Acquiring the installation lock", || {
        FileLock::acquire(&root.join(".lock"))
    })?;
    let mesh_link = bindir.join("meshd");
    let ndu_link = bindir.join("ndu");
    let active = read_active_manifest(&current.join("release.json")).ok();
    let owns_ndu = active
        .as_ref()
        .is_some_and(|manifest| manifest.installer.ndu_command);
    let owns_mesh = active
        .as_ref()
        .is_some_and(|manifest| manifest.meshd.is_some());
    if owns_mesh || mesh_unit::automatic_state(&mesh_link).is_ok_and(|state| state == "managed") {
        progress
            .activity("Checking for an installed meshd service to remove", || {
                mesh_unit::disable_installed_unit(&mesh_link)
            })
            .map_err(|error| format!("Cannot disable the installed meshd: {error}"))?;
    }
    services(opts, &progress, &root, &BTreeSet::new(), true)?;

    progress.step(format_args!(
        "Removing managed command links from {} and restoring backups",
        bindir.display()
    ));
    let backups_path = root.join("backups.json");
    let saved: BTreeMap<String, String> = if backups_path.exists() {
        serde_json::from_str(&fs::read_to_string(&backups_path).unwrap_or_default())
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };

    if bindir.is_dir()
        && let Ok(entries) = fs::read_dir(&bindir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path == mesh_link {
                if owns_mesh && is_managed_mesh_link(&mesh_link, &current) {
                    fs::remove_file(&mesh_link)
                        .map_err(|error| format!("Cannot remove managed meshd link: {error}"))?;
                }
                continue;
            }
            if path == ndu_link {
                if owns_ndu && fs::read_link(&path).ok() == Some(current.join("ndu")) {
                    fs::remove_file(&path)
                        .map_err(|error| format!("Cannot remove managed ndu link: {error}"))?;
                }
                continue;
            }
            if let Ok(meta) = fs::symlink_metadata(&path)
                && meta.file_type().is_symlink()
                && let Ok(target) = fs::read_link(&path)
                && target.starts_with(&current)
            {
                let _ = fs::remove_file(&path);
            }
        }
    }

    let mut parents = Vec::new();
    for (name, src_str) in &saved {
        let src = PathBuf::from(src_str);
        if fs::symlink_metadata(&src).is_ok() {
            if let Some(p) = src.parent() {
                parents.push(p.to_path_buf());
            }
            let dest = bindir.join(name);
            if (dest == mesh_link || dest == ndu_link) && fs::symlink_metadata(&dest).is_ok() {
                eprintln!(
                    "Preserved {}; its backup remains at {}.",
                    dest.display(),
                    src.display()
                );
                continue;
            }
            let _ = fs::rename(&src, &dest);
        }
    }
    for p in parents {
        if p.is_dir() {
            let _ = fs::remove_dir(&p);
        }
    }
    progress.step(format_args!(
        "Removing staged releases from {}",
        root.display()
    ));
    let _ = fs::remove_file(&backups_path);
    let _ = fs::remove_file(root.join("services.json"));
    let _ = fs::remove_file(root.join("previous"));
    let _ = fs::remove_file(&current);
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.file_name().and_then(|n| n.to_str()) != Some("run") {
                let _ = fs::remove_dir_all(&p);
            }
        }
    }
    let _ = fs::remove_file(root.join(".lock"));
    let _ = fs::remove_dir(root.join("run"));
    let _ = fs::remove_dir(&root);
    println!("Uninstalled NDX developer utilities. Application settings and history retained.");
    Ok(())
}

pub fn check(opts: &Options) -> Result<(String, Option<String>), String> {
    let progress = Progress::new(opts.quiet, opts.plain);
    let host = target_host()?;
    let release = release::resolve(opts, &host, &progress)?;
    let active_path = home_dir()?.join(".local/share/ndx-dev-utils/current/release.json");
    progress.step(format_args!("Checking installed release for {host}"));
    let installed = if active_path.exists() {
        let active = read_active_manifest(&active_path)?;
        Some(format!(
            "v{}",
            active.installer.version.trim_start_matches('v')
        ))
    } else {
        None
    };
    Ok((release.tag, installed))
}

fn configure_mesh(executable: &Path, changed: bool, quiet: bool) {
    if !mesh_unit::supports_automatic(executable) {
        if let Err(error) = mesh_unit::suspend_automatic(executable) {
            eprintln!("ndu: Could not suspend the managed mesh service. {error}");
        }
        if !quiet {
            println!("This release uses legacy mesh behavior. Run ndu mesh status for details.");
        }
        return;
    }
    match mesh_unit::enable_automatic(executable, changed) {
        Ok(()) if !quiet => {
            println!("Mesh user service is active. Run ndu mesh status for readiness.")
        }
        Ok(()) => {}
        Err(error) => eprintln!(
            "ndu: Mesh service unavailable. {error}. Ops Mon can start an ephemeral broker when no compatible service is running."
        ),
    }
}

pub fn install(opts: &Options) -> Result<(), String> {
    let marked = !opts.quiet && print_mark(&mut io::stdout().lock(), opts.plain);
    let progress = Progress::new(opts.quiet, opts.plain);
    let host = target_host()?;
    let home = home_dir()?;
    let root = home.join(".local/share/ndx-dev-utils");
    let current = root.join("current");
    let bindir = home.join(".local/bin");

    let release::Release {
        tag,
        files,
        manifest: manifest_opt,
        pin,
        versions: resolved_versions,
        public_channel,
    } = release::resolve(opts, &host, &progress)?;
    let installer_publisher = manifest_opt
        .as_ref()
        .map(|m| m.installer.publisher.clone())
        .unwrap_or_else(|| INSTALLER_PUBLISHER.to_string());

    progress.step(format_args!("Preparing installation at {}", root.display()));
    fs::create_dir_all(&root).map_err(|e| format!("Cannot create {}: {e}", root.display()))?;
    let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
    fs::create_dir_all(&bindir).map_err(|e| format!("Cannot create {}: {e}", bindir.display()))?;

    let _lock = progress.activity("Acquiring the installation lock", || {
        FileLock::acquire(&root.join(".lock"))
    })?;
    progress.step("Checking the current release and command links");

    let old_opt = match fs::symlink_metadata(&current) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Some(read_active_manifest(&current.join("release.json"))?)
        }
        Ok(_) => {
            return Err(format!(
                "Expected a managed release link at {}",
                current.display()
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Cannot inspect {}: {error}", current.display())),
    };
    if let Some(signed) = &manifest_opt {
        progress.activity(
            "Checking release compatibility with the current installation",
            || validate_manifest_full(signed, pin.as_deref(), old_opt.as_ref()),
        )?;
    }
    let mesh_link = bindir.join("meshd");
    let removing_mesh =
        old_opt.as_ref().is_some_and(|state| state.meshd.is_some()) && !files.contains_key("meshd");
    if removing_mesh {
        check_mesh_can_be_removed(&mesh_link)?;
    }
    if let Some(old) = &old_opt
        && let (Some(old_a), Some(new_a)) = (
            parse_alpha_tag(&old.installer.version),
            parse_alpha_tag(&tag),
        )
        && old_a > new_a
    {
        return Err("Refusing to downgrade the installed alpha".to_string());
    }

    let inst_digest = files
        .get("ndx-dev-utils")
        .map(|(_, d)| d.clone())
        .unwrap_or_else(|| "sha256:".to_string() + &"0".repeat(64));

    let mut active_tools = BTreeMap::new();
    for repo in TOOL_REPOS {
        let mut hashes = BTreeMap::new();
        let expected_bins: &[&str] = match repo {
            "resource-cop" => &[
                "rcop",
                "resource-copd",
                "resource-cop-ui",
                "resource-cop-tray",
            ],
            "ops-mon" => &["ops-mon"],
            "sleepi" => &["sleepi"],
            "ops-man" => &["ops-man"],
            _ => &[],
        };
        for bin in expected_bins {
            if let Some((_, dig)) = files.get(*bin) {
                hashes.insert((*bin).to_string(), dig.clone());
            }
        }
        let ver = manifest_opt
            .as_ref()
            .and_then(|m| m.tools.get(repo))
            .map(|t| t.version.clone())
            .or_else(|| resolved_versions.get(repo).cloned())
            .unwrap_or_else(|| tag.clone());
        active_tools.insert(
            repo.to_string(),
            ActiveTool {
                version: ver,
                publisher: if public_channel.is_some()
                    || (!hashes.is_empty()
                        && hashes
                            .keys()
                            .all(|name| files[name].0.starts_with("repos/ndx-au/ndu/")))
                {
                    INSTALLER_PUBLISHER.to_string()
                } else {
                    format!("ndx-au/{repo}")
                },
                hashes,
            },
        );
    }

    let ndu_command = manifest_opt
        .as_ref()
        .is_none_or(|m| m.installer.ndu_command == Some(true));
    let active_state = ActiveManifest {
        schema: 2,
        host: host.clone(),
        installer: ActiveInstaller {
            ndu_command,
            version: manifest_opt
                .as_ref()
                .map(|m| m.installer.version.clone())
                .unwrap_or_else(|| tag.clone()),
            publisher: installer_publisher,
            digest: inst_digest,
        },
        tools: active_tools,
        meshd: manifest_opt
            .as_ref()
            .and_then(|manifest| manifest.meshd.as_ref())
            .map(|meshd| ActiveMeshDaemon {
                version: meshd.version.clone(),
                digest: files["meshd"].1.clone(),
            })
            .or_else(|| {
                files.get("meshd").map(|(_, digest)| ActiveMeshDaemon {
                    version: tag.clone(),
                    digest: digest.clone(),
                })
            }),
    };

    let mut names: Vec<String> = files
        .keys()
        .filter(|n| !n.ends_with(".whl"))
        .cloned()
        .collect();
    if ndu_command {
        names.push("ndu".into());
    }
    if !names.contains(&"resource-cop".to_string()) {
        names.push("resource-cop".to_string());
    }
    if !names.contains(&"sleepi".to_string()) {
        names.push("sleepi".to_string());
    }

    let mut missing = Vec::new();
    let mut conflicts = Vec::new();
    for name in &names {
        let link = bindir.join(name);
        let is_managed = fs::symlink_metadata(&link)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
            && fs::read_link(&link).ok() == Some(current.join(name));
        if is_managed {
            continue;
        }
        if fs::symlink_metadata(&link).is_ok() {
            conflicts.push(link.clone());
        }
        missing.push(link);
    }

    let consent_needed = !conflicts.is_empty() && !opts.replace;
    if !opts.quiet {
        println!("Selected {tag} for {host}.");
    }

    for path in &conflicts {
        let meta = fs::symlink_metadata(path)
            .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
        if !meta.file_type().is_symlink() && !meta.is_file() {
            return Err(format!(
                "Cannot replace {}. Move it aside and retry.",
                path.display()
            ));
        }
    }
    if consent_needed && !confirm_replace(&conflicts, opts, marked)? {
        return Ok(());
    }

    let same_manifest = old_opt.as_ref() == Some(&active_state);
    let all_exec = names.iter().all(|n| {
        let p = current.join(n);
        p.exists()
            && fs::metadata(&p)
                .map(|m| (m.permissions().mode() & 0o111) != 0)
                .unwrap_or(false)
    });
    let reusable: BTreeSet<_> = files
        .iter()
        .filter(|(name, (_, digest))| {
            let path = current.join(name);
            fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file())
                && progress
                    .activity(
                        format_args!("Checking installed SHA-256 for {name}"),
                        || sha256_file(&path),
                    )
                    .is_ok_and(|hash| hash == *digest)
        })
        .map(|(name, _)| name.as_str())
        .collect();
    let all_hashes = reusable.len() == files.len();
    let ndu_target = current.join("ndu");
    let ndu_link = bindir.join("ndu");
    let alias_intact = !ndu_command
        || fs::read_link(&ndu_target).ok().as_deref() == Some(Path::new("ndx-dev-utils"));
    let channel_intact = public_channel.is_none_or(|channel| {
        fs::read_to_string(current.join("channel")).is_ok_and(|saved| saved == channel)
    });
    let refresh = opts.force
        || !same_manifest
        || !all_exec
        || !all_hashes
        || !alias_intact
        || !channel_intact;

    if !refresh {
        progress.step(format_args!(
            "All {} installed files verified. No downloads needed",
            files.len()
        ));
    }
    let mut folder: Option<PathBuf> = None;
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut linked: Vec<PathBuf> = Vec::new();
    let prev_target = fs::canonicalize(&current).ok();

    let mut backup_dir = None;
    let backups_path = root.join("backups.json");
    let mut original_backups = None;
    let mut backups_written = false;
    let stage_result: Result<(), String> = (|| {
        if refresh {
            let stage_dir = create_unique_dir(&root, &format!("{tag}-"))?;
            folder = Some(stage_dir.clone());
            progress.step(format_args!(
                "Staging {} files for {tag} in {}",
                files.len(),
                stage_dir.display()
            ));
            for (name, (src, dig)) in &files {
                if !opts.force && reusable.contains(name.as_str()) {
                    let staged = validate_staging_target(&stage_dir, &stage_dir.join(name))?;
                    let bytes = progress
                        .activity(format_args!("Reusing installed {name}"), || {
                            fs::copy(current.join(name), &staged)
                        })
                        .map_err(|e| format!("Failed to reuse {name}: {e}"))?;
                    let actual = progress.activity(
                        format_args!("Verifying SHA-256 for reused {name} ({bytes} bytes)"),
                        || sha256_file(&staged),
                    )?;
                    if actual != *dig {
                        return Err(format!("SHA-256 mismatch for reused {name}"));
                    }
                    progress.step(format_args!("Verified reused {name}"));
                    if !name.ends_with(".whl") {
                        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
                            .map_err(|e| format!("Cannot make {name} executable: {e}"))?;
                    }
                } else {
                    fetch_asset(src, &stage_dir, name, dig, &progress)?;
                }
                #[cfg(target_os = "linux")]
                if public_channel.is_some() {
                    progress.activity(
                        format_args!("Checking Linux compatibility for {name}"),
                        || elf_compat::check(&stage_dir.join(name)),
                    )?;
                }
            }
            if files.contains_key("rcop") {
                symlink("rcop", stage_dir.join("resource-cop"))
                    .map_err(|e| format!("Failed to symlink resource-cop: {e}"))?;
            }
            if ndu_command {
                symlink("ndx-dev-utils", stage_dir.join("ndu"))
                    .map_err(|e| format!("Failed to symlink ndu: {e}"))?;
            }
            if let Some(channel) = public_channel {
                fs::write(stage_dir.join("channel"), channel)
                    .map_err(|e| format!("Failed to write release channel: {e}"))?;
            }
            fs::write(
                stage_dir.join("release.json"),
                serde_json::to_string(&active_state).unwrap(),
            )
            .map_err(|e| format!("Failed to write release.json: {e}"))?;
        }

        // Reject edited managed units before moving commands or switching current.
        // Check again during service setup in case an edit races activation.
        if !opts.no_services {
            check_owned_services(&home, &read_services(&root.join("services.json"))?)?;
        }

        if !conflicts.is_empty() {
            progress.step(format_args!(
                "Backing up {} conflicting commands",
                conflicts.len()
            ));
            original_backups = match fs::read(&backups_path) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(format!("Cannot read backups.json: {error}")),
            };
            let mut saved: BTreeMap<String, String> = if let Some(bytes) = &original_backups {
                serde_json::from_slice(bytes).map_err(|e| format!("Invalid backups.json: {e}"))?
            } else {
                BTreeMap::new()
            };
            if conflicts
                .iter()
                .any(|p| saved.contains_key(&p.file_name().unwrap().to_string_lossy().into_owned()))
            {
                return Err(
                    "Prior backups exist. Move conflicting commands aside and retry.".to_string(),
                );
            }
            let bdir = create_unique_dir(&bindir, ".ndx-backup-")?;
            backup_dir = Some(bdir.clone());
            for link in &conflicts {
                let dest = bdir.join(link.file_name().unwrap());
                fs::rename(link, &dest)
                    .map_err(|e| format!("Failed to backup {}: {e}", link.display()))?;
                saved.insert(
                    link.file_name().unwrap().to_string_lossy().into_owned(),
                    dest.to_string_lossy().into_owned(),
                );
                moved.push((dest, link.clone()));
            }
            atomic_write(&backups_path, &serde_json::to_vec(&saved).unwrap())?;
            backups_written = true;
        }

        for link in &missing {
            progress.step(format_args!("Linking {}", link.display()));
            let target_file = current.join(link.file_name().unwrap());
            symlink(&target_file, link)
                .map_err(|e| format!("Failed to link {}: {e}", link.display()))?;
            linked.push(link.clone());
        }

        if let Some(ref fdir) = folder {
            progress.step(format_args!("Activating {tag} at {}", current.display()));
            swap_release(&root, fdir, prev_target.as_deref().filter(|p| p.is_dir()))?;
        }

        Ok(())
    })();

    if let Err(error) = stage_result {
        progress.step("Activation failed. Cleaning up staging and restoring command links");
        for link in linked {
            let _ = fs::remove_file(link);
        }
        for (src, dest) in moved {
            fs::rename(&src, &dest).map_err(|restore_error| {
                format!(
                    "{error}. Cannot restore {} from {}: {restore_error}",
                    dest.display(),
                    src.display()
                )
            })?;
        }
        if let Some(dir) = backup_dir {
            let _ = fs::remove_dir(dir);
        }
        if let Some(fdir) = folder
            && fs::canonicalize(&current).ok() != fs::canonicalize(&fdir).ok()
        {
            let _ = fs::remove_dir_all(fdir);
        }
        if backups_written {
            if let Some(bytes) = original_backups {
                atomic_write(&backups_path, &bytes)?;
            } else {
                fs::remove_file(&backups_path)
                    .map_err(|e| format!("Cannot restore backup registry: {e}"))?;
            }
        }
        return Err(error);
    }

    if !ndu_command
        && old_opt
            .as_ref()
            .is_some_and(|state| state.installer.ndu_command)
        && fs::read_link(&ndu_link).ok().as_ref() == Some(&ndu_target)
    {
        fs::remove_file(&ndu_link)
            .map_err(|error| format!("Cannot remove old ndu link: {error}"))?;
    }
    if removing_mesh && is_managed_mesh_link(&mesh_link, &current) {
        fs::remove_file(&mesh_link)
            .map_err(|error| format!("Cannot remove old meshd link: {error}"))?;
    }

    if !opts.quiet {
        if let Some(bdir) = backup_dir {
            println!("Backups in {}", bdir.display());
        }
        if let Some(fdir) = folder {
            println!("Activated {}", fdir.display());
        }
        if !missing.is_empty() {
            let list: Vec<String> = missing
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            println!("Linked {}", list.join(", "));
        }
        println!(
            "{tag} {host} — {}",
            if refresh {
                "verified native binaries with SHA-256"
            } else {
                "already current"
            }
        );
        println!("{} — {}", bindir.display(), names.join(", "));
        if !env::var_os("PATH")
            .is_some_and(|path| env::split_paths(&path).any(|entry| entry == bindir))
        {
            println!(
                "Add ~/.local/bin to your shell PATH to run ndu and the installed tools by name."
            );
        }
        println!("Uninstall with ~/.local/bin/ndx-dev-utils -rm");
    }

    if opts.standalone {
        mesh_unit::set_user_disabled(true)
            .map_err(|error| format!("Cannot save standalone mesh preference. {error}"))?;
        if !opts.no_services {
            mesh_unit::disable_automatic(&mesh_link)
                .map_err(|error| format!("Cannot disable the managed mesh broker. {error}"))?;
        }
    }
    if !opts.no_services {
        if files.contains_key("meshd") && mesh_unit::disabled_reason().is_none() {
            if !opts.quiet {
                println!(
                    "Mesh shares aggregate readings with eligible tailnet peers automatically. LAN sharing requires separate approval."
                );
                println!(
                    "A managed user service stays available after viewers exit. Disable automatic participation with ~/.local/bin/ndu mesh disable."
                );
            }
            configure_mesh(&mesh_link, refresh, opts.quiet);
        }
        let changed_services = ["resource-copd", "sleepi"]
            .into_iter()
            .filter(|name| files.contains_key(*name) && (opts.force || !reusable.contains(name)))
            .collect();
        services(opts, &progress, &root, &changed_services, false)?;
    } else if !opts.quiet {
        println!("Service setup skipped");
    }

    if !opts.no_skills {
        progress.step("Checking opted-in agent skills for updates");
        crate::skills::refresh_installed(&home, &current, opts.quiet)?;
    } else {
        progress.step("Agent skill refresh skipped");
    }
    if refresh {
        let reused = if opts.force { 0 } else { reusable.len() };
        let fetched = files.len() - reused;
        progress.step(format_args!(
            "Finished {tag} on {host}. Fetched {fetched} and reused {reused} release files"
        ));
    }
    if !opts.quiet {
        println!("Inspect installation   ~/.local/bin/ndu doctor");
        println!("Explore read-only demo ~/.local/bin/ops-man tui --fixture demo");
        println!("Set up or retry user services   ~/.local/bin/ndu update");
        println!();
        println!("Mesh networking");
        println!("  TCP 43111    Telemetry");
        println!("  UDP 5353     LAN discovery (mDNS)");
        println!();
        println!("  Your firewall may require permission for meshd.");
        println!("  Only enable sharing on trusted networks.");
        println!();
        println!("  Check connectivity: ~/.local/bin/ndu mesh status");
        println!("  Run diagnostics:    ~/.local/bin/ndu doctor");
    }
    Ok(())
}

pub fn read_active_manifest(path: &Path) -> Result<ActiveManifest, String> {
    let txt =
        fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StoredManifest {
        Current(ActiveManifest),
        Alpha3 {
            tag: String,
            host: String,
            hashes: BTreeMap<String, String>,
        },
    }

    match serde_json::from_str(&txt).map_err(|e| format!("Invalid active manifest: {e}"))? {
        StoredManifest::Current(manifest) => Ok(manifest),
        StoredManifest::Alpha3 {
            tag,
            host,
            mut hashes,
        } => {
            if tag != "v0.1.0-alpha.3" {
                return Err("Unsupported legacy installation manifest version".into());
            }
            let digest = hashes
                .remove("ndx-dev-utils")
                .ok_or("Legacy installer digest is missing")?;
            // Rollback verifies the historical release artifacts and reuses the original
            // installation directory, including its virtual environment and launcher link.
            let tools = BTreeMap::from([(
                "legacy".to_string(),
                ActiveTool {
                    version: tag.clone(),
                    publisher: "ndx-au/ops-man".to_string(),
                    hashes,
                },
            )]);
            Ok(ActiveManifest {
                schema: 1,
                host,
                installer: ActiveInstaller {
                    ndu_command: false,
                    version: tag,
                    publisher: "ndx-au/ops-man".to_string(),
                    digest,
                },
                tools,
                meshd: None,
            })
        }
    }
}
