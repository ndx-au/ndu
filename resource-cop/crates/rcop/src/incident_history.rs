use rcop_linux::{
    evidence::boot_id,
    history::{Record, default_dir, history, history_path},
};
use std::{
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(clap::Args, Debug)]
pub struct Options {
    /// Read durable observations directly without contacting the daemon.
    #[arg(long)]
    pub history: bool,
    /// Select the latest recorded boot distinct from the running kernel.
    #[arg(long)]
    pub previous_boot: bool,
    /// Directory supplied to resource-copd --incidents-dir.
    #[arg(long)]
    pub incidents_dir: Option<PathBuf>,
    /// Read the current boot ID from this procfs tree.
    #[arg(long, requires = "previous_boot")]
    proc_root: Option<PathBuf>,
}

impl Options {
    fn read(&self, dir: &Path, last: usize) -> io::Result<(Vec<Record>, &'static str)> {
        let mut records = match history(dir) {
            Ok(records) => records,
            Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(err),
        };
        if records.is_empty() {
            return Ok((records, "no_recorded_data"));
        }
        if self.previous_boot {
            let current = boot_id(self.proc_root.as_deref().unwrap_or(Path::new("/proc")))
                .ok_or_else(|| io::Error::other("current boot ID unavailable"))?;
            let previous = records
                .iter()
                .filter_map(|r| r.frame.boot_id.as_ref())
                .find(|id| **id != current)
                .cloned();
            records.retain(|r| previous.is_some() && r.frame.boot_id == previous);
            if records.is_empty() {
                return Ok((records, "no_previous_boot"));
            }
        }
        records.truncate(last);
        Ok((records, "available"))
    }

    pub fn show(self, last: usize, json: bool) -> ExitCode {
        let dir = self.incidents_dir.clone().unwrap_or_else(default_dir);
        let path = history_path(&dir);
        let (records, status) = match self.read(&dir, last) {
            Ok(data) => data,
            Err(err) => {
                let status = match err.kind() {
                    io::ErrorKind::PermissionDenied => "permission_denied",
                    io::ErrorKind::InvalidData => "corrupt",
                    _ => "unavailable",
                };
                if json {
                    println!(
                        "{}",
                        serde_json::json!({"schema_version":1,"status":status,"path":path,"error":err.to_string()})
                    );
                } else {
                    eprintln!(
                        "cannot read incident history at {} ({status}): {err}",
                        path.display()
                    );
                }
                return ExitCode::FAILURE;
            }
        };
        if json {
            println!(
                "{}",
                serde_json::json!({"schema_version":1,"status":status,"path":path,"records":records})
            );
        } else if status == "no_recorded_data" {
            println!(
                "No incident history recorded at {}. History is available after Resource Cop records an observation.",
                path.display()
            );
        } else if status == "no_previous_boot" {
            println!(
                "No previous boot observations recorded at {}.",
                path.display()
            );
        } else if records.is_empty() {
            println!("no matching observations");
        } else {
            for r in records {
                let f = r.frame;
                println!(
                    "#{} boot={} monotonic_ms={} age_ms={} stale={} onset={} {} {:?} dropped={} available_bytes={:?} memory_psi_some={:?} io_psi_some={:?}",
                    r.sequence,
                    f.boot_id.as_deref().unwrap_or("unknown"),
                    f.monotonic_ms,
                    f.sample_age_ms,
                    f.stale,
                    r.onset,
                    r.action,
                    r.outcome,
                    r.dropped,
                    f.available_bytes,
                    f.memory_some_avg10,
                    f.io_some_avg10
                );
                for g in f.workloads.unwrap_or_default() {
                    println!(
                        "  {} memory_bytes={:?} read_bytes={:?} write_bytes={:?}",
                        g.id, g.memory_bytes, g.read_bytes, g.write_bytes
                    );
                }
            }
        }
        ExitCode::SUCCESS
    }
}
