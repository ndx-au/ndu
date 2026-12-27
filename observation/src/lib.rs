//! Shared, read-only suite entry point. Only fixed observation routes reach a child.
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsString,
    io::{IsTerminal, Read, Write},
    path::PathBuf,
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
mod pressure;

pub fn args() -> impl Iterator<Item = OsString> {
    let mut tail = false;
    env::args_os().filter(move |arg| {
        tail |= arg == "--";
        tail || arg != "--no-hints"
    })
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn binary(name: &str) -> PathBuf {
    if let Ok(path) = env::current_exe() {
        let sibling = path.with_file_name(format!("{name}{}", env::consts::EXE_SUFFIX));
        if sibling.is_file() {
            return sibling;
        }
    }
    name.into()
}

struct Probe {
    tool: &'static str,
    args: Vec<String>,
}
impl Probe {
    fn new(tool: &'static str, args: &[&str]) -> Self {
        Self {
            tool,
            args: args.iter().map(|s| s.to_string()).collect(),
        }
    }
    fn decode(&self, code: Option<i32>, bytes: &[u8]) -> Result<Value, &'static str> {
        let accepted = matches!(
            (self.tool, code),
            (_, Some(0)) | ("ops-man" | "ops-mon", Some(3 | 4)) | ("ndu", Some(1))
        );
        if !accepted {
            if self.tool == "sleepi" && code == Some(1) {
                let exists = if self.args[0] == "--config" {
                    std::path::Path::new(&self.args[1]).exists()
                } else {
                    config_exists()
                };
                return Err(if exists {
                    "invalid_config"
                } else {
                    "missing_config"
                });
            }
            return Err(match code {
                Some(2 | 127) => "unsupported_or_invalid_usage",
                Some(124) => "timeout",
                _ => "unavailable",
            });
        }
        let data: Value = serde_json::from_slice(bytes).map_err(|_| "invalid_response")?;
        let valid = match (self.tool, self.args[0].as_str()) {
            ("ops-man", _) => {
                data["schema_version"] == 1
                    && data["sources"].is_object()
                    && data["outcome"].is_string()
            }
            ("ops-mon", "--local-groups-json") => data.is_null() || data["groups"].is_array(),
            ("ops-mon", "--sample-all") => {
                data["version"] == 1
                    && data["hosts"].as_array().is_some_and(|rows| {
                        !rows.is_empty()
                            && rows
                                .iter()
                                .all(|h| h["id"].is_string() && h["freshness"].is_string())
                    })
            }
            ("ops-mon", _) => data["version"] == 1 && data["age_ms"].is_u64(),
            ("sleepi", "summary") => data["services"].is_array(),
            ("sleepi", _) => data.is_array(),
            ("rcop", "snapshot") => data["schema_version"] == 1 && data["availability"].is_string(),
            ("rcop", _) => data["schema_version"] == 1 && data["status"].is_string(),
            ("ndu", _) => data["mesh"].is_object(),
            ("meshd", _) => data["state"].is_string(),
            _ => false,
        };
        if !valid || data.get("error").is_some_and(|v| !v.is_null()) {
            return Err("invalid_response");
        }
        Ok(data)
    }
    fn read(&self, limit: u64) -> Result<Value, &'static str> {
        // Re-enter the exact executable for suite diagnostics, including a symlink install.
        let mut cmd = if self.tool == "ndu" {
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                let mut command = Command::new(env::current_exe().map_err(|_| "missing_binary")?);
                command.arg0("ndu");
                command
            }
            #[cfg(not(unix))]
            {
                return Err("unsupported");
            }
        } else {
            Command::new(binary(self.tool))
        };
        if self.tool == "ops-mon" && self.args[0] == "--sample-all" {
            cmd.env(
                "NDU_INTERNAL_FLEET_MS",
                limit.saturating_sub((limit / 5).min(250)).to_string(),
            );
        }
        cmd.args(&self.args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("NDU_NO_HINTS", "1");
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().map_err(|_| "missing_binary")?;
        let stdout = child.stdout.take().ok_or("pipe")?;
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = stdout.take(1_048_577).read_to_end(&mut bytes);
            let _ = tx.send((read, bytes));
        });
        let deadline = Instant::now() + Duration::from_millis(limit);
        let mut output = None;
        loop {
            if output.is_none() {
                output = rx.try_recv().ok();
            }
            if let Some(status) = child.try_wait().map_err(|_| "wait_failed")?
                && let Some((read, bytes)) = output.take()
            {
                if read.is_err() || bytes.len() > 1_048_576 {
                    return Err("invalid_size");
                }
                return self.decode(status.code(), &bytes);
            }
            if Instant::now() >= deadline {
                #[cfg(unix)]
                unsafe {
                    // Child owns a new process group, including outstanding SSH probes.
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err("timeout");
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}
fn config_exists() -> bool {
    env::var_os("HOME").is_some_and(|p| PathBuf::from(p).join(".sleepi/config.json").is_file())
}

fn routes(tool: &str, a: &[&str]) -> Result<Vec<Probe>, u8> {
    let one = |name, args: &[&str]| Ok(vec![Probe::new(name, args)]);
    match (tool, a) {
        ("ndu", []) => Ok(vec![
            Probe::new("ops-mon", &["--sample-all"]),
            Probe::new("ops-man", &["status", "--json"]),
            Probe::new("rcop", &["snapshot", "--json"]),
            Probe::new("sleepi", &["status"]),
            Probe::new("meshd", &["status", "--json"]),
            Probe::new("ndu", &["doctor", "--json"]),
        ]),
        ("ndu", ["build"] | ["build", "--worker", _]) => Ok(vec![]),
        ("ndu", [op @ ("doctor" | "status")]) => one("ndu", &[op, "--json"]),
        ("ndx-dev-utils", []) => Ok(vec![]),
        ("ndu", ["mesh", op @ ("status" | "peers")]) | ("meshd", [op @ ("status" | "peers")]) => {
            one("meshd", &[op, "--json"])
        }
        ("meshd", []) => one("meshd", &["status", "--json"]),
        ("resource-copd" | "rcop", [] | ["snapshot"]) => one("rcop", &["snapshot", "--json"]),
        ("rcop", ["services"]) => one("rcop", &["services", "--json"]),
        ("rcop", ["incidents", "--history"]) => one(
            "rcop",
            &["incidents", "--history", "--last", "10", "--json"],
        ),
        ("ops-mon", [] | ["--sample"]) => one("ops-mon", &["--sample"]),
        ("ops-mon", ["--sample-all"]) => one("ops-mon", a),
        (
            "ops-mon" | "ndu",
            ["--sample-all", "--config", path] | ["--config", path, "--sample-all"],
        ) if !path.starts_with('-') => one("ops-mon", &["--sample-all", "--config", path]),
        ("ops-man", []) => one("ops-man", &["status", "--json"]),
        (
            "ops-man",
            [
                op @ ("status" | "services" | "resources" | "workloads" | "events" | "doctor"
                | "capabilities"),
            ],
        ) => one("ops-man", &[op, "--json"]),
        ("ops-man", [op @ ("status" | "services" | "doctor"), "--host", host])
            if !host.starts_with('-') =>
        {
            one("ops-man", &[op, "--host", host, "--json"])
        }
        ("sleepi", [] | ["status"]) => one("sleepi", &["status"]),
        ("sleepi", ["summary"]) => one("sleepi", a),
        ("sleepi", ["--config", path, "status"]) if !path.starts_with('-') => one("sleepi", a),
        _ if a.iter().any(|s| {
            matches!(
                *s,
                "budget"
                    | "lease"
                    | "run"
                    | "freeze"
                    | "thaw"
                    | "wake"
                    | "cancel"
                    | "init"
                    | "enable"
                    | "disable"
                    | "stop"
                    | "install"
                    | "update"
                    | "test"
                    | "release"
                    | "check"
                    | "go-test"
                    | "go-build-cgo0"
                    | "python-test"
                    | "--install-skills"
                    | "--disable-governor"
                    | "--rollback"
                    | "--uninstall"
                    | "-rm"
                    | "tui"
                    | "dashboard"
                    | "--controls"
                    | "--confirm"
            )
        }) =>
        {
            Err(77)
        }
        _ if a.iter().any(|s| {
            s.starts_with('-')
                && !matches!(
                    *s,
                    "--update-skills" | "--remove-skills" | "--standalone" | "--check" | "--mesh"
                )
        }) =>
        {
            Err(2)
        }
        _ => Err(77),
    }
}

fn run(tool: &str, version: &str, mut a: Vec<&str>) -> (Value, u8) {
    let mut result = json!({"schema_version":1,"tool":tool,"tool_version":version,"collected_at":now(),"status":"error","freshness":"unknown","capabilities":{"passive":true},"facts":{},"anomalies":[],"coverage_gaps":[],"next_actions":[]});
    let mut limit = None;
    if let Some(i) = a.iter().position(|s| *s == "--probe-timeout-ms") {
        let Some(ms) = a
            .get(i + 1)
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|ms| (1..=30000).contains(ms))
        else {
            result["error"] = json!("invalid_timeout");
            return (result, 2);
        };
        limit = Some(ms);
        a.drain(i..i + 2);
    }
    let mut probes = match routes(tool, &a) {
        Ok(p) => p,
        Err(code) => {
            result["error"] = json!(if code == 77 {
                "agent_route_refused"
            } else {
                "invalid_usage"
            });
            return (result, code);
        }
    };
    if probes.iter().any(|p| p.tool == "ops-mon") {
        probes.push(Probe::new("ops-mon", &["--local-groups-json"]));
    }
    let local = limit.unwrap_or(3000);
    let remote = limit.unwrap_or(5000);
    result["probe_timeout_ms"] = json!({"local":local,"ssh":remote});
    let mut gaps = vec![];
    let mut facts = json!({});
    let mut actions = vec![];
    let mut anomalies = vec![];
    if tool == "ndx-dev-utils" {
        for name in ["ops-mon", "ops-man", "rcop", "sleepi", "meshd"] {
            let present = binary(name).is_absolute();
            facts[name] = json!({"bundled":present});
            if !present {
                gaps.push(json!({"source":name,"reason":"missing_sibling"}))
            }
        }
    }
    if tool == "ndu" && (a.is_empty() || a.first() == Some(&"build")) {
        let worker = a
            .get(2)
            .map(|s| s.to_string())
            .or_else(|| env::var("NDU_BUILD_WORKER").ok());
        let configured = worker.as_ref().is_some_and(|s| {
            s.as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        });
        let client = env::var_os("PATH")
            .is_some_and(|p| env::split_paths(&p).any(|p| p.join("ndu-build-ssh").is_file()));
        facts["build"] = json!({"configured":configured,"client_present":client,"ready":null});
        if configured || !a.is_empty() {
            gaps.push(json!({"source":"build","reason":if !configured{"worker_unconfigured"}else if !client{"missing_client"}else{"readiness_unsupported"}}))
        }
        observe_scratch(&mut facts, &mut anomalies, &mut gaps);
    }
    let jobs: Vec<_> = probes
        .into_iter()
        .map(|p| {
            thread::spawn(move || {
                let timeout = if p.args.iter().any(|s| s == "--host" || s == "--sample-all") {
                    remote
                } else {
                    local
                };
                (
                    if p.args[0] == "--local-groups-json" {
                        "local_groups"
                    } else {
                        p.tool
                    },
                    p.read(timeout),
                    p.args,
                )
            })
        })
        .collect();
    for job in jobs {
        let (source, data, args) = job
            .join()
            .unwrap_or(("probe", Err("worker_failed"), vec![]));
        match data {
            Err(reason) => gaps.push(json!({"source":source,"reason":reason})),
            Ok(mut data) => {
                if source == "local_groups" {
                    if data.is_null() || data["scan_limited"] == true {
                        gaps.push(json!({"source":source,"reason":"incomplete_scan"}))
                    }
                    facts[source] = data;
                    continue;
                }
                if source == "rcop"
                    && matches!(
                        data["status"].as_str(),
                        Some(
                            "no_recorded_data"
                                | "no_previous_boot"
                                | "unavailable"
                                | "stale"
                                | "disabled"
                        )
                    )
                {
                    gaps.push(json!({"source":"rcop","reason":data["status"]}));
                }
                if source == "ndu" {
                    if matches!(
                        data["mesh"]["state"].as_str(),
                        Some("unavailable" | "degraded")
                    ) {
                        gaps.push(json!({"source":"mesh","reason":data["mesh"]["state"]}));
                    }
                    if data.get("active").is_some_and(Value::is_null) {
                        gaps.push(json!({"source":"installation","reason":"missing_active"}));
                    }
                    if let Some(report) = data.as_object_mut() {
                        report.retain(|key, _| {
                            matches!(
                                key.as_str(),
                                "healthy"
                                    | "mesh"
                                    | "problems"
                                    | "runtime"
                                    | "active"
                                    | "previous"
                                    | "active_error"
                                    | "previous_error"
                            )
                        });
                    }
                    if let Some(mesh) = data.get_mut("mesh").and_then(Value::as_object_mut) {
                        mesh.remove("guidance");
                        if let Some(lan) = mesh.get_mut("lan").and_then(Value::as_object_mut) {
                            lan.remove("saved");
                        }
                    }
                }
                if source == "ndu" && data["healthy"] == false {
                    gaps.push(json!({"source":"installation","reason":"unhealthy"}));
                }
                if source == "ops-mon" && data["age_ms"].as_u64().is_some_and(|ms| ms >= 10_000) {
                    gaps.push(json!({"source":source,"host":"local","reason":"stale","age_ms":data["age_ms"]}));
                    continue;
                }
                if source == "rcop"
                    && data["freshness"] == "fresh"
                    && (data["availability"] != "online" || !data["sample_age_ms"].is_u64())
                {
                    data["freshness"] = json!("unknown");
                    gaps.push(json!({"source":"rcop","reason":"unverified_freshness"}));
                }
                if source == "rcop"
                    && data["sample_age_ms"]
                        .as_u64()
                        .is_some_and(|ms| ms >= 10_000)
                {
                    data["freshness"] = json!("stale");
                }
                if source == "ops-mon" {
                    pressure::observe(&mut data, &mut anomalies, &mut gaps);
                    pressure::compact(&mut data, &mut gaps);
                }
                if source == "sleepi"
                    && let Some(rows) = data.as_array().or_else(|| data["services"].as_array())
                {
                    for row in rows {
                        if row["freshness"] != "live" {
                            gaps.push(json!({"source":source,"reason":row["freshness"],"service":row["id"]}))
                        }
                    }
                }
                if source == "ops-man" {
                    if let Some(providers) = data["sources"].as_object() {
                        for (name, p) in providers {
                            if p["state"] != "fresh" {
                                gaps.push(json!({"source":name,"reason":p["state"]}))
                            }
                        }
                    }
                    if let Some(body) = data.get_mut("data").and_then(Value::as_object_mut) {
                        if let Some(events) = body.get_mut("events").and_then(Value::as_array_mut) {
                            events.retain(|event| event["kind"] != "session");
                        }
                        for v in body.values_mut().filter_map(Value::as_array_mut) {
                            v.truncate(10)
                        }
                    }
                }
                if data["availability"] == "offline"
                    || data["outcome"] == "unavailable"
                    || matches!(data["freshness"].as_str(), Some("stale" | "expired"))
                {
                    gaps.push(json!({"source":source,"reason":if data["availability"]=="offline"||data["outcome"]=="unavailable"{"unavailable"}else{"stale"}}));
                }
                // A mixed installation has only proved support for the exact
                // provider read. Keep its host, profile and subcommand intact.
                let next = std::iter::once(source)
                    .chain(args.iter().map(String::as_str))
                    .collect::<Vec<_>>();
                if !data.is_null() {
                    actions.push(json!({"id":source,"argv":next,"purpose":"verify","requires":[source],"risk":"read_only","mutates":false}));
                }
                facts[source] = data;
            }
        }
    }
    if facts["rcop"]["freshness"] == "fresh"
        && let Some(verdict) = facts["rcop"]["admission"]["decision"].as_str()
        && matches!(verdict, "allow_constrained" | "deny")
    {
        anomalies.push(json!({"source":"rcop","host":"local","decision":verdict,"reasons":facts["rcop"]["admission"]["reasons"],"retry_ms":facts["rcop"]["admission"]["retry_ms"]}));
    }
    if anomalies
        .iter()
        .any(|v| v["source"] == "local" || v["source"] == "rcop")
    {
        if facts.get("ops-man").is_some() && !a.contains(&"--host") {
            actions.insert(0,json!({"id":"events","argv":["ops-man","events","--json"],"purpose":"inspect_incidents","risk":"read_only","requires":["ops-man"],"mutates":false}));
        }
        if facts["local_groups"]["groups"]
            .as_array()
            .is_some_and(|rows| {
                rows.iter().any(|row| {
                    matches!(
                        row["largest_process"].as_str(),
                        Some("cargo" | "rustc" | "rust-lld" | "ld.lld")
                    )
                })
            })
            && std::path::Path::new("Cargo.toml").is_file()
            && facts["rcop"]["freshness"] == "fresh"
            && matches!(
                facts["rcop"]["admission"]["decision"].as_str(),
                Some("allow" | "allow_constrained")
            )
        {
            actions.push(json!({"id":"reduce_jobs","argv":["cargo","test","--jobs","1"],"purpose":"limit_next_authorized_test","risk":"runs_code","requires":["trusted_checkout","admission","operator_approval"],"mutates":true}));
        }
    }
    if facts.get("local_groups").is_some() && facts.get("ops-mon").is_none() {
        facts.as_object_mut().unwrap().remove("local_groups");
    }
    if facts["build"]["configured"] == true
        && facts["build"]["client_present"] == true
        && a.is_empty()
    {
        let index = actions
            .iter()
            .position(|v| v["mutates"] == true)
            .unwrap_or(actions.len());
        actions.insert(index,json!({"id":"worker","argv":["ndu","build","--agent"],"purpose":"verify_client_only","risk":"read_only","requires":["ndu-build-ssh"],"mutates":false}));
    }
    let mut seen = std::collections::HashSet::new();
    gaps.retain(|gap| seen.insert(gap.to_string()));
    result["capabilities"]["observed_sources"] =
        json!(facts.as_object().unwrap().keys().collect::<Vec<_>>());
    let code = if facts
        .as_object()
        .is_none_or(|f| f.keys().all(|k| k == "local_groups"))
        || (facts["ops-man"]["outcome"] == "unavailable"
            && facts.as_object().is_some_and(|f| f.len() == 1))
        || (facts["rcop"]["availability"] == "offline"
            && facts.as_object().is_some_and(|f| f.len() == 1))
    {
        4
    } else if gaps.is_empty() {
        0
    } else {
        3
    };
    result["status"] = json!(match code {
        0 => "complete",
        3 => "partial",
        _ => "unavailable",
    });
    result["collected_at"] = json!(now());
    result["freshness"] = json!(if a.contains(&"--history") {
        "historical"
    } else if gaps.iter().any(|g| g["reason"] == "stale") {
        "stale"
    } else if code == 0 {
        "current"
    } else {
        "unknown"
    });
    result["facts"] = facts;
    result["coverage_gaps"] = json!(gaps);
    result["anomalies"] = json!(anomalies);
    result["next_actions"] = json!(actions);
    (result, code)
}

pub fn dispatch(tool: &str, version: &str) {
    let args: Vec<_> = env::args_os().skip(1).take_while(|s| s != "--").collect();
    if !args.iter().any(|s| s == "--agent") {
        return;
    }
    let (value, code) = run(
        tool,
        version,
        args.iter()
            .filter(|s| *s != "--agent" && *s != "--no-hints")
            .map(|s| s.to_str().unwrap_or("invalid"))
            .collect(),
    );
    let _ = writeln!(std::io::stdout().lock(), "{value}");
    std::process::exit(code.into())
}

pub fn finish(tool: &str, code: ExitCode) -> ExitCode {
    let argv: Vec<_> = env::args_os().skip(1).collect();
    let has = |flag: &str| argv.iter().any(|a| a == flag);
    let help = has("--help") || has("-h") || has("help");
    let machine = [
        "--json",
        "--sample",
        "--sample-all",
        "--quiet",
        "-q",
        "--version",
        "-V",
        "--check",
        "--no-hints",
        "--agent",
    ]
    .iter()
    .any(|s| has(s));
    if machine
        || has("lan-scope")
        || (tool == "sleepi" && (has("wake") || has("cancel")))
        || has("run") && !help
        || has("--report-json")
        || !help && env::var_os("NDU_NO_HINTS").is_some_and(|v| v == "1")
    {
        return code;
    }
    let (example, config) = match tool {
        "ops-mon" => (
            "ops-mon --sample-all",
            "--config FILE overrides the default NDU hosts.json",
        ),
        "ops-man" => (
            "ops-man doctor --json",
            "--host selects a configured SSH alias",
        ),
        "rcop" | "resource-copd" => ("rcop snapshot --json", "Use the local Resource Cop socket"),
        "sleepi" => ("sleepi status", "--config overrides ~/.sleepi/config.json"),
        "meshd" => (
            "meshd status --json",
            "Viewer policy respects standalone mode",
        ),
        "ndu" if has("build") => ("ndu build --agent", "--worker overrides NDU_BUILD_WORKER"),
        "ndu" => ("ndu doctor", "--worker overrides NDU_BUILD_WORKER"),
        _ => (
            "ndx-dev-utils --list-skills",
            "Installation uses the current user home",
        ),
    };
    if help {
        let _ = writeln!(
            std::io::stdout(),
            "\nOptions: --agent (passive JSON)  --probe-timeout-ms 1..30000  --no-hints\nConfig & precedence: {config}\nAgent exit codes: 0 complete, 2 usage, 3 partial, 4 unavailable, 77 refused\nExamples: {tool} --agent   |   {example}"
        );
    } else if std::io::stdout().is_terminal()
        // A viewer restores blocking terminal flags on exit. Writing a
        // footer afterwards can hang forever if the output queue is paused.
        && tool != "ops-mon"
        && !(argv.is_empty() && tool == "ops-man")
        && !has("tui")
        && !has("build")
        && !has("dashboard")
        && !has("--")
        && !(tool == "sleepi" && (has("status") || has("summary")) && code == ExitCode::SUCCESS)
    {
        // Retain explicit scope without copying control characters into a terminal.
        let values = |flag: &str| {
            argv.windows(2)
                .filter(|pair| pair[0] == flag)
                .filter_map(|pair| pair[1].to_str())
                .filter(|v| !v.starts_with('-') && !v.chars().any(char::is_control))
                .map(|v| format!("'{0}'", v.replace('\'', "'\\''")))
                .collect::<Vec<_>>()
        };
        let scoped;
        let next = if tool == "sleepi" && has("--config") {
            if let [path] = values("--config").as_slice() {
                scoped = format!("sleepi --validate-config {path}");
                &scoped
            } else {
                "sleepi --help"
            }
        } else if tool == "ops-man" && has("--host") {
            let hosts = values("--host");
            if hosts.len() != 1 || code == ExitCode::from(2) {
                "ops-man --help"
            } else {
                scoped = format!("ops-man doctor --host {} --json", hosts.join(" --host "));
                &scoped
            }
        } else if tool == "rcop" && has("budget") {
            if code == ExitCode::SUCCESS {
                "rcop snapshot --json"
            } else {
                "rcop incidents --history --last 10 --json"
            }
        } else if tool == "ops-man" && code == ExitCode::SUCCESS {
            if has("services") {
                "ops-man events --json"
            } else {
                "ops-man services --json"
            }
        } else if tool == "meshd" && has("status") && code == ExitCode::SUCCESS {
            "meshd peers --json"
        } else if code == ExitCode::SUCCESS {
            example
        } else {
            match tool {
                "sleepi" if !config_exists() => "sleepi init --guide",
                "sleepi" => "sleepi --validate-config ~/.sleepi/config.json",
                "ops-man" => "ops-man doctor --json",
                "ops-mon" => "ops-mon --help",
                "rcop" | "resource-copd" => "rcop snapshot --json",
                "meshd" => "meshd status --json",
                _ => "ndu doctor",
            }
        };
        let _ = writeln!(
            std::io::stdout(),
            "Next: {next}  (suppress with --no-hints)"
        );
    }
    code
}

const SCRATCH_MIN_FREE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const SCRATCH_MIN_AVAILABLE_PERCENT: f64 = 5.0;

#[cfg(unix)]
fn statvfs_bytes(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c_path` is NUL-terminated and `buf` is a valid aligned `libc::statvfs`
    // buffer initialized by the kernel on a zero return code.
    let mut buf: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut buf) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    let frsize = buf.f_frsize as u64;
    #[allow(clippy::unnecessary_cast)]
    let bsize = buf.f_bsize as u64;
    let frag = if frsize > 0 { frsize } else { bsize };
    #[allow(clippy::unnecessary_cast)]
    let blocks = buf.f_blocks as u64;
    #[allow(clippy::unnecessary_cast)]
    let bavail = buf.f_bavail as u64;
    let total_bytes = blocks.saturating_mul(frag);
    let free_bytes = bavail.saturating_mul(frag);
    Some((free_bytes, total_bytes))
}

#[cfg(not(unix))]
fn statvfs_bytes(_path: &std::path::Path) -> Option<(u64, u64)> {
    None
}

fn observe_scratch(facts: &mut Value, anomalies: &mut Vec<Value>, gaps: &mut Vec<Value>) {
    observe_scratch_with(
        facts,
        anomalies,
        gaps,
        |key| env::var_os(key),
        statvfs_bytes,
        SCRATCH_MIN_FREE_BYTES,
        SCRATCH_MIN_AVAILABLE_PERCENT,
    );
}

fn observe_scratch_with<E, S>(
    facts: &mut Value,
    anomalies: &mut Vec<Value>,
    gaps: &mut Vec<Value>,
    env_lookup: E,
    stat_fn: S,
    min_free_bytes: u64,
    min_available_percent: f64,
) where
    E: Fn(&str) -> Option<OsString>,
    S: Fn(&std::path::Path) -> Option<(u64, u64)>,
{
    let candidate = ["NDU_SCRATCH_DIR", "TMPDIR"].into_iter().find_map(|key| {
        env_lookup(key)
            .filter(|val| !val.is_empty())
            .map(|val| (key, PathBuf::from(val)))
    });
    let Some((source_env, path)) = candidate else {
        return;
    };
    if !path.is_dir() {
        gaps.push(json!({
            "source": "scratch",
            "reason": "missing_path",
            "source_env": source_env,
        }));
        return;
    }
    let Some((free_bytes, total_bytes)) = stat_fn(&path) else {
        gaps.push(json!({
            "source": "scratch",
            "reason": "stat_failed",
            "source_env": source_env,
        }));
        return;
    };
    let available_percent = if total_bytes > 0 {
        (free_bytes as f64 / total_bytes as f64) * 100.0
    } else {
        0.0
    };
    facts["scratch"] = json!({
        "free_bytes": free_bytes,
        "total_bytes": total_bytes,
        "available_percent": available_percent,
        "source_env": source_env,
    });
    if free_bytes < min_free_bytes || available_percent < min_available_percent {
        anomalies.push(json!({
            "source": "scratch",
            "host": "local",
            "kind": "scratch_low",
            "source_env": source_env,
            "free_bytes": free_bytes,
            "total_bytes": total_bytes,
            "available_percent": available_percent,
            "threshold_free_bytes": min_free_bytes,
            "threshold_available_percent": min_available_percent,
            "recommendation": "Free space on the scratch mount before starting heavy builds or media renders",
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_observation_reads_live_directory_without_leaking_path() {
        let dir = env::temp_dir();
        let dir_str = dir.to_string_lossy().into_owned();
        let (mut facts, mut anomalies, mut gaps) = (json!({}), vec![], vec![]);

        observe_scratch_with(
            &mut facts,
            &mut anomalies,
            &mut gaps,
            |key| (key == "NDU_SCRATCH_DIR").then(|| dir.as_os_str().to_os_string()),
            statvfs_bytes,
            0,
            0.0,
        );

        assert!(gaps.is_empty(), "unexpected gaps: {gaps:?}");
        assert!(anomalies.is_empty(), "unexpected anomalies: {anomalies:?}");
        let scratch = &facts["scratch"];
        assert_eq!(scratch["source_env"], "NDU_SCRATCH_DIR");
        let free = scratch["free_bytes"].as_u64().expect("free_bytes u64");
        let total = scratch["total_bytes"].as_u64().expect("total_bytes u64");
        let pct = scratch["available_percent"]
            .as_f64()
            .expect("available_percent f64");
        assert!(total > 0);
        assert!(free <= total);
        assert!((0.0..=100.0).contains(&pct));
        assert!(
            !scratch.to_string().contains(&dir_str),
            "scratch facts must not leak raw host path"
        );
    }

    #[test]
    fn scratch_observation_falls_back_to_tmpdir_and_detects_low_space_controls() {
        let dir = env::temp_dir();

        // Healthy control: above both 2 GiB and 5%.
        let (mut facts, mut anomalies, mut gaps) = (json!({}), vec![], vec![]);
        observe_scratch_with(
            &mut facts,
            &mut anomalies,
            &mut gaps,
            |key| (key == "TMPDIR").then(|| dir.as_os_str().to_os_string()),
            |_| Some((10 * 1024 * 1024 * 1024, 100 * 1024 * 1024 * 1024)),
            SCRATCH_MIN_FREE_BYTES,
            SCRATCH_MIN_AVAILABLE_PERCENT,
        );
        assert_eq!(facts["scratch"]["source_env"], "TMPDIR");
        assert!(anomalies.is_empty());
        assert!(gaps.is_empty());

        // Known-bad control 1: free bytes below 2 GiB even though percent is 25%.
        let (mut facts, mut anomalies, mut gaps) = (json!({}), vec![], vec![]);
        observe_scratch_with(
            &mut facts,
            &mut anomalies,
            &mut gaps,
            |key| (key == "NDU_SCRATCH_DIR").then(|| dir.as_os_str().to_os_string()),
            |_| Some((512 * 1024 * 1024, 2 * 1024 * 1024 * 1024)),
            SCRATCH_MIN_FREE_BYTES,
            SCRATCH_MIN_AVAILABLE_PERCENT,
        );
        assert!(gaps.is_empty());
        assert_eq!(anomalies.len(), 1);
        assert_eq!(anomalies[0]["kind"], "scratch_low");
        assert_eq!(anomalies[0]["source"], "scratch");
        assert_eq!(anomalies[0]["source_env"], "NDU_SCRATCH_DIR");

        // Known-bad control 2: available percent below 5% even though free bytes > 2 GiB.
        let (mut facts, mut anomalies, mut gaps) = (json!({}), vec![], vec![]);
        observe_scratch_with(
            &mut facts,
            &mut anomalies,
            &mut gaps,
            |key| (key == "TMPDIR").then(|| dir.as_os_str().to_os_string()),
            |_| Some((4 * 1024 * 1024 * 1024, 100 * 1024 * 1024 * 1024)),
            SCRATCH_MIN_FREE_BYTES,
            SCRATCH_MIN_AVAILABLE_PERCENT,
        );
        assert!(gaps.is_empty());
        assert_eq!(anomalies.len(), 1);
        assert_eq!(anomalies[0]["kind"], "scratch_low");
        assert_eq!(anomalies[0]["source_env"], "TMPDIR");
    }

    #[test]
    fn scratch_nonexistent_ndu_scratch_dir_emits_coverage_gap_without_fallback() {
        let missing = env::temp_dir().join("ndu-nonexistent-scratch-control-dir");
        assert!(!missing.exists());
        let missing_str = missing.to_string_lossy().into_owned();
        let valid_tmp = env::temp_dir();

        let (mut facts, mut anomalies, mut gaps) = (json!({}), vec![], vec![]);
        observe_scratch_with(
            &mut facts,
            &mut anomalies,
            &mut gaps,
            |key| match key {
                "NDU_SCRATCH_DIR" => Some(missing.as_os_str().to_os_string()),
                "TMPDIR" => Some(valid_tmp.as_os_str().to_os_string()),
                _ => None,
            },
            statvfs_bytes,
            SCRATCH_MIN_FREE_BYTES,
            SCRATCH_MIN_AVAILABLE_PERCENT,
        );

        assert!(facts.get("scratch").is_none());
        assert!(anomalies.is_empty());
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0]["source"], "scratch");
        assert_eq!(gaps[0]["reason"], "missing_path");
        assert_eq!(gaps[0]["source_env"], "NDU_SCRATCH_DIR");
        assert!(
            !gaps[0].to_string().contains(&missing_str),
            "coverage gap must not leak raw host path"
        );
    }

    #[test]
    fn scratch_unset_env_emits_no_fact_or_gap() {
        let (mut facts, mut anomalies, mut gaps) = (json!({}), vec![], vec![]);
        observe_scratch_with(
            &mut facts,
            &mut anomalies,
            &mut gaps,
            |_| None,
            statvfs_bytes,
            SCRATCH_MIN_FREE_BYTES,
            SCRATCH_MIN_AVAILABLE_PERCENT,
        );
        assert!(facts.get("scratch").is_none());
        assert!(anomalies.is_empty());
        assert!(gaps.is_empty());
    }

    #[test]
    fn agent_routes_refuse_polyglot_build_tasks() {
        for task in ["go-test", "go-build-cgo0", "python-test"] {
            assert_eq!(
                routes("ndu", &["build", task, "--worker", "builder"]).err(),
                Some(77)
            );
        }
    }
}
