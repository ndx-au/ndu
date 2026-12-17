//! Linux `/proc` process scanner (`VmRSS + VmSwap`, `cmdline`, `exe`, `stat`, `cgroup`)
//! and allowlist-gated safe freeze/reap primitives.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use rcop_core::{CoreError, ProcessCandidate, ProcessSample, ProtectedAllowlist};

use crate::cgroup::{EnforcementError, TerminationOutcome, surgical_terminate_pid};

/// Parsed fields from `/proc/<pid>/status`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProcStatusFields {
    pub name: String,
    pub ppid: u32,
    pub vm_rss_bytes: u64,
    pub vm_swap_bytes: u64,
}

/// Parses `/proc/<pid>/status` content for `Name`, `PPid`, `VmRSS`, and `VmSwap`.
pub fn parse_proc_status(content: &str) -> ProcStatusFields {
    let mut fields = ProcStatusFields::default();
    for line in content.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let val = rest.trim();
        match key {
            "Name" => fields.name = val.to_string(),
            "PPid" => fields.ppid = val.parse::<u32>().unwrap_or(0),
            "VmRSS" => fields.vm_rss_bytes = parse_status_kib(val) * 1024,
            "VmSwap" => fields.vm_swap_bytes = parse_status_kib(val) * 1024,
            _ => {}
        }
    }
    fields
}

fn parse_status_kib(val: &str) -> u64 {
    val.split_whitespace()
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Parses `/proc/<pid>/stat` for `(state, ppid, utime + stime)`.
pub fn parse_proc_stat(content: &str) -> Option<(char, u32, u64)> {
    let rparen = content.rfind(')')?;
    let after = content.get(rparen + 1..)?.trim_start();
    let mut cols = after.split_whitespace();
    let state = cols.next()?.chars().next().unwrap_or('?');
    let ppid = cols.next()?.parse::<u32>().ok()?;
    // After state (0) and ppid (1): pgrp(2), session(3), tty_nr(4), tpgid(5), flags(6),
    // minflt(7), cminflt(8), majflt(9), cmajflt(10), utime(11), stime(12).
    let mut rest = cols.skip(9);
    let utime = rest.next()?.parse::<u64>().ok()?;
    let stime = rest.next()?.parse::<u64>().ok()?;
    Some((state, ppid, utime.saturating_add(stime)))
}

/// Parses `/proc/<pid>/cgroup` and returns the cgroup v2 unified path (`0::/...`).
pub fn parse_proc_cgroup(content: &str) -> String {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("0::") {
            return rest.trim().to_string();
        }
    }
    content
        .lines()
        .next()
        .and_then(|l| l.rsplit(':').next())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Parses NUL-separated `/proc/<pid>/cmdline` bytes.
pub fn parse_proc_cmdline(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|&b| b == 0)
        .filter(|slice| !slice.is_empty())
        .map(|slice| String::from_utf8_lossy(slice).into_owned())
        .collect()
}

/// Reads a single process's metadata from `proc_root/<pid>`.
pub fn read_proc_sample(proc_root: &Path, pid: u32) -> Option<ProcessSample> {
    read_proc_sample_with_identity(proc_root, pid).map(|(sample, _)| sample)
}

fn read_proc_sample_with_identity(
    proc_root: &Path,
    pid: u32,
) -> Option<(ProcessSample, Option<u64>)> {
    let pid_dir = proc_root.join(pid.to_string());
    let status_raw = fs::read_to_string(pid_dir.join("status")).ok()?;
    let status = parse_proc_status(&status_raw);

    let stat = fs::read_to_string(pid_dir.join("stat")).ok();
    let parsed_stat = stat.as_deref().and_then(parse_proc_stat);
    let (state, stat_ppid, cpu_ticks) = parsed_stat.unwrap_or(('?', status.ppid, 0));
    // starttime is field 22, counting state as field 3 after the final ')'.
    let start_time = parsed_stat.and_then(|_| {
        let (_, fields) = stat.as_deref()?.rsplit_once(')')?;
        fields.split_whitespace().nth(19)?.parse::<u64>().ok()
    });

    let ppid = if status.ppid != 0 {
        status.ppid
    } else {
        stat_ppid
    };

    let cmdline = fs::read(pid_dir.join("cmdline"))
        .map(|b| parse_proc_cmdline(&b))
        .unwrap_or_default();

    let exe_path = fs::read_link(pid_dir.join("exe"))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| {
            cmdline
                .first()
                .cloned()
                .unwrap_or_else(|| status.name.clone())
        });

    let cgroup_path = fs::read_to_string(pid_dir.join("cgroup"))
        .map(|s| parse_proc_cgroup(&s))
        .unwrap_or_default();

    let oom_score_adj = fs::read_to_string(pid_dir.join("oom_score_adj"))
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(0);

    Some((
        ProcessSample {
            pid,
            ppid,
            comm: status.name,
            exe_path,
            cmdline,
            cgroup_path,
            vm_rss_bytes: status.vm_rss_bytes,
            vm_swap_bytes: status.vm_swap_bytes,
            cpu_ticks,
            state,
            oom_score_adj,
        },
        start_time,
    ))
}

