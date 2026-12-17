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

#[test]
fn readiness_explains_missing_providers() {
    let empty = std::env::temp_dir().join(format!("ops-man-empty-path-{}", std::process::id()));
    std::fs::create_dir(&empty).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ops-man"))
        .env_clear()
        .env("PATH", &empty)
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    std::fs::remove_dir(empty).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success());
    for provider in ["rcop", "sleepi"] {
        assert_eq!(report["sources"][provider]["state"], "unavailable");
        assert!(report["errors"].as_array().unwrap().iter().any(|error| {
            error["source"] == provider && error["message"] == "Provider binary not found"
        }));
    }
}

#[test]
fn event_archive_scope_and_exact_filters() {
    let bin = env!("CARGO_BIN_EXE_ops-man");
    let help = Command::new(bin)
        .args(["events", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("--id s1") && help.contains("--entity indexer"));

    let archive = Command::new(bin)
        .args(["events", "--fixture", "demo", "--export"])
        .output()
        .unwrap();
    assert!(archive.status.success());
    let path = std::env::temp_dir().join(format!("ops-man-archive-{}.json", std::process::id()));
    std::fs::write(&path, archive.stdout).unwrap();
    let events = |field, value| {
        let output = Command::new(bin)
            .args(["events", "--replay"])
            .arg(&path)
            .args([field, value, "--json"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["data"]["scope"], "events_only");
        report["data"]["events"].clone()
    };
    let selected = events("--id", "s1");
    assert_eq!(selected, events("--entity", "indexer"));
    assert_eq!(selected[0]["source"], "sleepi");
    assert_eq!(selected[0]["order_uncertain"], true);
    assert_eq!(events("--id", "indexer"), serde_json::json!([]));
    std::fs::remove_file(path).unwrap();
}
