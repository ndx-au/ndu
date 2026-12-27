use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::{env, process::Command};

const USAGE: &str = "usage: ndu build <check|test|release|go-test|go-build-cgo0|python-test> [--worker SSH_ALIAS] [--include REPO_RELATIVE_PATH]... [--wait-secs 0..=3600] [--artifact BINARY --output PATH]";
const MAX_WAIT_SECS: u16 = 3600;

fn valid_name(value: &OsStr, punctuation: &[u8]) -> bool {
    let bytes = value.as_encoded_bytes();
    bytes
        .first()
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || punctuation.contains(byte))
}

fn valid_wait_secs(value: &OsStr) -> bool {
    value.to_str().is_some_and(|raw| {
        !raw.is_empty()
            && raw.bytes().all(|byte| byte.is_ascii_digit())
            && raw.parse::<u16>().is_ok_and(|secs| secs <= MAX_WAIT_SECS)
    })
}

#[derive(Debug, PartialEq, Eq)]
enum BuildAction {
    Help(bool),
    Submit {
        worker: OsString,
        task: OsString,
        forwarded: Vec<OsString>,
    },
}

pub fn run(mut args: impl Iterator<Item = OsString>) -> i32 {
    match parse_and_exec(&mut args) {
        Ok(()) => 0,
        Err((status, error)) => {
            eprintln!("ndu build: {error}\n{USAGE}");
            status
        }
    }
}

fn parse_request(
    args: &mut impl Iterator<Item = OsString>,
    env_worker: Option<OsString>,
) -> Result<BuildAction, (i32, String)> {
    let task = args.next().ok_or_else(|| {
        (
            2,
            "specify check, test, release, go-test, go-build-cgo0 or python-test".into(),
        )
    })?;
    if task == "--help" || task == "-h" {
        return Ok(BuildAction::Help(true));
    }
    if !matches!(
        task.to_str(),
        Some("check" | "test" | "release" | "go-test" | "go-build-cgo0" | "python-test")
    ) {
        return Err((2, format!("unknown task {}", task.to_string_lossy())));
    }
    let mut worker = None;
    let mut artifact = false;
    let mut output = false;
    let mut wait_secs = false;
    let mut forwarded = Vec::new();
    while let Some(flag) = args.next() {
        if flag == "--help" || flag == "-h" {
            return Ok(BuildAction::Help(false));
        }
        if !matches!(
            flag.to_str(),
            Some("--worker" | "--include" | "--artifact" | "--output" | "--wait-secs")
        ) {
            return Err((2, format!("unknown option {}", flag.to_string_lossy())));
        }
        let value = args
            .next()
            .filter(|value| !value.is_empty() && !value.as_encoded_bytes().starts_with(b"-"))
            .ok_or_else(|| (2, format!("{} needs a value", flag.to_string_lossy())))?;
        match flag.to_str() {
            Some("--worker") if worker.is_none() => {
                worker = Some(value);
                continue;
            }
            Some("--include")
                if value.to_str().is_some_and(|path| {
                    !path.chars().any(char::is_control)
                        && !path.contains('\\')
                        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
                }) => {}
            Some("--artifact") if !artifact && value.len() <= 128 && valid_name(&value, b"_.-") => {
                artifact = true
            }
            Some("--output") if !output => output = true,
            Some("--wait-secs") if !wait_secs && valid_wait_secs(&value) => wait_secs = true,
            _ => return Err((2, format!("invalid or repeated {}", flag.to_string_lossy()))),
        }
        forwarded.extend([flag, value]);
    }
    if artifact != output || (artifact && task != "release") {
        return Err((
            2,
            "--artifact and --output must be paired and used with release".into(),
        ));
    }
    let worker = worker.or(env_worker).ok_or_else(|| {
        (
            2,
            "set --worker or NDU_BUILD_WORKER to an approved SSH config alias".into(),
        )
    })?;
    if !valid_name(&worker, b"_.-") {
        return Err((
            2,
            "worker must be an SSH config alias with letters, digits, underscores, dots or hyphens"
                .into(),
        ));
    }
    Ok(BuildAction::Submit {
        worker,
        task,
        forwarded,
    })
}

