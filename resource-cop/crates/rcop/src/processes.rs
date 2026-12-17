use std::collections::HashMap;
use std::io::IsTerminal;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::ValueEnum;
use rcop_core::{
    DEFAULT_MAX_MCP_DUPES, ProcessGroupBy, ProcessReport, ProtectedAllowlist, aggregate_processes,
};
#[cfg(unix)]
use rcop_linux::cgroup::{EnforcementError, TerminationOutcome};
#[cfg(unix)]
use rcop_linux::processes::{
    cpu_ticks_per_second, safe_freeze_pid, safe_reap_pid, sample_processes_with_cpu_deltas,
};
use serde::Serialize;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ProcessGroupByArg {
    Signature,
    Cgroup,
    Mcp,
}

impl From<ProcessGroupByArg> for ProcessGroupBy {
    fn from(val: ProcessGroupByArg) -> Self {
        match val {
            ProcessGroupByArg::Signature => Self::Signature,
            ProcessGroupByArg::Cgroup => Self::Cgroup,
            ProcessGroupByArg::Mcp => Self::Mcp,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ProcessActionArg {
    Freeze,
    Reap,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ProcessRankArg {
    Memory,
    Cpu,
}

pub struct ProcessesArgs {
    pub group_by: ProcessGroupByArg,
    pub proc_root: Option<PathBuf>,
    pub max_dupes: Option<usize>,
    pub top: Option<u32>,
    pub rank: ProcessRankArg,
    pub sample_window_ms: u64,
    pub action: Option<ProcessActionArg>,
    pub pid: Option<u32>,
    pub grace_ms: u64,
    pub json: bool,
}

#[derive(Debug, Serialize)]
struct ProcessActionResult {
    schema_version: u32,
    action: &'static str,
    pid: u32,
    allowed: bool,
    outcome: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[cfg(not(unix))]
pub fn execute_processes(args: ProcessesArgs) -> ExitCode {
    let _ = (&args.proc_root, args.sample_window_ms, args.grace_ms);
    if let Some(action) = args.action {
        let Some(pid) = args.pid else {
            return print_proc_usage_error(
                "--pid is required when --action is specified",
                args.json,
            );
        };
        #[cfg(target_os = "windows")]
        {
            let allowlist = rcop_windows::restraint::WindowsProtectedAllowlist::default();
            match action {
                ProcessActionArg::Freeze => {
                    match rcop_windows::restraint::live::suspend_process(
                        pid,
                        &pid.to_string(),
                        &allowlist,
                    ) {
                        Ok(()) => {
                            if args.json {
                                println!(
                                    "{}",
                                    serde_json::to_string(&ProcessActionResult {
                                        schema_version: 1,
                                        action: "freeze",
                                        pid,
                                        allowed: true,
                                        outcome: "suspended".to_string(),
                                        error: None,
                                    })
                                    .unwrap()
                                );
                            }
                            return ExitCode::SUCCESS;
                        }
                        Err(e) => return print_proc_error(&e.to_string(), args.json),
                    }
                }
                ProcessActionArg::Reap => {
                    return print_proc_error(
                        "reap via cgroup is Linux-only; use Job Objects or Freeze on Windows",
                        args.json,
                    );
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (action, pid);
            return ExitCode::FAILURE;
        }
    }
    #[cfg(target_os = "windows")]
    {
        let allowlist = ProtectedAllowlist::new(std::process::id());
        let samples = rcop_windows::telemetry::live::sample_windows_processes();
        let deltas = std::collections::HashMap::new();
        let max_dupes = args.max_dupes.unwrap_or(DEFAULT_MAX_MCP_DUPES);
        let report = aggregate_processes(
            &samples,
            &deltas,
            args.group_by.into(),
            max_dupes,
            &allowlist,
        );
        show_report(report, &args, &deltas, Duration::ZERO, None);
    }
    ExitCode::SUCCESS
}

#[cfg(unix)]
pub fn execute_processes(args: ProcessesArgs) -> ExitCode {
    let proc_root = args
        .proc_root
        .clone()
        .unwrap_or_else(|| PathBuf::from("/proc"));
    let allowlist = ProtectedAllowlist::new(std::process::id());

    if let Some(action) = args.action {
        let Some(pid) = args.pid else {
            return print_proc_usage_error(
                "--pid is required when --action is specified",
                args.json,
            );
        };
        return handle_action(
            action,
            pid,
            &proc_root,
            &allowlist,
            args.grace_ms,
            args.json,
        );
    }

    #[cfg(target_os = "macos")]
    if args.proc_root.is_none() {
        return print_proc_error(
            "local process attribution requires Linux /proc or Windows process telemetry",
            args.json,
        );
    }
    let window = Duration::from_millis(args.sample_window_ms);
    let samples = match sample_processes_with_cpu_deltas(&proc_root, window) {
        Ok(res) => res,
        Err(e) => {
            return print_proc_error(&format!("failed to scan processes: {e}"), args.json);
        }
    };
    let max_dupes = args.max_dupes.unwrap_or(DEFAULT_MAX_MCP_DUPES);
    let report = aggregate_processes(
        &samples.processes,
        &samples.deltas,
        args.group_by.into(),
        max_dupes,
        &allowlist,
    );
    show_report(
        report,
        &args,
        &samples.deltas,
        samples.elapsed,
        cpu_ticks_per_second(),
    );
    ExitCode::SUCCESS
}

fn show_report(
    mut report: ProcessReport,
    args: &ProcessesArgs,
    deltas: &HashMap<u32, u64>,
    elapsed: Duration,
    ticks_per_second: Option<u64>,
) {
    let denominator = ticks_per_second
        .filter(|_| !elapsed.is_zero())
        .map(|hz| hz as f64 * elapsed.as_secs_f64());
    let group_ticks = |pids: &[u32]| {
        denominator?;
        pids.iter().try_fold(0u64, |sum, pid| {
            deltas.get(pid).map(|delta| sum.saturating_add(*delta))
        })
    };
    let cpu_available = report
        .groups
        .iter()
        .any(|group| group_ticks(&group.pids).is_some());
    let requested_cpu = matches!(args.rank, ProcessRankArg::Cpu);
    let rank_by_cpu = requested_cpu && cpu_available;
    // The original keys break ties even when two distinct labels render alike.
    if rank_by_cpu {
        report.groups.sort_by_cached_key(|group| {
            (
                std::cmp::Reverse(group_ticks(&group.pids)),
                group.key.clone(),
            )
        });
    }
    let rank = if rank_by_cpu { "cpu" } else { "memory" };
    let limit = args
        .top
        .map(|n| n as usize)
        .unwrap_or(if args.json { usize::MAX } else { 20 });
    report.groups.truncate(limit);
    let sanitize = |text: &mut String| {
        *text = text.replace(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'), " ");
    };
    for group in &mut report.groups {
        sanitize(&mut group.key);
        sanitize(&mut group.signature);
        sanitize(&mut group.exe_path);
        if let Some(path) = &mut group.cgroup_path {
            sanitize(path);
        }
    }
    let cpu_percent = |pids: &[u32]| Some(group_ticks(pids)? as f64 * 100.0 / denominator?);
    let cpu_reason =
        "no groups have matched CPU samples; CPU ranking requires two readable Linux /proc samples";
    if args.json {
        let mut doc = serde_json::to_value(&report).expect("ProcessReport serializes");
        doc["rank"] = serde_json::json!(rank);
        doc["cpu_sample_ms"] =
            serde_json::json!(denominator.map(|_| elapsed.as_secs_f64() * 1000.0));
        if requested_cpu && !cpu_available {
            doc["cpu_unavailable_reason"] = serde_json::json!(cpu_reason);
        }
        for (row, group) in doc["groups"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .zip(&report.groups)
        {
            row["cpu_percent"] = serde_json::json!(cpu_percent(&group.pids));
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&doc).expect("ProcessReport serializes")
        );
    } else {
        if requested_cpu && !cpu_available {
            println!("CPU unavailable: {cpu_reason}. Showing RSS + swap ranking.");
        }
        let terminal = std::io::stdout().is_terminal();
        let width = crossterm::terminal::size().map_or(80, |(w, _)| usize::from(w.max(1)));
        if terminal {
            for line in [
                format!(
                    "Rank: {rank} | {} processes in {} groups ({})",
                    report.total_processes, report.total_groups, report.group_by
                ),
                format!(
                    "RSS + swap: {:.1} MiB | duplicate MCP: {} | orphans: {}",
                    report.total_impact_bytes as f64 / 1048576.0,
                    report.duplicate_mcp_groups,
                    report.orphan_processes
                ),
            ] {
                println!("{}", fit_row(&line, width));
            }
        } else {
            println!(
                "group_by: {} | processes: {} | groups: {} | total_impact: {:.1} MiB | duplicate_mcp: {} | orphans: {} | rank: {}",
                report.group_by,
                report.total_processes,
                report.total_groups,
                report.total_impact_bytes as f64 / (1024.0 * 1024.0),
                report.duplicate_mcp_groups,
                report.orphan_processes,
                rank,
            );
        }
        for g in &report.groups {
            let rss_mib = g.total_rss_bytes as f64 / (1024.0 * 1024.0);
            let swap_mib = g.total_swap_bytes as f64 / (1024.0 * 1024.0);
            let impact_mib = g.total_impact_bytes as f64 / (1024.0 * 1024.0);
            let flag = if g.duplicate_flagged {
                " [DUPE_MCP]"
            } else if !g.orphan_pids.is_empty() {
                " [ORPHAN]"
            } else if g.protected {
                " [PROTECTED]"
            } else {
                ""
            };
            let cpu = if requested_cpu {
                match cpu_percent(&g.pids) {
                    Some(percent) => format!("  {percent:>6.1}% CPU"),
                    None => "  CPU unavailable".into(),
                }
            } else {
                String::new()
            };
            if terminal {
                let row = format!(
                    "{}x {impact_mib:.1} MiB{cpu}{flag}  {}",
                    g.instance_count, g.key
                );
                println!("{}", fit_row(&row, width));
                continue;
            }
            println!(
                "  {:>3}x  {:>7.1} MiB (RSS {:>6.1} + Swap {:>6.1}){}  {}{}",
                g.instance_count, impact_mib, rss_mib, swap_mib, cpu, g.key, flag
            );
        }
    }
}

fn fit_row(text: &str, width: usize) -> String {
    let mut row = String::new();
    let mut cells = 0;
    for c in text.chars().filter(|c| !c.is_control()) {
        let mut buf = [0; 4];
        let n = ratatui::text::Span::raw(&*c.encode_utf8(&mut buf)).width();
        if cells + n > width {
            while cells >= width && !row.is_empty() {
                row.pop();
                cells = ratatui::text::Span::raw(row.as_str()).width();
            }
            if width > 0 {
                row.push('…');
            }
            break;
        }
        cells += n;
        row.push(c);
    }
    row
}

#[cfg(unix)]
fn handle_action(
    action: ProcessActionArg,
    pid: u32,
    proc_root: &Path,
    allowlist: &ProtectedAllowlist,
    grace_ms: u64,
    json: bool,
) -> ExitCode {
    match action {
        ProcessActionArg::Freeze => match safe_freeze_pid(pid, proc_root, allowlist) {
            Ok(()) => {
                let res = ProcessActionResult {
                    schema_version: 1,
                    action: "freeze",
                    pid,
                    allowed: true,
                    outcome: "frozen".to_string(),
                    error: None,
                };
                if json {
                    println!("{}", serde_json::to_string_pretty(&res).unwrap());
                } else {
                    println!("frozen pid {pid}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => report_action_error("freeze", pid, e, json),
        },
        ProcessActionArg::Reap => {
            match safe_reap_pid(pid, proc_root, allowlist, Duration::from_millis(grace_ms)) {
                Ok(outcome) => {
                    let outcome_str = match outcome {
                        TerminationOutcome::ExitedGracefullyAfterTerm => "exited_after_sigterm",
                        TerminationOutcome::KilledAfterGrace => "killed_after_grace",
                        TerminationOutcome::AlreadyExited => "already_exited",
                    };
                    let res = ProcessActionResult {
                        schema_version: 1,
                        action: "reap",
                        pid,
                        allowed: true,
                        outcome: outcome_str.to_string(),
                        error: None,
                    };
                    if json {
                        println!("{}", serde_json::to_string_pretty(&res).unwrap());
                    } else {
                        println!("reaped pid {pid}: {outcome_str}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => report_action_error("reap", pid, e, json),
            }
        }
    }
}

#[cfg(unix)]
fn report_action_error(
    action: &'static str,
    pid: u32,
    err: EnforcementError,
    json: bool,
) -> ExitCode {
    let is_protected = matches!(err, EnforcementError::Protected(_));
    let exit_code = if is_protected {
        ExitCode::from(3)
    } else {
        ExitCode::FAILURE
    };
    if json {
        let res = ProcessActionResult {
            schema_version: 1,
            action,
            pid,
            allowed: false,
            outcome: if is_protected {
                "refused_protected".to_string()
            } else {
                "error".to_string()
            },
            error: Some(err.to_string()),
        };
        println!("{}", serde_json::to_string_pretty(&res).unwrap());
    } else {
        eprintln!("rcop processes --action {action} --pid {pid}: {err}");
    }
    exit_code
}

fn print_proc_usage_error(msg: &str, json: bool) -> ExitCode {
    if json {
        print_proc_error(msg, true)
    } else {
        eprintln!("error: {msg}");
        crate::print_human_usage(
            "processes [--action freeze|reap --pid PID] [--json]",
            "processes --group-by mcp --json",
        );
        ExitCode::FAILURE
    }
}

fn print_proc_error(msg: &str, json: bool) -> ExitCode {
    if json {
        println!(
            "{}",
            serde_json::json!({
                "schema_version": 1,
                "error": msg,
            })
        );
    } else {
        eprintln!("error: {msg}");
    }
    ExitCode::FAILURE
}
