#[path = "meshd/local.rs"]
mod local;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode] if mode == "run" => match local::serve() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("meshd: {error}");
                ExitCode::FAILURE
            }
        },
        [] => usage(),
        [flag] if flag == "--help" => usage(),
        _ => {
            eprintln!("Usage: meshd run");
            ExitCode::from(2)
        }
    }
}

fn usage() -> ExitCode {
    println!("Usage: meshd run\nLocal Mesh v1 participation is off until explicitly started.");
    ExitCode::SUCCESS
}
