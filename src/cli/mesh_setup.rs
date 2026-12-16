use super::terminal;
use ndx_dev_utils::mesh_unit;
use ndx_dev_utils::updater::{Options, home_dir};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Decisions = BTreeMap<String, String>;
const LIMIT: u64 = 16_384;

fn installed() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".local/share/ndx-dev-utils/current/meshd"))
}

fn alias() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".local/bin/meshd"))
}

fn daemon(executable: &Path, arguments: &[&str]) -> Result<Value, String> {
    let output = Command::new(executable)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Cannot run meshd {}. {error}", arguments.join(" ")))?;
    if !output.status.success() {
        return Err(format!(
            "meshd {} failed. {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Invalid meshd response. {error}"))
}

fn valid_scope(scope: &str) -> bool {
    scope.len() == 64
        && scope
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn current_scope(executable: &Path) -> Result<Option<String>, String> {
    Ok(daemon(executable, &["lan-scope"])?["scope"]
        .as_str()
        .filter(|scope| valid_scope(scope))
        .map(str::to_owned))
}

fn decision_path() -> io::Result<PathBuf> {
    Ok(mesh_unit::config_dir()?.join("mesh-lan.json"))
}

fn open_private(path: &Path, create: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(create)
        .create(create)
        .mode(0o600)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    let metadata = file.metadata()?;
    // SAFETY: geteuid has no preconditions.
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o7777 != 0o600
    {
        return Err(io::Error::other("Unsafe mesh LAN configuration file"));
    }
    Ok(file)
}

fn decisions(path: &Path) -> io::Result<Decisions> {
    let file = match open_private(path, false) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Decisions::new()),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other("Mesh LAN configuration is too large"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

fn update(
    path: &Path,
    scope: &str,
    action: &str,
    only_undecided: bool,
    current: bool,
) -> io::Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let lock = open_private(&parent.join("mesh-lan.lock"), true)?;
    // SAFETY: lock is a valid file descriptor scoped to this transaction.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut saved = decisions(path)?;
    if !current && !saved.contains_key(scope) {
        return Err(io::Error::other("LAN scope is neither current nor saved"));
    }
    if only_undecided && saved.contains_key(scope) {
        return Ok(());
    }
    if action == "forget" {
        saved.remove(scope);
    } else {
        saved.insert(scope.to_string(), action.to_string());
    }
    let bytes = serde_json::to_vec(&saved).map_err(io::Error::other)?;
    if bytes.len() as u64 > LIMIT {
        return Err(io::Error::other(
            "Mesh LAN configuration is too large. Forget a saved scope first.",
        ));
    }
    let temporary = path.with_extension(format!("pending-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    let _ = fs::remove_file(temporary);
    result
}

pub fn offer(options: &Options) -> Result<(), String> {
    if options.quiet
        || options.no_services
        || options.standalone
        || mesh_unit::disabled_reason().is_some()
    {
        return Ok(());
    }
    let Some(mut tty) = terminal::open() else {
        return Ok(());
    };
    let executable = installed()?;
    if !executable.is_file() {
        return Ok(());
    }
    let Some(scope) = current_scope(&executable).unwrap_or(None) else {
        return Ok(());
    };
    let path = decision_path().map_err(|error| error.to_string())?;
    if decisions(&path)
        .map_err(|error| error.to_string())?
        .contains_key(&scope)
    {
        return Ok(());
    }
    let allowed = terminal::confirm(
        &mut tty,
        "Share read-only CPU, memory, resource pressure and service counts with compatible NDU peers on this LAN? Revoke access with ndu mesh lan deny.",
    )?;
    // Only apply the answer if the identifiable LAN remained the same.
    if current_scope(&executable)?.as_ref() == Some(&scope) {
        update(
            &path,
            &scope,
            if allowed { "allow" } else { "deny" },
            true,
            true,
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn report() -> Result<Value, String> {
    let executable = installed()?;
    let installed = executable.is_file();
    let manager = mesh_unit::mesh_manager();
    let ownership = mesh_unit::automatic_state(&alias()?).map_err(|error| error.to_string())?;
    let disabled = mesh_unit::disabled_reason();
    let scope = if installed && disabled.is_none() {
        current_scope(&executable).unwrap_or(None)
    } else {
        None
    };
    let saved = decision_path()
        .and_then(|path| decisions(&path))
        .map_err(|error| error.to_string())?;
    // A passive local query can still find a manually managed broker after
    // automatic participation has been disabled.
    let mut result = if installed {
        daemon(&executable, &["peers", "--json"])
            .unwrap_or_else(|error| json!({"state":"degraded","readiness_error":error}))
    } else {
        json!({"state": if disabled.is_some() { "disabled" } else { "unavailable" }})
    };
    let eligible_scope = scope.as_ref().filter(|_| {
        !result["scopes"].as_array().is_some_and(|scopes| {
            scopes
                .iter()
                .any(|s| s["kind"] == "lan" && s["reason"] == "excluded-by-mode")
        })
    });
    let reason = if disabled.is_some() && result["state"] == "running" {
        "Automatic participation is disabled. A broker is still running. Check meshd status and its owner."
    } else if ownership == "conflict" {
        "A separately owned service controls its own listeners."
    } else if let Some(disabled) = disabled {
        if disabled == "user-disabled" {
            "Run ndu mesh enable to return to automatic participation."
        } else {
            "Mesh participation is disabled by NDU_MESH_DISABLED."
        }
    } else if !installed {
        "Install a suite release with meshd using ndu install."
    } else if result["readiness_error"].is_string() {
        "Run ndu mesh enable after resolving the broker error."
    } else if result["scopes"]
        .as_array()
        .is_some_and(|scopes| scopes.iter().any(|s| s["reason"] == "lan-unidentified"))
        && result["peers"].as_array().is_some_and(Vec::is_empty)
    {
        "LAN unavailable. Run meshd lan-scope to check the default route and gateway identification."
    } else if result["scopes"].as_array().is_some_and(|scopes| {
        scopes
            .iter()
            .any(|s| s["kind"] == "lan" && s["reason"] == "excluded-by-mode")
            && !scopes
                .iter()
                .any(|s| s["kind"] == "tailnet" && s["listening"] == "active")
    }) {
        "Tailnet-only mode has no active listener. Check Tailscale connectivity and the tailnet reason in ndu mesh status --json."
    } else if eligible_scope
        .and_then(|key| saved.get(key))
        .is_some_and(|v| v == "deny")
        && !result["scopes"].as_array().is_some_and(|scopes| {
            scopes
                .iter()
                .any(|s| s["kind"] == "tailnet" && s["listening"] == "active")
        })
    {
        "LAN sharing is off by choice and no tailnet listener is active. Keep local monitoring or use ndu mesh lan allow on this network."
    } else if result["state"] != "running" {
        "Start Ops Mon to acquire a broker or run ndu mesh enable for persistence."
    } else if eligible_scope.is_some_and(|scope| !saved.contains_key(scope)) {
        "Run ndu mesh lan allow to share metrics on this LAN."
    } else if result["peers"].as_array().is_some_and(|peers| {
        peers
            .iter()
            .any(|p| p["discovery"] == "candidate" && p["telemetry"]["state"] == "unavailable")
    }) {
        "Peer discovered without usable readings. Check the peer's provider and TCP 43111 reachability. A firewall may need to allow meshd."
    } else if result["peers"].as_array().is_some_and(Vec::is_empty) {
        "Open Ops Mon on another NDU machine in an eligible discovery scope."
    } else {
        "Run ndu mesh peers to see discovery and telemetry state."
    };
    result["version"] = json!(1);
    result["policy"] = json!({
        "effective": if disabled.is_some() { "standalone" } else { "automatic" },
        "reason": disabled.unwrap_or("automatic-default"),
    });
    let broker_state = match result["state"].as_str() {
        Some("disabled" | "unavailable") => "stopped",
        Some("running") => "running",
        _ => "degraded",
    };
    result["broker"] = json!({
        "state":broker_state,
        "manager":manager,
        "owner": if ownership == "managed" {
            "managed"
        } else if ownership == "conflict" || result["persistent"] == true {
            "external"
        } else if result["state"] == "running" {
            "ephemeral"
        } else {
            "none"
        },
        "persistent":result["persistent"].as_bool().unwrap_or(false),
        "configuration":ownership,
    });
    if result["scopes"].is_null() || result["scopes"].as_array().is_some_and(Vec::is_empty) {
        result["scopes"] = json!([
            {"kind":"tailnet","listening":"inactive","reason":"broker-unavailable"},
            {"kind":"lan","listening":"inactive","reason":"broker-unavailable","scope":scope}
        ]);
    }
    if result["local"].is_null() {
        result["local"] = json!({"state":"unavailable","reason":"broker-unavailable"});
    }
    if result["peers"].is_null() {
        result["peers"] = json!([]);
    }
    result["lan"] = json!({"scope":scope, "decision": scope.as_ref().and_then(|scope| saved.get(scope)).map_or("undecided", String::as_str), "saved":saved});
    result["guidance"] = json!(reason);
    Ok(result)
}

pub fn print_report(result: &Value, peers: bool) {
    let state = result["state"].as_str().unwrap_or("unavailable");
    let owner = result["broker"]["owner"].as_str().unwrap_or("unknown");
    let manager = result["broker"]["manager"].as_str().unwrap_or("unknown");
    println!("Mesh {state} ({owner}, {manager}).");
    if let Some(local) = result["local"].as_object() {
        let state = local
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("unavailable");
        if let Some(cpu) = local
            .get("cpu_percent")
            .and_then(|metric| metric["value"].as_f64())
        {
            println!("  Local CPU {cpu:.1}%");
        } else {
            println!("  Local sampling {state}");
        }
    }
    if let Some(scopes) = result["scopes"].as_array() {
        for scope in scopes {
            let kind = scope["kind"].as_str().unwrap_or("unknown");
            let listening = scope["listening"].as_str().unwrap_or("inactive");
            let reason = scope["reason"].as_str().unwrap_or("unknown");
            println!("  {kind} {listening} ({reason})");
        }
    }
    if let Some(scope) = result["lan"]["scope"].as_str() {
        let decision = result["lan"]["decision"].as_str().unwrap_or("undecided");
        println!("  Current LAN {scope} ({decision})");
    }
    if let Some(saved) = result["lan"]["saved"].as_object() {
        for (scope, decision) in saved {
            if result["lan"]["scope"] != scope.as_str() {
                println!(
                    "  Saved LAN {scope} ({})",
                    decision.as_str().unwrap_or("unknown")
                );
            }
        }
    }
    if peers {
        let entries = result["peers"].as_array().map_or(&[][..], Vec::as_slice);
        if entries.is_empty() {
            println!("No discovered peers.");
        }
        for peer in entries {
            let id = peer["peer"].as_str().unwrap_or("unknown");
            let scope = peer["scope"]
                .as_str()
                .or_else(|| peer["transport"].as_str())
                .unwrap_or("unknown");
            let discovery = peer["discovery"]
                .as_str()
                .or_else(|| peer["state"].as_str())
                .unwrap_or("unknown");
            let telemetry = peer["telemetry"]["state"].as_str().unwrap_or("unavailable");
            println!("  {id}  {scope}  {discovery}  telemetry {telemetry}");
        }
    }
    if let Some(error) = result["readiness_error"].as_str() {
        println!("{error}");
    }
    if let Some(guidance) = result["guidance"].as_str() {
        println!("{guidance}");
    }
}

pub fn run(arguments: &[String]) -> Result<i32, String> {
    let mut args: Vec<_> = arguments.iter().map(String::as_str).collect();
    let json = args.last() == Some(&"--json");
    if json {
        args.pop();
    }
    let operation = match args.as_slice() {
        [] | ["status"] => "status",
        ["peers"] => "peers",
        ["enable" | "reset"] => {
            mesh_unit::set_user_disabled(false).map_err(|error| error.to_string())?;
            if mesh_unit::disabled_reason().is_none() {
                current_scope(&installed()?)?;
                match mesh_unit::check_manager() {
                    Ok(()) => mesh_unit::enable_automatic(&alias()?, false).map_err(|error| error.to_string())?,
                    Err(error) if !json => eprintln!("ndu: {error}. Ops Mon can start an ephemeral broker."),
                    Err(_) => {}
                }
            }
            "status"
        }
        ["disable"] => {
            mesh_unit::set_user_disabled(true).map_err(|error| error.to_string())?;
            mesh_unit::disable_automatic(&alias()?).map_err(|error| error.to_string())?;
            "status"
        }
        ["lan", action @ ("allow" | "deny" | "forget" | "enable" | "disable" | "reset"), scope @ ..] if scope.len() <= 1 => {
            let current = current_scope(&installed()?).unwrap_or(None);
            let scope = scope.first().copied().or(current.as_deref())
                .filter(|scope| valid_scope(scope))
                .ok_or_else(|| "No identifiable current LAN. Supply a saved scope from ndu mesh status.".to_string())?;
            let path = decision_path().map_err(|error| error.to_string())?;
            let action = match *action {
                "enable" => "allow",
                "disable" => "deny",
                "reset" => "forget",
                value => value,
            };
            update(&path, scope, action, false, current.as_deref() == Some(scope)).map_err(|error| error.to_string())?;
            "status"
        }
        _ => return Err("Usage: ndu mesh [status|peers|enable|disable|reset|lan <allow|deny|forget|enable|disable|reset> [SCOPE]] [--json]".into()),
    };
    let result = report()?;
    if json {
        println!("{result}");
    } else {
        print_report(&result, operation == "peers");
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_decisions_preserve_scope_and_allow_revocation() {
        let root = std::env::temp_dir().join(format!("ndu-lan-policy-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("mesh-lan.json");
        let home = "a".repeat(64);
        let work = "b".repeat(64);
        assert!(valid_scope(&home));
        assert!(!valid_scope("home"));
        update(&path, &home, "allow", true, true).unwrap();
        update(&path, &home, "deny", true, true).unwrap();
        assert_eq!(decisions(&path).unwrap()[&home], "allow");
        assert!(update(&path, &work, "allow", false, false).is_err());
        update(&path, &work, "deny", false, true).unwrap();
        update(&path, &home, "deny", false, false).unwrap();
        assert_eq!(decisions(&path).unwrap()[&home], "deny");
        update(&path, &home, "forget", false, false).unwrap();
        assert_eq!(
            decisions(&path).unwrap(),
            BTreeMap::from([(work, "deny".into())])
        );
        fs::remove_dir_all(root).unwrap();
    }
}
