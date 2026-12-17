#[cfg(unix)]
mod io_pressure;
#[cfg(unix)]
mod leases;
#[cfg(unix)]
mod mesh_adapter;
#[cfg(target_os = "linux")]
mod recorder;
#[cfg(unix)]
mod unix_daemon;
#[cfg(target_os = "windows")]
mod windows_daemon;

use std::process::ExitCode;

fn main() -> ExitCode {
    ndu_observation::dispatch("resource-copd", env!("CARGO_PKG_VERSION"));
    ndu_observation::finish("resource-copd", run_cli())
}

fn run_cli() -> ExitCode {
    #[cfg(unix)]
    {
        unix_daemon::main()
    }
    #[cfg(target_os = "windows")]
    {
        windows_daemon::main()
    }
}
