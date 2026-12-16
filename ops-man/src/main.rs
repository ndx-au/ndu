mod terminal_output;
mod tui;
use ops_man::{HELP, Report, Request, collect};
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

fn parse(args: Vec<String>, display: &mut tui::Display) -> Result<Request, Box<Request>> {
    if matches!(args.as_slice(), [command, flag] if matches!(command.as_str(), "events" | "tui") && matches!(flag.as_str(), "--help" | "-h"))
    {
        return Ok(Request {
            command: "help".into(),
            ..Request::default()
        });
    }
    let mut req = Request {
        json: args.iter().any(|s| s == "--json"),
        ..Request::default()
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => (),
            "--host" => match args.next() {
                Some(alias)
                    if ops_man::remote::valid(&alias)
                        && req.hosts.len() < ops_man::remote::MAX_HOSTS
                        && !req.hosts.contains(&alias) =>
                {
                    req.hosts.push(alias)
                }
                _ => return Err(Box::new(req)),
            },
            "--controls" if !req.controls => req.controls = true,
            "--confirm" if !req.confirm => req.confirm = true,
            "--export" if !req.timeline.export => {
                req.timeline.export = true;
                req.json = true;
            }
            "--replay" if req.timeline.file.is_none() => match args.next() {
                Some(s) if !s.is_empty() && !s.starts_with('-') => req.timeline.file = Some(s),
                _ => return Err(Box::new(req)),
            },
            "--source" | "--entity" | "--since-ms" | "--until-ms" | "--limit" => {
                if !req.timeline.set(&arg, args.next()) {
                    return Err(Box::new(req));
                }
            }
            "--ascii" => display.ascii = true,
            "--no-color" => display.plain = true,
            "--mesh" if !req.mesh => req.mesh = true,
            "--standalone" if !display.standalone => display.standalone = true,
            "--samples" if req.samples.is_none() => {
                match args.next().and_then(|s| s.parse().ok()) {
                    Some(n @ 1..=120) => req.samples = Some(n),
                    _ => return Err(Box::new(req)),
                }
            }
            "--fixture" if req.fixture.is_none() => match args.next() {
                Some(s)
                    if ops_man::fixture::valid(&s)
                        || ops_man::mesh::fixture::valid_mesh_fixture(&s) =>
                {
                    req.fixture = Some(s)
                }
                _ => return Err(Box::new(req)),
            },
            "--now-ms" if req.now_ms.is_none() => match args.next().and_then(|s| s.parse().ok()) {
                Some(t) => req.now_ms = Some(t),
                _ => return Err(Box::new(req)),
            },
            "--id" if req.id.is_none() => match args.next() {
                Some(s) if !s.starts_with('-') && !s.is_empty() => req.id = Some(s),
                _ => return Err(Box::new(req)),
            },
            x if req.command.is_empty() => {
                req.command = match x {
                    "--version" | "-V" => "version",
                    "--help" | "-h" => "help",
                    x if ops_man::action::VERBS.contains(&x)
                        || ops_man::READS.contains(&x)
                        || matches!(x, "help" | "version" | "tui" | "mesh") =>
                    {
                        if x == "mesh" {
                            req.mesh = true;
                        }
                        x
                    }
                    _ => return Err(Box::new(req)),
                }
                .into()
            }
            _ => return Err(Box::new(req)),
        }
    }
    if req.command.is_empty() && display.standalone {
        req.command = "tui".into();
    }
    if (display.standalone && (req.mesh || !req.hosts.is_empty()))
        || (req.command != "tui" && (display.ascii || display.plain || display.standalone))
        || (req.command == "tui" && req.json)
    {
        return Err(Box::new(req));
    }
    if !req.hosts.is_empty() && !ops_man::remote::permitted(&req) {
        return Err(Box::new(req));
    }
    if !req.timeline.valid_for(&req.command)
        || (req.timeline.file.is_some()
            && (req.controls || req.fixture.is_some() || req.samples.is_some()))
    {
        return Err(Box::new(req));
    }
    if req.samples.is_some() && req.command != "events" {
        return Err(Box::new(req));
    }
    if req.fixture.is_none() && req.now_ms.is_some() {
        return Err(Box::new(req));
    }
    let action = ops_man::action::VERBS.contains(&req.command.as_str());
    if (!action && (req.confirm || (req.controls && req.command != "tui")))
        || (action && req.id.is_none())
    {
        return Err(Box::new(req));
    }
    if !action
        && req.id.is_some()
        && !matches!(req.command.as_str(), "services" | "workloads" | "events")
    {
        return Err(Box::new(req));
    }
    if req.command.is_empty() {
        req.command = if req.mesh { "mesh" } else { "help" }.into();
    }
    if req.mesh
        && (ops_man::action::VERBS.contains(&req.command.as_str())
            || !req.hosts.is_empty()
            || req.timeline.file.is_some()
            || req.timeline.export
            || req.samples.is_some()
            || req.confirm
            || (req.controls && req.command != "tui")
            || !matches!(req.command.as_str(), "mesh" | "tui"))
    {
        return Err(Box::new(req));
    }
    if !req.mesh
        && let Some(case) = &req.fixture
        && !ops_man::fixture::valid(case)
    {
        return Err(Box::new(req));
    }
    Ok(req)
}

fn main() -> ExitCode {
    ndu_observation::dispatch("ops-man", env!("CARGO_PKG_VERSION"));
    ndu_observation::finish("ops-man", run_cli())
}

fn run_cli() -> ExitCode {
    let args: Vec<_> = ndu_observation::args()
        .skip(1)
        .map(|x| x.to_string_lossy().into_owned())
        .collect();
    let args = if args.is_empty()
        && io::IsTerminal::is_terminal(&io::stdin())
        && io::IsTerminal::is_terminal(&io::stdout())
    {
        vec!["tui".into()]
    } else {
        args
    };
    let mut display = tui::Display::default();
    let (json, report) = match parse(args, &mut display) {
        Ok(mut req) => {
            let loaded = if let Some(path) = &req.timeline.file {
                ops_man::capture::load(path).map(|report| req.timeline.replay = Some(report.into()))
            } else {
                Ok(())
            };
            match loaded {
                Err(message) => {
                    let mut report = Report::new(&req).invalid(message);
                    report.mode = "replay".into();
                    (req.json, report)
                }
                Ok(()) if req.command == "tui" => return tui::run(req, display),
                Ok(()) => (req.json, collect(&req)),
            }
        }
        Err(mut req) => {
            if req.command.is_empty() {
                req.command = "invalid".into();
            }
            (
                req.json,
                Report::new(&req).invalid("Invalid invocation. Try ops-man --help"),
            )
        }
    };
    let text = match (json, report.command.as_str(), report.exit_code()) {
        (true, _, _) => serde_json::to_string(&report).unwrap(),
        (false, "help", 0) => HELP.into(),
        (false, "version", 0) => format!("ops-man {}", env!("CARGO_PKG_VERSION")),
        (false, _, 2) => {
            eprintln!("{}\n{}", report.errors[0].message, ops_man::USAGE_HINT);
            return ExitCode::from(2);
        }
        _ => serde_json::to_string_pretty(&report).unwrap(),
    };
    let _ = writeln!(io::stdout().lock(), "{text}");
    ExitCode::from(report.exit_code())
}
