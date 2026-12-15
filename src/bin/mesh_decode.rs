use ndx_dev_utils::mesh::{decode_stream, decode_subscription, decode_summary};
use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("reason=malformed");
        process::exit(2);
    }

    let kind = args[0].as_str();
    let raw = match fs::read(&args[1]) {
        Ok(b) => b,
        Err(_) => {
            eprintln!("reason=malformed");
            process::exit(2);
        }
    };

    let res = match kind {
        "summary" => decode_summary(&raw),
        "subscription" => decode_subscription(&raw),
        "stream" => decode_stream(&raw),
        _ => {
            eprintln!("reason=malformed");
            process::exit(2);
        }
    };

    match res {
        Ok(out) => print!("{out}"),
        Err(err) => {
            eprintln!("reason={}", err.reason);
            process::exit(2);
        }
    }
}