/// Scans all numeric PID directories under `proc_root` (typically `/proc`).
pub fn scan_proc_processes(proc_root: &Path) -> Result<Vec<ProcessSample>, CoreError> {
    Ok(scan_with_identities(proc_root)?
        .into_iter()
        .map(|(sample, _)| sample)
        .collect())
}

fn scan_with_identities(proc_root: &Path) -> Result<Vec<(ProcessSample, Option<u64>)>, CoreError> {
    let entries = fs::read_dir(proc_root).map_err(|source| CoreError::Io {
        path: proc_root.display().to_string(),
        source,
    })?;

    let mut samples = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == 0 {
            continue;
        }
        if let Some(sample) = read_proc_sample_with_identity(proc_root, pid) {
            samples.push(sample);
        }
    }
    Ok(samples)
}

/// Two process inventory scans with matched CPU counter deltas.
pub struct ProcessCpuSamples {
    pub processes: Vec<ProcessSample>,
    pub deltas: HashMap<u32, u64>,
    pub elapsed: Duration,
}

pub fn sample_processes_with_cpu_deltas(
    proc_root: &Path,
    window: Duration,
) -> Result<ProcessCpuSamples, CoreError> {
    if window.is_zero() {
        return Ok(ProcessCpuSamples {
            processes: scan_proc_processes(proc_root)?,
            deltas: HashMap::new(),
            elapsed: Duration::ZERO,
        });
    }

    let first_started = Instant::now();
    let first = scan_with_identities(proc_root)?;
    let prior: HashMap<u32, (u64, u64)> = first
        .into_iter()
        .filter_map(|(sample, start)| Some((sample.pid, (start?, sample.cpu_ticks))))
        .collect();
    thread::sleep(window);

    let elapsed = first_started.elapsed();
    let second = scan_with_identities(proc_root)?;
    let deltas = match_cpu_samples(&prior, &second);
    Ok(ProcessCpuSamples {
        processes: second.into_iter().map(|(sample, _)| sample).collect(),
        deltas,
        elapsed,
    })
}

fn match_cpu_samples(
    prior: &HashMap<u32, (u64, u64)>,
    current: &[(ProcessSample, Option<u64>)],
) -> HashMap<u32, u64> {
    current
        .iter()
        .filter_map(|(sample, start)| {
            let &(old_start, old_ticks) = prior.get(&sample.pid)?;
            if *start != Some(old_start) {
                return None;
            }
            let delta = sample.cpu_ticks.checked_sub(old_ticks)?;
            Some((sample.pid, delta))
        })
        .collect()
}

pub fn cpu_ticks_per_second() -> Option<u64> {
    // SAFETY: sysconf accepts _SC_CLK_TCK without additional arguments.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    u64::try_from(ticks).ok().filter(|value| *value > 0)
}

/// Safely freezes a single unprotected PID with `SIGSTOP` after checking `ProtectedAllowlist`.
pub fn safe_freeze_pid(
    pid: u32,
    proc_root: &Path,
    allowlist: &ProtectedAllowlist,
) -> Result<(), EnforcementError> {
    if pid <= 1 {
        allowlist.check_target("freeze", pid, "init", "/init.scope")?;
    }
    let sample = read_proc_sample(proc_root, pid).ok_or_else(|| EnforcementError::Io {
        path: proc_root.join(pid.to_string()).display().to_string(),
        source: std::io::Error::from_raw_os_error(libc::ESRCH),
    })?;

    allowlist.check_target("freeze", pid, &sample.comm, &sample.cgroup_path)?;

    // SAFETY: `pid` is verified > 1 and unprotected by `allowlist.check_target`.
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) };
    if rc != 0 {
        return Err(EnforcementError::Signal {
            pid,
            source: std::io::Error::last_os_error(),
        });
    }
    Ok(())
}

