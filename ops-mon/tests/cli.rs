use std::process::Command;

#[test]
fn usage_and_version() {
    let run = |arg| {
        Command::new(env!("CARGO_BIN_EXE_ops-mon"))
            .arg(arg)
            .output()
            .unwrap()
    };
    let help = run("--help");
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    for phrase in [
        "Usage:",
        "Example:",
        "local",
        "--config FILE",
        "--check",
        "--sample",
        "--mesh",
        "--help",
        "--version",
        "https://github.com/ndx-au/ops-mon/wiki",
    ] {
        assert!(text.contains(phrase), "missing {phrase}");
    }
    let version = run("--version");
    assert!(version.status.success());
    assert_eq!(
        version.stdout,
        format!("ops-mon {}\n", env!("CARGO_PKG_VERSION")).as_bytes()
    );
}

#[test]
fn usage_errors_exit_two() {
    for args in [
        &["--config"][..],
        &["--config", "--check"],
        &["--unknown"],
        &["unexpected-positional"],
        &["--check", "--check"],
        &["--help", "--unknown"],
        &["--mesh", "--check"],
        &["--mesh", "--sample"],
        &["--check", "--sample"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_ops-mon"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{args:?}");
        let stderr = String::from_utf8(result.stderr).unwrap();
        for phrase in [
            "Usage:",
            "Example:",
            "https://github.com/ndx-au/ops-mon/wiki",
        ] {
            assert!(
                stderr.contains(phrase),
                "missing {phrase} for {args:?}: {stderr}"
            );
        }
    }
}
