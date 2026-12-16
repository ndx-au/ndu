use std::process::ExitCode;

fn main() -> ExitCode {
    ndu_observation::dispatch("sleepi", env!("CARGO_PKG_VERSION"));
    ndu_observation::finish("sleepi", run_cli())
}

fn run_cli() -> ExitCode {
    let args: Vec<String> = ndu_observation::args()
        .skip(1)
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "Sleepi — serve and wake occasionally used HTTP services\n\n\
                 Usage: sleepi [--config PATH] [--state-dir PATH] [--standalone]\n\
                 sleepi [--config PATH] --check\n\
                 sleepi --validate-config PATH\n\
                 sleepi [--config PATH] <status|summary|wake|cancel|tui|dashboard>\n\
                 sleepi init [--guide]\n\n\
                 Starting Sleepi without --config creates the starter config if missing.\n\n\
                 --standalone disables the local passive fleet summary endpoint.\n\n\
                 Documentation: {}",
                sleepi::init::WIKI_URL
            );
            ExitCode::SUCCESS
        }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("sleepi {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [flag, path] if flag == "--validate-config" => {
            match sleepi::config::load_config(std::path::Path::new(path)) {
                Ok(_) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("sleepi: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => sleepi::cli::run_cli(&args),
    }
}
