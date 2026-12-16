use super::*;
use crate::sample::Raw;
use ratatui::{Terminal, backend::TestBackend};

fn screen(p: &Profile, obs: &Observation, time: u64) -> String {
    let mut terminal = Terminal::new(TestBackend::new(32, 16)).unwrap();
    terminal
        .draw(|frame| {
            View::new(p).draw(
                frame,
                p,
                std::slice::from_ref(obs),
                Duration::from_secs(time),
            )
        })
        .unwrap();
    let mut out = String::new();
    for row in terminal.backend().buffer().content.chunks(32) {
        for cell in row {
            out.push_str(cell.symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn pane_retains_age_but_drops_emphasis_after_failure() {
    let p=Profile::parse(r#"{"version":1,"hosts":[{"id":"desk","local":true,"mount":"/absent"}],"thresholds":{"cpu":{"warn":10,"critical":30}},"glyphs":"ascii","theme":"mono"}"#).unwrap();
    let mut obs = Observation::default();
    let sample = |stat| {
        Raw {
            stat,
            uptime: "100",
            io_pressure: "",
            memory_pressure: "",
            loadavg: "0.01",
            net_dev: "",
            meminfo: "SwapTotal: 0 kB\nSwapFree: 0 kB",
            disk: None,
            boot_id: "a",
        }
        .parse(&p.hosts[0])
    };
    obs.record(sample("cpu 0 0 0 0 0 0 0 0"), Duration::ZERO);
    let first = screen(&p, &obs, 0);
    assert!(first.is_ascii());
    for (key, expected) in [
        ("cpu", "?"),
        ("swap", "off"),
        ("/absent", "--"),
        ("io stall10s", "--"),
    ] {
        assert!(
            first
                .lines()
                .any(|l| l.contains(key) && l.contains(expected)),
            "{first}"
        );
    }
    obs.record(sample("cpu 30 0 0 60 10 0 0 0"), Duration::from_secs(1));
    let fresh = screen(&p, &obs, 1);
    assert!(
        fresh.contains("!!cpu") && fresh.contains("30.00%"),
        "{fresh}"
    );
    obs.record(
        Err(std::io::Error::other("offline")),
        Duration::from_secs(2),
    );
    for (time, tag) in [(2, "FAILED 1s"), (21, "STALE 20s")] {
        let retained = screen(&p, &obs, time);
        assert!(
            retained.contains(tag) && retained.contains("30.00%") && !retained.contains("!!"),
            "{retained}"
        );
    }
}

fn profile(count: usize) -> Profile {
    let hosts: Vec<_> = (1..=count)
        .map(|i| {
            serde_json::json!({
                "id":format!("host-{i}"), "local":true, "label":"端末".repeat(32)
            })
        })
        .collect();
    Profile::parse(&serde_json::json!({"version":1,"hosts":hosts,"glyphs":"unicode"}).to_string())
        .unwrap()
}

fn render(
    view: &mut View,
    p: &Profile,
    size: (u16, u16),
    obs: &[Observation],
    time: u64,
) -> String {
    let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
    terminal
        .draw(|frame| view.draw(frame, p, obs, Duration::from_secs(time)))
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(size.0 as usize)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(view: &mut View, p: &Profile, key: char, time: u64) {
    assert!(!view.key(KeyCode::Char(key).into(), p, Duration::from_secs(time)));
}

#[test]
fn every_host_is_reachable_in_order() {
    for count in [1, 4, 8, 64] {
        let mut p = profile(count);
        p.footer = false;
        let mut observations: Vec<_> = (0..count).map(|_| Observation::default()).collect();
        observations[count - 1].record(Err(std::io::Error::other("unreachable")), Duration::ZERO);
        for cap in [0, 1, 2] {
            p.columns = cap;
            let mut view = View::new(&p);
            for i in 1..=count {
                for size in [(80, 24), (120, 40), (40, 12), (32, 16), (24, 8)] {
                    let frame = render(&mut view, &p, size, &observations, 0);
                    let header = frame
                        .lines()
                        .find(|l| l.contains(&format!(">{i} 端")))
                        .unwrap_or_else(|| panic!("{size:?} host {i}\n{frame}"));
                    assert!(
                        header.contains(if i == count { "OFFLINE" } else { "WAIT" }),
                        "{frame}"
                    );
                    assert!(frame.contains(&format!("GRID {i}/{count} p")), "{frame}");
                    if cap != 0 {
                        assert!(
                            frame.lines().all(|line| line.matches("WAIT").count()
                                + line.matches("OFFLINE").count()
                                <= cap),
                            "{frame}"
                        );
                    }
                    if size == (80, 24) && count == 4 && cap == 0 {
                        assert!(
                            frame.contains("p1/1") && frame.matches("cpu").count() == 4,
                            "{frame}"
                        );
                    }
                }
                press(&mut view, &p, 'l', 0);
            }
            assert_eq!(view.selected, 0);
            assert!(!view.key(KeyCode::Left.into(), &p, Duration::ZERO));
            assert_eq!(view.selected, count - 1);
            for size in [(23, 8), (80, 7)] {
                assert!(render(&mut view, &p, size, &observations, 0).contains("Resize"));
            }
        }
    }
}

#[test]
fn metrics_obey_host_order_and_inclusive_thresholds() {
    let p=Profile::parse(r#"{"version":1,"hosts":[{"id":"desk","local":true,"metrics":["memoryPressure","ioPressure","load"]}],"thresholds":{"memoryPressure":{"warn":0,"critical":40},"ioPressure":{"warn":5,"critical":10}},"theme":"mono","glyphs":"ascii"}"#).unwrap();
    let mut obs = Observation::default();
    obs.record(Err(std::io::Error::other("offline")), Duration::ZERO);
    obs.record(
        Raw {
            stat: "cpu 0 0 0 0 0 0 0 0",
            uptime: "42",
            io_pressure: "some avg10=10.00",
            memory_pressure: "some avg10=0.00",
            loadavg: "0.01",
            net_dev: "",
            meminfo: "",
            disk: None,
            boot_id: "b",
        }
        .parse(&p.hosts[0]),
        Duration::from_secs(1),
    );
    let frame = screen(&p, &obs, 1);
    assert!(frame.contains("BACK 0s"), "{frame}");
    let mut lines = frame
        .lines()
        .skip(1)
        .filter(|l| l.contains('%') || l.contains("load"));
    let a = lines.next().unwrap();
    assert!(
        a.contains("! mem stall10s") && a.contains("0.00%"),
        "{frame}"
    );
    let b = lines.next().unwrap();
    assert!(
        b.contains("!!io stall10s") && b.contains("10.00%"),
        "{frame}"
    );
    assert!(lines.next().unwrap().contains("load 1m"));
    assert!(!frame.contains("cpu"));
}

#[test]
fn slides_honor_dwell_pause_focus_and_help() {
    let mut p = profile(3);
    let obs: Vec<_> = p.hosts.iter().map(|_| Observation::default()).collect();
    p.mode = Mode::Slideshow;
    for host in &mut p.hosts {
        host.ssh = Some(host.id.clone());
    }
    p.slide_seconds = 2;
    let mut view = View::new(&p);
    let sec = Duration::from_secs;
    let before = |time| sec(time) - Duration::from_millis(1);
    press(&mut view, &p, 'l', 1);
    assert!(!view.tick(&p, before(3)));
    assert_eq!(view.selected, 1);
    assert!(view.tick(&p, sec(3)));
    assert_eq!(view.selected, 2);
    assert!(view.tick(&p, sec(5)));
    assert_eq!(view.selected, 0);
    press(&mut view, &p, ' ', 6);
    assert!(!view.tick(&p, sec(100)));
    assert_eq!(view.selected, 0);
    assert!(render(&mut view, &p, (32, 16), &obs, 100).contains("SLIDE PAUSED 1/3"));
    view.key(KeyCode::Enter.into(), &p, sec(100));
    assert!(!view.key(KeyCode::BackTab.into(), &p, Duration::from_secs(101)));
    view.key(KeyCode::Esc.into(), &p, sec(102));
    assert!(view.paused && !view.focused && view.selected == 2);
    press(&mut view, &p, ' ', 103);
    assert!(!view.tick(&p, before(105)));
    view.key(KeyCode::Enter.into(), &p, sec(105));
    assert!(!view.tick(&p, sec(110)));
    assert!(render(&mut view, &p, (32, 16), &obs, 110).contains("FOCUS 3/3"));
    view.key(KeyCode::Enter.into(), &p, sec(111));
    press(&mut view, &p, '?', 112);
    assert!(!view.tick(&p, sec(120)));
    press(&mut view, &p, '?', 121);
    assert!(!view.tick(&p, before(123)));
    assert!(view.tick(&p, sec(123)));
    assert_eq!(view.selected, 0);
    assert!(view.tick(&p, sec(200)));
    assert!(!view.tick(&p, sec(200)));
    assert_eq!(view.selected, 1);
    press(&mut view, &p, 'g', 201);
    assert!(!view.tick(&p, sec(300)));
    assert_eq!(view.selected, 1);
}

#[test]
fn single_host_never_rotates_and_scroll_stops_at_last_metric() {
    let mut p = profile(1);
    let obs: Vec<_> = p.hosts.iter().map(|_| Observation::default()).collect();
    p.mode = Mode::Slideshow;
    let mut view = View::new(&p);
    assert!(!view.tick(&p, Duration::from_secs(600)));
    press(&mut view, &p, 'l', 600);
    let frame = render(&mut view, &p, (24, 8), &obs, 600);
    assert!(
        frame.contains("1 host") && frame.contains("1-4/6"),
        "{frame}"
    );
    press(&mut view, &p, 'j', 601);
    view.key(KeyCode::Down.into(), &p, Duration::from_secs(602));
    press(&mut view, &p, 'j', 603);
    let frame = render(&mut view, &p, (24, 8), &obs, 603);
    assert!(
        frame.contains("End") && frame.contains("3-6/6") && frame.contains("load 1m"),
        "{frame}"
    );
    view.key(KeyCode::Up.into(), &p, Duration::from_secs(604));
    assert_eq!(view.scroll, 1);
    press(&mut view, &p, 'k', 605);
    assert_eq!(view.scroll, 0);
    press(&mut view, &p, 'f', 606);
    let frame = render(&mut view, &p, (24, 8), &obs, 606);
    assert!(
        frame.contains("WAIT")
            && !frame.contains("q quit")
            && frame.contains("cpu")
            && frame.contains("load 1m"),
        "{frame}"
    );
    assert!(view.key(KeyCode::Char('q').into(), &p, Duration::from_secs(607)));
}

#[test]
fn mesh_peers_append_after_static_hosts_in_grid_and_slides() {
    use crate::mesh::MeshSession;
    use std::path::PathBuf;

    let static_profile = Profile::parse(
        r#"{"version":1,"hosts":[{"id":"local","local":true},{"id":"builder","ssh":"builder-a"}],"glyphs":"ascii","theme":"mono"}"#,
    )
    .unwrap();
    let state = std::env::temp_dir().join(format!(
        "ops-mon-view-mesh-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&state).unwrap();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/mesh/peers-multi.json");
    let session = MeshSession::from_fixture(&fixture, &state).unwrap();
    let mut display = static_profile.clone();
    display.hosts = session.extend_hosts(&static_profile.hosts);
    assert_eq!(display.hosts[0].id, "local");
    assert_eq!(display.hosts[1].id, "builder");
    assert!(display.hosts[1].ssh.is_some() && !display.hosts[1].mesh);
    assert!(
        display
            .hosts
            .iter()
            .skip(2)
            .all(|h| h.mesh && h.ssh.is_none())
    );
    assert!(display.hosts.iter().any(|h| h.label.contains("[lan]")));
    assert!(display.hosts.iter().any(|h| h.label.contains("[tailnet]")));

    let mut observations: Vec<_> = display
        .hosts
        .iter()
        .map(|_| Observation::default())
        .collect();
    session.apply_observations(&mut observations, Duration::from_secs(1));

    let mut view = View::new(&display);
    let grid = render(&mut view, &display, (80, 24), &observations, 1);
    assert!(grid.contains("GRID"), "{grid}");
    assert!(grid.contains("local") || grid.contains(">1"), "{grid}");
    // Mesh labels surface transport markers.
    assert!(
        grid.contains("lan") || grid.contains("mesh"),
        "expected mesh peer markers\n{grid}"
    );

    press(&mut view, &display, 's', 1);
    let slide = render(&mut view, &display, (80, 24), &observations, 1);
    assert!(slide.contains("SLIDE"), "{slide}");
    press(&mut view, &display, ' ', 2);
    // Pause holds selection; tick must not advance hosts.
    assert!(!view.tick(&display, Duration::from_secs(100)));
    assert_eq!(view.selected, 0);
    let paused = render(&mut view, &display, (80, 24), &observations, 100);
    assert!(
        paused.contains("PAUSED"),
        "expected paused slideshow with mesh peers\n{paused}"
    );

    // Known-bad: mesh peer must not become an SSH target.
    for peer in session.peers() {
        assert_eq!(
            MeshSession::ssh_fallback_attempt(&peer),
            Err("mesh peers are not SSH targets")
        );
    }
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn ndu_branding_and_narrow_fallbacks() {
    let unicode = Profile::parse(
        r#"{"version":1,"glyphs":"unicode","theme":"mono","hosts":[{"id":"desk","local":true}]}"#,
    )
    .unwrap();
    let ascii = Profile::parse(
        r#"{"version":1,"glyphs":"ascii","theme":"mono","hosts":[{"id":"desk","local":true}]}"#,
    )
    .unwrap();
    let obs = vec![Observation::default()];

    let mut view = View::new(&unicode);
    let wide = render(&mut view, &unicode, (80, 24), &obs, 0);
    assert!(wide.contains("NDU · OPS MON"), "{wide}");
    assert!(wide.contains("desk") && wide.contains("WAIT"), "{wide}");

    let mut ascii_view = View::new(&ascii);
    let split = render(&mut ascii_view, &ascii, (40, 12), &obs, 0);
    assert!(split.contains("NDU - OPS MON"), "{split}");
    assert!(
        split.contains("desk") && split.contains("WAIT") && split.contains("cpu"),
        "{split}"
    );

    let portrait = render(&mut ascii_view, &ascii, (32, 16), &obs, 0);
    assert!(
        portrait.contains("OPS MON") && !portrait.contains("NDU"),
        "{portrait}"
    );
    assert!(
        portrait.contains("desk") && portrait.contains("WAIT") && portrait.contains("cpu"),
        "{portrait}"
    );

    let tiny = render(&mut ascii_view, &ascii, (20, 6), &obs, 0);
    assert!(tiny.contains("Resize 24x8  q quit"), "{tiny}");
}

#[test]
fn mixed_linux_and_macos_fleet_grid_and_slideshow() {
    use crate::sample::{Usage, from_darwin_counters};

    let p = Profile::parse(
        r#"{
            "version": 1,
            "mode": "grid",
            "columns": 2,
            "glyphs": "ascii",
            "theme": "mono",
            "hosts": [
                {"id": "linux-box", "label": "linux-box", "local": true},
                {"id": "mac-warm", "label": "mac-warm", "ssh": "mac-warm", "metrics": ["cpu", "memory", "swap", "disk", "ioPressure", "memoryPressure", "load", "uptime", "networkRx", "networkTx"]},
                {"id": "mac-cold", "label": "mac-cold", "ssh": "mac-cold"}
            ]
        }"#,
    )
    .unwrap();

    // 1. Linux host: warmed up with full counters.
    let mut linux_obs = Observation::default();
    let linux_raw_1 = Raw {
        stat: "cpu 100 0 0 100 0 0 0 0",
        meminfo: "MemTotal: 100 kB\nMemAvailable: 25 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
        io_pressure: "some avg10=1.50",
        memory_pressure: "some avg10=0.25",
        loadavg: "0.80",
        uptime: "100",
        net_dev: "eth0: 100 0 0 0 0 0 0 0 50",
        boot_id: "linux-boot",
        disk: Some(Usage { used: 4, total: 10 }),
    };
    let linux_raw_2 = Raw {
        stat: "cpu 130 0 0 170 0 0 0 0",
        uptime: "102",
        net_dev: "eth0: 1124 0 0 0 0 0 0 0 50",
        ..linux_raw_1
    };
    linux_obs.record(linux_raw_1.parse(&p.hosts[0]), Duration::from_secs(0));
    linux_obs.record(linux_raw_2.parse(&p.hosts[0]), Duration::from_secs(2));

    // 2. macOS host warmed up: valid CPU, mem, swap, disk, load; unavailable PSI and network.
    let mut mac_warm_obs = Observation::default();
    let mem = Some(Usage {
        used: 8 * 1024,
        total: 16 * 1024,
    });
    let swap = Some(Usage {
        used: 512,
        total: 2048,
    });
    let disk = Some(Usage {
        used: 40,
        total: 100,
    });
    mac_warm_obs.record(
        Ok(from_darwin_counters(
            1700000000,
            200.0,
            [100, 20, 80, 0],
            mem,
            swap,
            disk,
            Some(1.25),
        )),
        Duration::from_secs(0),
    );
    mac_warm_obs.record(
        Ok(from_darwin_counters(
            1700000000,
            202.0,
            [125, 25, 130, 0],
            mem,
            swap,
            disk,
            Some(1.30),
        )),
        Duration::from_secs(2),
    );

    // 3. macOS host on first insufficient interval (warming_up): cpu is '?' (never 0.00%), PSI/net are '--'.
    let mut mac_cold_obs = Observation::default();
    mac_cold_obs.record(
        Ok(from_darwin_counters(
            1700000500,
            45.0,
            [50, 10, 40, 0],
            mem,
            None,
            None,
            Some(0.50),
        )),
        Duration::from_secs(2),
    );

    let obs = vec![linux_obs, mac_warm_obs, mac_cold_obs];
    let mut view = View::new(&p);

    // Grid at 120x40 and 80x24: all 3 hosts visible in order, no fabricated 0.00% on mac-cold.
    for size in [(120, 40), (80, 24)] {
        let grid = render(&mut view, &p, size, &obs, 2);
        assert!(grid.contains("GRID 1/3"), "{grid}");
        assert!(
            grid.contains(">1 linux-box") && grid.contains("30.00%"),
            "{grid}"
        );
        assert!(
            grid.contains(" 2 mac-warm") && grid.contains("37.50%"),
            "{grid}"
        );
        assert!(grid.contains(" 3 mac-cold"), "{grid}");
        // Verify mac-cold shows '?' for cpu and '--' for unavailable PSI/network, never '0.00%' or '0B/s'.
        let cold_cpu_line = grid
            .lines()
            .filter(|l| l.contains("cpu") && l.contains("?"))
            .count();
        assert!(
            cold_cpu_line >= 1,
            "expected '?' for warming_up mac-cold:\n{grid}"
        );
        assert!(
            !grid.contains(" 0.00%"),
            "fabricated 0.00% in grid:\n{grid}"
        );
        assert!(!grid.contains(" 0B/s"), "fabricated 0B/s in grid:\n{grid}");
    }

    // Switch to slideshow ('s'), step to mac-warm ('l') and mac-cold ('l'), pause (' '), focus (Enter).
    press(&mut view, &p, 's', 2);
    let slide1 = render(&mut view, &p, (80, 24), &obs, 2);
    assert!(
        slide1.contains("SLIDE 1/3") && slide1.contains(">1 linux-box"),
        "{slide1}"
    );

    press(&mut view, &p, 'l', 2);
    let slide2 = render(&mut view, &p, (80, 24), &obs, 2);
    assert!(
        slide2.contains("SLIDE 2/3") && slide2.contains(">2 mac-warm"),
        "{slide2}"
    );
    assert!(slide2.contains("37.50%"), "{slide2}");
    assert!(
        slide2
            .lines()
            .any(|l| l.contains("io stall10s") && l.contains("--")),
        "{slide2}"
    );
    assert!(
        slide2.lines().any(|l| l.contains("rx") && l.contains("--")),
        "{slide2}"
    );

    press(&mut view, &p, 'l', 2);
    let slide3 = render(&mut view, &p, (40, 12), &obs, 2);
    assert!(
        slide3.contains("SLIDE 3/3") && slide3.contains(">3 mac-cold"),
        "{slide3}"
    );
    assert!(
        slide3.lines().any(|l| l.contains("cpu") && l.contains("?")),
        "{slide3}"
    );
    assert!(!slide3.contains(" 0.00%"), "{slide3}");

    // Pause preserves selection across dwell expiry.
    press(&mut view, &p, ' ', 2);
    assert!(!view.tick(&p, Duration::from_secs(20)));
    let paused = render(&mut view, &p, (32, 16), &obs, 20);
    assert!(paused.contains("SLIDE PAUSED 3/3"), "{paused}");

    // Below-minimum resize renders resize prompt cleanly.
    let tiny = render(&mut view, &p, (20, 6), &obs, 20);
    assert!(tiny.contains("Resize 24x8  q quit"), "{tiny}");

    // Return to focus and grid.
    assert!(!view.key(KeyCode::Enter.into(), &p, Duration::from_secs(20)));
    let focused = render(&mut view, &p, (80, 24), &obs, 20);
    assert!(focused.contains("FOCUS 3/3"), "{focused}");
    press(&mut view, &p, 'g', 20);
    let back_grid = render(&mut view, &p, (80, 24), &obs, 20);
    assert!(back_grid.contains("GRID 3/3"), "{back_grid}");
}

#[test]
fn expired_mesh_selection_returns_to_a_visible_host() {
    let mut p = profile(3);
    p.mode = Mode::Slideshow;
    let mut view = View::new(&p);
    view.selected = 2;
    view.paused = true;
    p.hosts.truncate(1);
    assert!(view.tick(&p, Duration::ZERO));
    assert_eq!(view.selected, 0);
    let mut terminal = Terminal::new(TestBackend::new(32, 16)).unwrap();
    terminal
        .draw(|frame| view.draw(frame, &p, &[Observation::default()], Duration::ZERO))
        .unwrap();
}

#[test]
fn compact_local_tabs_and_focus_return_survive_resize() {
    let p = profile(2);
    let obs = vec![Observation::default(); 2];
    let mut view = View::new(&p);
    press(&mut view, &p, 'l', 0);
    view.key(KeyCode::Enter.into(), &p, Duration::ZERO);
    for (key, label) in [
        ('1', "Overview"),
        ('2', "Processes"),
        ('3', "CPU core"),
        ('4', "Device activity"),
        ('5', "Network"),
        ('6', "Trends"),
    ] {
        press(&mut view, &p, key, 0);
        for size in [(40, 12), (32, 16), (132, 42)] {
            let frame = render(&mut view, &p, size, &obs, 0);
            assert!(
                frame.contains(label) && frame.contains("LOCAL WAIT"),
                "{frame}"
            );
            assert!(
                frame.contains("Esc return") && !frame.contains("Space pause"),
                "{frame}"
            );
        }
    }
    view.key(KeyCode::Esc.into(), &p, Duration::ZERO);
    assert_eq!(view.selected, 1);
    assert!(render(&mut view, &p, (80, 24), &obs, 0).contains("GRID 2/2"));
    view.key(KeyCode::Enter.into(), &p, Duration::ZERO);
    assert!(render(&mut view, &p, (40, 12), &obs, 0).contains("[6] Trends"));
}

#[test]
fn live_fleet_transitions_keep_explicit_views() {
    let p = profile(2);
    let mut view = View::new(&p);
    let waiting = MeshAvailability::Unavailable {
        reason: "test".into(),
    };
    let active = MeshAvailability::Active {
        scenario: "test".into(),
    };
    view.update_mesh(true, false, &waiting, &p, Duration::ZERO);
    assert!(view.diagnostic_target(&p).is_some());
    view.update_mesh(true, true, &active, &p, Duration::ZERO);
    assert!(view.diagnostic_target(&p).is_none());
    press(&mut view, &p, 's', 0);
    assert_eq!(view.mode, Mode::Slideshow);
    view.update_mesh(true, false, &active, &p, Duration::ZERO);
    assert!(view.diagnostic_target(&p).is_none());
    press(&mut view, &p, 'a', 0);
    view.update_mesh(true, false, &active, &p, Duration::ZERO);
    assert!(view.diagnostic_target(&p).is_some());
    view.update_mesh(true, true, &active, &p, Duration::ZERO);
    assert_eq!(view.mode, Mode::Grid);
    press(&mut view, &p, 'd', 0);
    view.update_mesh(true, true, &active, &p, Duration::ZERO);
    assert!(view.diagnostic_target(&p).is_some());
    press(&mut view, &p, 'g', 0);
    assert_eq!(view.mode, Mode::Grid);
    assert!(view.diagnostic_target(&p).is_none());
}

#[test]
fn grid_sort_reorders_cards_without_moving_selection() {
    let p = profile(3);
    let mut view = View::new(&p);
    let mut observations = vec![Observation::default(); 3];
    for (index, cpu) in [(0, 40.), (2, 70.)] {
        observations[index].record_mesh(
            "test".into(),
            0,
            crate::mesh::OpsMonProvider {
                cpu_percent: Some(cpu),
                age_ms: Some(0),
                present: true,
                ..Default::default()
            },
            Duration::ZERO,
            Duration::ZERO,
        );
    }
    press(&mut view, &p, 'o', 0);
    press(&mut view, &p, 'o', 0);
    let grid = render(&mut view, &p, (80, 24), &observations, 0);
    assert!(grid.contains("Sort: CPU"), "{grid}");
    assert_eq!(view.grid_order, [2, 0, 1]);
    assert_eq!(view.selected, 0);
    assert!(!view.key(KeyCode::Left.into(), &p, Duration::ZERO));
    assert_eq!(view.selected, 2);
}

#[test]
fn hints_toggle_without_moving_hosts() {
    let p = profile(2);
    let mut view = View::new(&p);
    let obs = vec![Observation::default(); 2];
    for key in ['h', 'H'] {
        assert!(render(&mut view, &p, (120, 36), &obs, 0).contains("ops-mon --sample-all"));
        press(&mut view, &p, key, 0);
        assert!(!render(&mut view, &p, (120, 36), &obs, 0).contains("ops-mon --sample-all"));
        press(&mut view, &p, key, 0);
        assert_eq!(view.selected, 0);
    }
}
