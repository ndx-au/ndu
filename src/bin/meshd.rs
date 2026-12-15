#[path = "meshd/local.rs"]
mod local;
#[path = "meshd/sampler.rs"]
mod sampler;

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [mode, rest @ ..] if mode == "run" => run(rest),
        [] => usage(),
        [flag] if flag == "--help" => usage(),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unknown command (see meshd --help)",
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("meshd: {error}");
            if error.kind() == io::ErrorKind::InvalidInput {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

fn run(args: &[std::ffi::OsString]) -> io::Result<()> {
    let mut options = local::Options::default();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        if flag == "--fixture-dir" && options.fixtures.is_none() {
            options.fixtures = args.next().map(PathBuf::from);
            if options.fixtures.is_some() {
                continue;
            }
        } else if flag == "--fixture-interval-ms" {
            if let Some(delay) = args
                .next()
                .and_then(|value| value.to_str())
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|millis| (20..=5_000).contains(millis))
            {
                options.interval = Duration::from_millis(delay);
                continue;
            }
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid run option (see meshd --help)",
        ));
    }
    if options.fixtures.is_none() && options.interval != Duration::from_secs(5) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a fixture interval requires --fixture-dir",
        ));
    }
    local::serve(options)
}

fn usage() -> io::Result<()> {
    println!("Usage: meshd run [--fixture-dir DIR] [--fixture-interval-ms N]");
    println!("Local Mesh v1 participation is off until explicitly started.");
    Ok(())
}
