use std::process::Command;
#[test]
fn noninteractive() {
    for (args, expected) in [
        (vec![], 0),
        (vec!["--help"], 0),
        (vec!["--version"], 0),
        (vec!["--broken"], 2),
        (vec!["tui"], 2),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ops-man"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(expected), "{args:?}");
        if expected == 0 {
            assert!(!output.stdout.is_empty());
        } else {
            assert!(output.stdout.is_empty(), "{args:?}");
            let err = String::from_utf8_lossy(&output.stderr);
            assert!(err.contains("Usage:"), "{args:?}: {err}");
            assert!(err.contains("Example:"), "{args:?}: {err}");
            assert!(
                err.contains("https://github.com/ndx-au/ops-man/wiki"),
                "{args:?}: {err}"
            );
        }
    }
    for bad in [
        vec!["--bogus-flag"],
        vec!["services", "--id"],
        vec!["bogus"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ops-man"))
            .args(&bad)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{bad:?}");
        assert!(output.stdout.is_empty(), "{bad:?}");
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(err.contains("Usage:"), "{bad:?}: {err}");
        assert!(err.contains("Example:"), "{bad:?}: {err}");
        assert!(
            err.contains("https://github.com/ndx-au/ops-man/wiki"),
            "{bad:?}: {err}"
        );
        let json_out = Command::new(env!("CARGO_BIN_EXE_ops-man"))
            .args(&bad)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(json_out.status.code(), Some(2), "{bad:?} --json");
        assert!(json_out.stderr.is_empty(), "{bad:?} --json stderr");
        let val: serde_json::Value =
            serde_json::from_slice(&json_out.stdout).expect("valid JSON on error");
        assert_eq!(val["schema_version"], 1);
        assert_eq!(val["outcome"], "invalid");
    }
}
