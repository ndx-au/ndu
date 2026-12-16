use ops_man::{Request, State, collect_progress};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn progress_and_backoff() {
    // Run the reader in a fresh process so no global env mutation or real
    // provider lookup is needed by the test runner.
    if env::var_os("OPS_MAN_TEST_CHILD").is_none() {
        let root = env::temp_dir().join(format!("ops-man-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (name, body) in [
            ("rcop", "echo call >>calls; exec /bin/sleep 20"),
            ("sleepi", "echo '[]'"),
        ] {
            let path = root.join(name);
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let status = Command::new(env::current_exe().unwrap())
            .current_dir(&root)
            .env_clear()
            .env("OPS_MAN_TEST_CHILD", "1")
            .env("PATH", &root)
            .env("HOME", &root)
            .env("TMPDIR", &root)
            .args(["--exact", "progress_and_backoff"])
            .status()
            .unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(status.success());
        return;
    }
    let request = Request {
        command: "status".into(),
        ..Request::default()
    };
    let mut first = None;
    let start = Instant::now();
    let report = collect_progress(&request, |interim| {
        if interim.sources["sleepi"].state == State::Fresh {
            first = Some(start.elapsed());
        }
    });
    let timely = |duration: Duration| duration < Duration::from_secs(1);
    assert!(timely(first.unwrap()));
    assert!(!timely(start.elapsed()), "gating on final output must fail");
    assert_eq!(report.sources["rcop"].state, State::TimedOut);
    assert_eq!(report.exit_code(), 3);
    let repeated = ops_man::collect(&request);
    assert_eq!(repeated.sources["rcop"].state, State::TimedOut);
    let once = |calls: &str| calls.lines().count() == 1;
    assert!(once(&fs::read_to_string("calls").unwrap()));
    assert!(!once("call\ncall\n"), "duplicate probe must fail");
}
