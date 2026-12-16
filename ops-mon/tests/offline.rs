use std::{
    fs,
    process::{Command, Stdio},
};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ops-mon"))
}

#[test]
fn concurrent_examples() {
    let children = [
        ("local", "Grid profile, 1 host, 5s"),
        ("herdr", "Grid profile, 4 hosts, 5s"),
        ("moshi", "Slideshow profile, 3 hosts, 10s"),
        ("constrained", "Grid profile, 2 hosts, 15s"),
    ]
    .map(|(name, expected)| {
        let child = cli()
            .args(["--check", "--config", &format!("examples/{name}.json")])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        (child, expected)
    });
    for (child, expected) in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout).unwrap().contains(expected));
    }
}

#[test]
fn invalid_files_never_fall_back() {
    let dir = std::env::temp_dir().join(format!("ops-mon-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("fixture.json");
    let valid = r#"{"version":1,"hosts":[{"id":"desk","local":true}]}"#;
    for (field, fragment) in [
        ("version", r#""version":2"#),
        ("version", r#""vers\u0069on":1"#),
        ("title", r#""title":null"#),
        ("title", r#""title":" ""#),
        ("mode", r#""mode":{"grid":null}"#),
        ("columns", r#""columns":9"#),
        ("extra", r#""extra":true"#),
        ("metrics", r#""metrics":["cpu","cpu"]"#),
        ("metrics", r#""metrics":["nope"]"#),
        ("metrics", r#""metrics":[]"#),
        ("slideSeconds", r#""slideSeconds":1"#),
        ("refreshSeconds", r#""refreshSeconds":301"#),
        ("timeoutSeconds", r#""timeoutSeconds":0"#),
        ("staleSeconds", r#""staleSeconds":5"#),
        ("staleSeconds", r#""timeoutSeconds":20"#),
        ("parallelism", r#""parallelism":1.5"#),
        (
            "thresholds.cpu",
            r#""thresholds":{"cpu":{"warn":50,"critical":50}}"#,
        ),
        (
            "thresholds.cpu",
            r#""thresholds":{"cpu":{"warn":0,"critical":101}}"#,
        ),
        (
            "thresholds.load",
            r#""thresholds":{"load":{"warn":1,"critical":2}}"#,
        ),
        (
            "warn",
            r#""thresholds":{"cpu":{"warn":0,"warn":1,"critical":2}}"#,
        ),
        ("cpu", r#""thresholds":{"cpu":{},"cpu":{}}"#),
        ("collection.profile", r#""collection":{"profile":"turbo"}"#),
        (
            "collection.retryBaseSeconds",
            r#""collection":{"retryBaseSeconds":2}"#,
        ),
        (
            "collection.retryMaxSeconds",
            r#""collection":{"retryBaseSeconds":20,"retryMaxSeconds":10}"#,
        ),
        (
            "collection.retryMaxAttempts",
            r#""collection":{"retryMaxAttempts":17}"#,
        ),
        (
            "collection.controlPersistSeconds",
            r#""collection":{"controlPersistSeconds":1}"#,
        ),
        ("collection.extra", r#""collection":{"extra":true}"#),
    ] {
        let text = format!("{{{fragment},{}", &valid[1..]);
        fs::write(&path, &text).unwrap();
        let result = cli()
            .args(["--check", "--config"])
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{text}");
        let error = String::from_utf8(result.stderr).unwrap();
        assert!(
            error.contains("fixture.json") && error.contains(field),
            "{text}: {error}"
        );
    }
    for (field, host) in [
        ("id", r#"{"id":"a","local":true},{"id":"a","ssh":"b"}"#),
        ("id", r#"{"id":"a","id":"a","local":true}"#),
        ("local", r#"{"id":"a","local":true,"ssh":"b"}"#),
        ("local", r#"{"id":"a","local":false}"#),
        ("local", r#"{"id":"a"}"#),
        ("ssh", r#"{"id":"a","ssh":"-p"}"#),
        ("mount", r#"{"id":"a","local":true,"mount":"/a/../b"}"#),
        (
            "interface",
            r#"{"id":"a","local":true,"interface":"foo bar"}"#,
        ),
        ("label", r#"{"id":"a","local":true,"label":"\u001b[2J"}"#),
        ("other", r#"{"id":"a","local":true,"other":1}"#),
    ] {
        let text = format!(r#"{{"version":1,"hosts":[{host}]}}"#);
        fs::write(&path, &text).unwrap();
        for check in [false, true] {
            let mut cmd = cli();
            if check {
                cmd.arg("--check");
            }
            let result = cmd.arg("--config").arg(&path).output().unwrap();
            assert_eq!(result.status.code(), Some(2), "{text}");
            let error = String::from_utf8(result.stderr).unwrap();
            assert!(
                error.contains("fixture.json") && error.contains("hosts[") && error.contains(field),
                "{text}: {error}"
            );
        }
    }
    for text in ["{", r#"{"version":1,"hosts":[]}"#, "{} {}", valid] {
        fs::write(&path, text).unwrap();
        let result = cli()
            .current_dir(&dir)
            .env("HOME", &dir)
            .args(["--check", "--config"])
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(if text == valid { 0 } else { 2 })
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
    fs::remove_file(&path).unwrap();
    let result = cli().arg("--config").arg(&path).output().unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8(result.stderr)
            .unwrap()
            .contains("fixture.json")
    );
    fs::remove_dir(dir).unwrap();
}

#[test]
fn labels_need_visible_cells() {
    let path = std::env::temp_dir().join(format!("labels-{}.json", std::process::id()));
    for field in ["title", "label"] {
        for (label, valid) in [
            ("\u{200b}", false),
            (" \u{200b} \u{200d} ", false),
            ("\u{0301}", false),
            ("\u{2800}", false),
            ("Cafe\u{0301}", true),
            ("東京", true),
        ] {
            let mut config = serde_json::json!({"version":1,"hosts":[{"id":"node","local":true}]});
            if field == "title" {
                config[field] = label.into()
            } else {
                config["hosts"][0][field] = label.into()
            }
            fs::write(&path, config.to_string()).unwrap();
            let output = cli()
                .args(["--check", "--config"])
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(
                output.status.code(),
                Some(if valid { 0 } else { 2 }),
                "{field} {label:?}"
            );
            if !valid {
                let error = String::from_utf8(output.stderr).unwrap();
                assert!(
                    error.contains("labels-") && error.contains(field),
                    "{error}"
                );
            }
        }
    }
    fs::remove_file(path).unwrap();
}