/// Safely reaps (`SIGTERM` -> `grace` -> `SIGKILL`) a single unprotected PID after checking `ProtectedAllowlist`.
pub fn safe_reap_pid(
    pid: u32,
    proc_root: &Path,
    allowlist: &ProtectedAllowlist,
    grace: Duration,
) -> Result<TerminationOutcome, EnforcementError> {
    if pid <= 1 {
        allowlist.check_target("reap", pid, "init", "/init.scope")?;
    }
    let sample = read_proc_sample(proc_root, pid).ok_or_else(|| EnforcementError::Io {
        path: proc_root.join(pid.to_string()).display().to_string(),
        source: std::io::Error::from_raw_os_error(libc::ESRCH),
    })?;

    let total_mem_bytes = sample.total_mem_bytes();
    let candidate = ProcessCandidate {
        pid,
        comm: sample.comm,
        cgroup_path: sample.cgroup_path,
        total_mem_bytes,
        oom_score_adj: sample.oom_score_adj,
    };
    surgical_terminate_pid(&candidate, allowlist, grace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_status_fixture_with_nonzero_vmswap() {
        let status = "\
Name:\tnode
Umask:\t0022
State:\tS (sleeping)
Tgid:\t4242
Pid:\t4242
PPid:\t1
VmRSS:\t  120000 kB
VmSwap:\t   45000 kB
";
        let fields = parse_proc_status(status);
        assert_eq!(fields.name, "node");
        assert_eq!(fields.ppid, 1);
        assert_eq!(fields.vm_rss_bytes, 120_000 * 1024);
        assert_eq!(fields.vm_swap_bytes, 45_000 * 1024);
    }

    #[test]
    fn scans_synthetic_proc_root_with_vmswap_and_mcp_cmdline() {
        let tmp = tempfile::tempdir().unwrap();
        let pid_dir = tmp.path().join("5123");
        fs::create_dir_all(&pid_dir).unwrap();
        fs::write(
            pid_dir.join("status"),
            "Name:\tnode\nPPid:\t1\nVmRSS:\t10000 kB\nVmSwap:\t25000 kB\n",
        )
        .unwrap();
        fs::write(
            pid_dir.join("stat"),
            "5123 (node) S 1 5123 5123 0 -1 4194304 10 0 0 0 12 8 0 0 20 0 1 0 100 0 0 0\n",
        )
        .unwrap();
        fs::write(
            pid_dir.join("cmdline"),
            b"/usr/bin/node\0/opt/mcp/playwright/cli.js\0",
        )
        .unwrap();
        fs::write(pid_dir.join("cgroup"), "0::/user.slice/app.scope\n").unwrap();

        let samples = scan_proc_processes(tmp.path()).expect("scan should succeed");
        assert_eq!(samples.len(), 1);
        let s = &samples[0];
        assert_eq!(s.pid, 5123);
        assert_eq!(s.vm_rss_bytes, 10_000 * 1024);
        assert_eq!(s.vm_swap_bytes, 25_000 * 1024);
        assert_eq!(s.total_mem_bytes(), 35_000 * 1024);
        assert_eq!(s.cpu_ticks, 20);
        assert_eq!(s.cgroup_path, "/user.slice/app.scope");
    }

    #[test]
    fn ranks_only_cpu_counters_matched_by_live_process_identity() {
        let prior = HashMap::from([
            (1, (100, 50)),
            (2, (200, 70)),
            (3, (300, 120)),
            (4, (400, 50)),
            (5, (500, 50)),
            (6, (600, 50)),
        ]);
        let process = |pid, start, cpu_ticks| {
            (
                ProcessSample {
                    pid,
                    ppid: 0,
                    comm: "worker".into(),
                    exe_path: String::new(),
                    cmdline: Vec::new(),
                    cgroup_path: String::new(),
                    vm_rss_bytes: 0,
                    vm_swap_bytes: 0,
                    cpu_ticks,
                    state: 'S',
                    oom_score_adj: 0,
                },
                start,
            )
        };
        let current = [
            process(1, Some(100), 55),
            process(2, Some(200), 70),
            process(3, Some(301), 170),
            process(5, Some(500), 40),
            process(6, None, 0),
            process(7, Some(700), 5),
        ];
        assert_eq!(
            match_cpu_samples(&prior, &current),
            HashMap::from([(1, 5), (2, 0)])
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn safe_freeze_and_reap_refuse_protected_pid() {
        let self_pid = std::process::id();
        let allowlist = ProtectedAllowlist::new(self_pid);
        let proc_root = Path::new("/proc");

        let freeze_err = safe_freeze_pid(self_pid, proc_root, &allowlist)
            .expect_err("freeze on self_pid must fail closed");
        assert!(matches!(freeze_err, EnforcementError::Protected(_)));

        let reap_err = safe_reap_pid(self_pid, proc_root, &allowlist, Duration::from_millis(20))
            .expect_err("reap on self_pid must fail closed");
        assert!(matches!(reap_err, EnforcementError::Protected(_)));
    }
}