fn parse_and_exec(args: &mut impl Iterator<Item = OsString>) -> Result<(), (i32, String)> {
    let (worker, task, forwarded) = match parse_request(args, env::var_os("NDU_BUILD_WORKER"))? {
        BuildAction::Help(true) => {
            println!("{USAGE}\n\nChoose an approved worker using --worker or NDU_BUILD_WORKER.");
            return Ok(());
        }
        BuildAction::Help(false) => {
            println!("{USAGE}");
            return Ok(());
        }
        BuildAction::Submit {
            worker,
            task,
            forwarded,
        } => (worker, task, forwarded),
    };
    // Replacing this process preserves the client's status, signals and stdio.
    let error = Command::new("ndu-build-ssh")
        .arg("submit")
        .arg(worker)
        .arg(task)
        .args(forwarded)
        .exec();
    let status = if error.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    };
    Err((
        status,
        format!(
            "cannot execute ndu-build-ssh: {error}. Install the pinned client and check PATH; see docs/build-client.md."
        ),
    ))
}

pub fn is_alias(path: &OsStr) -> bool {
    Path::new(path).file_name() == Some(OsStr::new("ndu"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env_worker: Option<&str>) -> Result<BuildAction, (i32, String)> {
        let mut iter = args.iter().map(OsString::from);
        parse_request(&mut iter, env_worker.map(OsString::from))
    }

    #[test]
    fn allows_polyglot_tasks_and_forwards_wait_secs() {
        for task in [
            "check",
            "test",
            "release",
            "go-test",
            "go-build-cgo0",
            "python-test",
        ] {
            let action = parse(&[task, "--worker", "builder-a"], None).expect("valid task");
            assert_eq!(
                action,
                BuildAction::Submit {
                    worker: OsString::from("builder-a"),
                    task: OsString::from(task),
                    forwarded: vec![],
                }
            );
        }

        for wait in ["0", "60", "3600"] {
            let action = parse(
                &[
                    "go-test",
                    "--wait-secs",
                    wait,
                    "--include",
                    "pkg/sample_test.go",
                ],
                Some("env-worker"),
            )
            .expect("valid wait-secs");
            assert_eq!(
                action,
                BuildAction::Submit {
                    worker: OsString::from("env-worker"),
                    task: OsString::from("go-test"),
                    forwarded: vec![
                        OsString::from("--wait-secs"),
                        OsString::from(wait),
                        OsString::from("--include"),
                        OsString::from("pkg/sample_test.go"),
                    ],
                }
            );
        }
    }

    #[test]
    fn rejects_invalid_tasks_wait_secs_and_artifact_combinations() {
        let invalid_cases: &[&[&str]] = &[
            &["unknown-task", "--worker", "builder-a"],
            &["go-test", "--worker", "builder-a", "--wait-secs"],
            &["go-test", "--worker", "builder-a", "--wait-secs", "-1"],
            &["go-test", "--worker", "builder-a", "--wait-secs", "+10"],
            &["go-test", "--worker", "builder-a", "--wait-secs", "abc"],
            &["go-test", "--worker", "builder-a", "--wait-secs", "10.5"],
            &["go-test", "--worker", "builder-a", "--wait-secs", "3601"],
            &[
                "go-test",
                "--worker",
                "builder-a",
                "--wait-secs",
                "99999999",
            ],
            &[
                "python-test",
                "--worker",
                "builder-a",
                "--wait-secs",
                "30",
                "--wait-secs",
                "60",
            ],
            &[
                "go-build-cgo0",
                "--worker",
                "builder-a",
                "--artifact",
                "app",
                "--output",
                "./app",
            ],
            &[
                "python-test",
                "--worker",
                "builder-a",
                "--artifact",
                "app",
                "--output",
                "./app",
            ],
        ];
        for args in invalid_cases {
            let err = parse(args, None).expect_err(&format!("expected rejection for {args:?}"));
            assert_eq!(err.0, 2, "unexpected exit code for {args:?}: {}", err.1);
        }
    }
}
