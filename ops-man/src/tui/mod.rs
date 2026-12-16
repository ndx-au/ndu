//! Terminal lifecycle and operator interaction. The collector never draws.
mod render;

use crate::terminal_output::{NonblockingFd, ShutdownRequested, TerminalOutput};

use crossterm::{
    cursor::Show,
    event::{self, Event, KeyCode as Key, KeyEventKind, KeyModifiers},
    execute,
    style::ResetColor,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ops_man::action::{self, Plan};
use ops_man::mesh::{
    assemble_mesh_report,
    protocol::{MeshError, MeshTracker},
    sub::{MeshSubscriber, SubscriptionState, default_endpoint, mesh_disabled},
};
use ops_man::{Report, Request, Session, State, now_ms};
use ratatui::{Terminal, backend::CrosstermBackend};
use serde_json::Value;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    flag,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
    env,
    io::{self, BufWriter, IsTerminal, stdout},
    process::ExitCode,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy)]
pub struct Display {
    pub ascii: bool,
    pub plain: bool,
    pub standalone: bool,
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(
            TerminalOutput::best_effort(),
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}

struct NonblockingInput(rustix::fs::OFlags);

impl NonblockingInput {
    fn start() -> io::Result<Self> {
        use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};

        let flags = fcntl_getfl(io::stdin())?;
        fcntl_setfl(io::stdin(), flags | OFlags::NONBLOCK)?;
        Ok(Self(flags))
    }
}

impl Drop for NonblockingInput {
    fn drop(&mut self) {
        let _ = rustix::fs::fcntl_setfl(io::stdin(), self.0);
    }
}

struct Screen<'a> {
    terminal: Terminal<CrosstermBackend<BufWriter<TerminalOutput<'a>>>>,
    recovering_cursor: &'a Cell<bool>,
}

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        // Ratatui's cursor restore must also tolerate a stalled or closed PTY.
        self.recovering_cursor.set(true);
    }
}

// Drop within the thread scope, before it joins providers and subscriptions.
struct StopWorkers(Arc<AtomicBool>);
impl Drop for StopWorkers {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn run(mut request: Request, mut display: Display) -> ExitCode {
    if !io::stdin().is_terminal() || !stdout().is_terminal() {
        crate::terminal_output::report_error(&format!(
            "A terminal is required.\n{}\n",
            ops_man::USAGE_HINT
        ));
        return ExitCode::from(2);
    }
    display.plain |= env::var_os("NO_COLOR").is_some();
    request.command = "status".into();
    match session(request, display).or_else(handle_shutdown) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            crate::terminal_output::report_error(&format!("Terminal closed: {e}\n"));
            ExitCode::FAILURE
        }
    }
}

// A signal can arrive mid-frame. Only our writer's explicit cancellation
// means clean shutdown. Preserve real PTY failures, including output stalls.
fn handle_shutdown(error: io::Error) -> io::Result<()> {
    if error.get_ref().is_some_and(|e| e.is::<ShutdownRequested>()) {
        Ok(())
    } else {
        Err(error)
    }
}

#[test]
fn signal_during_draw_is_clean_but_output_failure_is_not() {
    use std::io::Write;
    let stop = AtomicBool::new(true);
    TerminalOutput::new(&stop)
        .write_all(b"frame")
        .or_else(handle_shutdown)
        .unwrap();
    assert!(handle_shutdown(io::Error::other("terminal shutdown requested")).is_err());
    assert!(handle_shutdown(io::ErrorKind::TimedOut.into()).is_err());
}

fn session(request: Request, display: Display) -> io::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        flag::register(signal, stop.clone())?;
    }
    let automatic = !display.standalone
        && !request.mesh
        && request.hosts.is_empty()
        && request.timeline.file.is_none()
        && request.fixture.is_none();
    let fleet_mode = request.mesh || automatic;
    let mut requests: Vec<Request> = Vec::new();
    if fleet_mode {
        requests.push(Request {
            command: "mesh".into(),
            hosts: Vec::new(),
            mesh: true,
            controls: false,
            confirm: false,
            ..request.clone()
        });
    }
    requests.extend(request.hosts.iter().map(|alias| Request {
        hosts: vec![alias.clone()],
        mesh: false,
        ..request.clone()
    }));
    requests.push(Request {
        hosts: Vec::new(),
        mesh: false,
        ..request
    });
    let count = requests.len();
    thread::scope(move |scope| {
        let mut targets = Vec::new();
        let _stop_workers = StopWorkers(stop.clone());
        let local = count - 1;
        let mut active = if automatic { local } else { 0 };
        for request in requests {
            let mut initial_report = Report::new(&request);
            if request.command == "mesh" {
                initial_report.host = "mesh".into();
            }
            let mut app = App::new(initial_report, display);
            app.multi = count > 1;
            app.automatic = automatic && request.command != "mesh";
            app.fixture = request.fixture.clone();
            app.replay = request.timeline.file.is_some();
            app.controls = request.controls
                && request.hosts.is_empty()
                && !request.mesh
                && request.timeline.file.is_none()
                && request.fixture.is_none()
                && app.report.mode == "live"
                && app.report.host == "local";
            if request.timeline.replay.is_some() {
                app.view = View::Events;
            }
            let (fetch, work) = mpsc::sync_channel::<Option<Plan>>(1);
            let (publish, updates) = mpsc::channel();
            let worker_stop = stop.clone();
            scope.spawn(move || {
                Session::with_shutdown(worker_stop.clone(), || {
                    if request.command == "mesh" {
                        let samples = Arc::new(Mutex::new((MeshTracker::default(), None)));
                        let receive_samples = samples.clone();
                        let endpoint = if request.fixture.is_none() {
                            default_endpoint()
                        } else {
                            Err("fixture")
                        };
                        let mut subscriber = endpoint.as_ref().ok().map(|path| {
                            MeshSubscriber::spawn_with_session(path.clone(), move |frames| {
                                if let Ok(mut samples) = receive_samples.lock() {
                                    let now = now_ms();
                                    for frame in frames {
                                        if let Err(error) = samples.0.apply_frame(frame, now) {
                                            samples.1 = Some(error);
                                        }
                                    }
                                }
                            })
                        });
                        while let Ok(_task) = work.recv() {
                            if worker_stop.load(Ordering::Relaxed) {
                                break;
                            }
                            let report = if request.fixture.is_some() {
                                ops_man::collect(&request)
                            } else {
                                let now = now_ms();
                                let mut samples = samples.lock().expect("mesh tracker worker lock");
                                let (tracker, decode_error) = &mut *samples;
                                let mut errors = Vec::new();
                                let mut transport_state = State::Unavailable;
                                let mut status = "Broker unavailable";
                                if let Some(sub) = &subscriber {
                                    if let Some(err) = decode_error.take() {
                                        transport_state = match err {
                                            MeshError::Oversized => State::Oversized,
                                            MeshError::UnsupportedVersion(_) => State::Unsupported,
                                            _ => State::Malformed,
                                        };
                                        errors.push(ops_man::Error {
                                            source: "mesh".into(),
                                            code: err.code().into(),
                                            message: err.message(),
                                        });
                                    }
                                    match sub.state() {
                                        SubscriptionState::Disabled => {
                                            *tracker = MeshTracker::default();
                                            status = "Mesh disabled by policy";
                                        }
                                        SubscriptionState::Starting => status = "Broker starting",
                                        SubscriptionState::RejectedEndpoint(why) => {
                                            transport_state = State::Denied;
                                            tracker.set_transport_status(
                                                "local_ipc",
                                                sub.retries(),
                                                Some("rejected_endpoint"),
                                            );
                                            errors.push(ops_man::Error {
                                                source: "mesh".into(),
                                                code: "rejected_endpoint".into(),
                                                message: why,
                                            });
                                        }
                                        SubscriptionState::Oversized(why) if errors.is_empty() => {
                                            transport_state = State::Oversized;
                                            tracker.set_transport_status(
                                                "local_ipc",
                                                sub.retries(),
                                                Some("oversized_frame"),
                                            );
                                            errors.push(ops_man::Error {
                                                source: "mesh".into(),
                                                code: "oversized".into(),
                                                message: why,
                                            });
                                        }
                                        SubscriptionState::Missing(why)
                                        | SubscriptionState::Unavailable(why)
                                            if errors.is_empty() =>
                                        {
                                            transport_state = State::Unavailable;
                                            tracker.set_transport_status(
                                                "local_ipc",
                                                sub.retries(),
                                                Some("transport_unavailable"),
                                            );
                                            errors.push(ops_man::Error {
                                                source: "mesh".into(),
                                                code: "unavailable".into(),
                                                message: why,
                                            });
                                        }
                                        SubscriptionState::Disconnected => {
                                            status = "Broker disconnected";
                                            tracker.set_transport_status(
                                                "local_ipc",
                                                sub.retries(),
                                                Some("transport_disconnected"),
                                            );
                                        }
                                        SubscriptionState::Connected => {
                                            if errors.is_empty() {
                                                transport_state = State::Fresh;
                                            }
                                            status = "Broker running";
                                            tracker.set_transport_status(
                                                "local_ipc",
                                                sub.retries(),
                                                None,
                                            );
                                        }
                                        _ => {}
                                    }
                                } else if let Err(why) = &endpoint {
                                    transport_state = State::Unavailable;
                                    errors.push(ops_man::Error {
                                        source: "mesh".into(),
                                        code: "unavailable".into(),
                                        message: (*why).into(),
                                    });
                                }
                                let mut base = Report::new(&request);
                                base.host = "mesh".into();
                                base.collected_ms = now;
                                if mesh_disabled() {
                                    *tracker = MeshTracker::default();
                                    status = "Mesh disabled by policy";
                                    transport_state = State::Unavailable;
                                }
                                let mut report = assemble_mesh_report(
                                    base,
                                    tracker,
                                    transport_state,
                                    errors,
                                    now,
                                );
                                report.data["broker_status"] = serde_json::json!(status);
                                report
                            };
                            if publish.send(report).is_err() {
                                break;
                            }
                        }
                        if let Some(mut sub) = subscriber.take() {
                            sub.shutdown();
                        }
                        return;
                    }
                    let mut history = Session::default();
                    while let Ok(task) = work.recv() {
                        if worker_stop.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Some(plan) = task
                            && publish.send(plan.confirm()).is_err()
                        {
                            break;
                        }
                        let report = history.refresh(&request, |early| {
                            let _ = publish.send(early);
                        });
                        if publish.send(report).is_err() {
                            break;
                        }
                    }
                })
            });
            targets.push(Target {
                app,
                fetch,
                updates,
                next: Instant::now(),
                failures: 0,
            });
        }
        let _output = NonblockingFd::start(libc::STDOUT_FILENO)?;
        enable_raw_mode()?;
        let _restore = Restore;
        execute!(TerminalOutput::new(&stop), EnterAlternateScreen)?;
        let recovering_cursor = Cell::new(false);
        let mut screen = Screen {
            terminal: Terminal::new(CrosstermBackend::new(BufWriter::new(
                TerminalOutput::new(&stop).with_recovery(&recovering_cursor),
            )))?,
            recovering_cursor: &recovering_cursor,
        };
        let mut dirty = true;
        while !stop.load(Ordering::Relaxed) {
            if automatic {
                let fleet = &mut targets[0];
                let changed = fleet.poll()?;
                if active != 0 && changed {
                    let state = fleet.app.fleet_summary();
                    targets[local].app.fleet_status = state;
                    dirty = true;
                } else if active == 0 {
                    dirty |= changed;
                }
            }
            let target = &mut targets[active];
            if !automatic || active != 0 {
                dirty |= target.poll()?;
            }
            let app = &mut target.app;
            if dirty {
                screen.terminal.draw(|frame| app.draw(frame))?;
                dirty = false;
            }
            let input = {
                let _input = NonblockingInput::start()?;
                let event = event::poll(Duration::from_millis(40))
                    .and_then(|ready| ready.then(event::read).transpose());
                match event {
                    Err(e)
                        if e.kind() == io::ErrorKind::Interrupted
                            && stop.load(Ordering::Relaxed) =>
                    {
                        break;
                    }
                    other => other?,
                }
            };
            if let Some(input) = input {
                match input {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == Key::Char('c') {
                            break;
                        }
                        if count > 1
                            && !app.editing
                            && !app.help
                            && !app.compact
                            && (matches!(k.code, Key::Char('[' | ']'))
                                || (automatic && k.code == Key::Char('f')))
                        {
                            app.pending = None;
                            if automatic {
                                let state = targets[0].app.fleet_summary();
                                targets[local].app.fleet_status = state;
                            }
                            active = (active
                                + if matches!(k.code, Key::Char(']' | 'f')) {
                                    1
                                } else {
                                    count - 1
                                })
                                % count;
                            dirty = true;
                            continue;
                        }
                        if k.code == Key::Char('r') && !app.editing && !app.help {
                            target.next = Instant::now();
                        }
                        if app.key(k.code) {
                            break;
                        }
                        dirty = true;
                    }
                    Event::Resize(..) => {
                        app.pending = None;
                        dirty = true;
                    }
                    _ => (),
                }
            }
        }
        Ok(())
    })
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum View {
    #[default]
    Overview,
    Resources,
    Services,
    Workloads,
    Events,
    Diagnostics,
}
const VIEWS: [View; 6] = [
    View::Overview,
    View::Resources,
    View::Services,
    View::Workloads,
    View::Events,
    View::Diagnostics,
];
impl View {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Resources => "Resources",
            Self::Services => "Services",
            Self::Workloads => "Workloads",
            Self::Events => "Events",
            Self::Diagnostics => "Diagnostics",
        }
    }
    fn field(self) -> &'static str {
        match self {
            Self::Services => "services",
            Self::Workloads => "workloads",
            Self::Events => "events",
            _ => "",
        }
    }
}

struct Target {
    app: App,
    fetch: mpsc::SyncSender<Option<Plan>>,
    updates: mpsc::Receiver<Report>,
    next: Instant,
    failures: u32,
}

impl Target {
    fn poll(&mut self) -> io::Result<bool> {
        let mut dirty = false;
        for report in self.updates.try_iter() {
            dirty = true;
            if action::VERBS.contains(&report.command.as_str()) {
                self.app.notice.clear();
                self.app.last_action = Some(report);
                continue;
            }
            self.failures = if report.sources.contains_key("ssh") {
                (self.failures + 1).min(4)
            } else {
                0
            };
            let delay = if report.command == "mesh" {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(5 << self.failures.saturating_sub(1))
            };
            self.app.refresh(report);
            self.next = Instant::now() + delay;
        }
        if !self.app.loading && (self.app.submit.is_some() || Instant::now() >= self.next) {
            self.fetch
                .send(self.app.submit.take())
                .map_err(|_| io::Error::other("collector stopped"))?;
            self.app.loading = true;
            dirty = true;
        }
        Ok(dirty)
    }
}

struct App {
    hints: bool,
    pin: bool,
    multi: bool,
    automatic: bool,
    fixture: Option<String>,
    replay: bool,
    fleet_status: String,
    report: Report,
    display: Display,
    view: View,
    last_good: BTreeMap<String, u64>,
    count: u64,
    loading: bool,
    nav: bool,
    help: bool,
    editing: bool,
    inspect: bool,
    query: String,
    notice: String,
    selected: Option<String>,
    sorted: bool,
    scroll: u16,
    compact: bool,
    narrow: bool,
    controls: bool,
    pending: Option<Plan>,
    submit: Option<Plan>,
    last_action: Option<Report>,
}

fn identity(row: &Value) -> String {
    if row.get("namespace").and_then(Value::as_str) == Some("mesh") {
        return format!("mesh|{}", row["peer"].as_str().unwrap_or("?"));
    }
    // A reused ID within a boot requires the conflicting evidence to match too.
    if row.get("occurrence").is_some() {
        return row.to_string();
    }
    format!(
        "{}|{}|{}|{}",
        row["host"], row["source"], row["boot_id"], row["id"]
    )
}

fn rows(report: &Report, view: View) -> &[Value] {
    if report.host == "mesh" && view == View::Overview {
        return report.data["peers"].as_array().map_or(&[], Vec::as_slice);
    }
    report.data[view.field()]
        .as_array()
        .map_or(&[], Vec::as_slice)
}

impl App {
    fn new(report: Report, display: Display) -> Self {
        Self {
            hints: true,
            pin: true,
            report,
            display,
            multi: false,
            automatic: false,
            fixture: None,
            replay: false,
            fleet_status: "Broker connecting".into(),
            view: View::Overview,
            last_good: BTreeMap::default(),
            count: 0,
            loading: false,
            nav: false,
            help: false,
            editing: false,
            inspect: false,
            query: String::new(),
            notice: String::new(),
            selected: None,
            sorted: false,
            scroll: 0,
            compact: false,
            narrow: false,
            controls: false,
            pending: None,
            submit: None,
            last_action: None,
        }
    }
    fn fleet_summary(&self) -> String {
        let summary = &self.report.data["summary"];
        let status =
            self.report.data["broker_status"]
                .as_str()
                .unwrap_or(if self.fixture.is_some() {
                    "Fixture replay"
                } else {
                    "Broker connecting"
                });
        let discovered = summary["total"].as_u64().unwrap_or(0);
        if status == "Broker running" && discovered == 0 {
            return "Waiting for live peers".into();
        }
        if discovered == 0 {
            return status.into();
        }
        let reporting = summary["reporting"].as_u64().unwrap_or(0);
        let stale = summary["telemetry_stale"].as_u64().unwrap_or(0);
        format!("{status} | {discovered} seen | {reporting} reporting | {stale} stale")
    }

    fn filtered(&self) -> Vec<&Value> {
        let query = self.query.to_lowercase();
        let mut result: Vec<_> = rows(&self.report, self.view)
            .iter()
            .filter(|r| {
                query.is_empty()
                    || [
                        "id",
                        "state",
                        "entity",
                        "source",
                        "reason",
                        "owner",
                        "observed_ms",
                        "boot_id",
                        "flags",
                        "relation",
                        "evidence_id",
                        "peer",
                        "label",
                        "session",
                        "freshness",
                        "pressure",
                        "availability",
                        "error",
                    ]
                    .iter()
                    .any(|key| {
                        !r[key].is_null() && r[key].to_string().to_lowercase().contains(&query)
                    })
            })
            .collect();
        if self.sorted {
            result.sort_by_key(|row| {
                (
                    row["state"].as_str().or_else(|| row["freshness"].as_str()),
                    row["id"].as_str(),
                )
            });
        }
        result
    }
    fn index(&self, items: &[&Value]) -> Option<usize> {
        let key = self.selected.as_ref()?;
        items.iter().position(|row| identity(row) == *key)
    }
    fn select(&mut self, delta: isize) {
        let items = self.filtered();
        let index = self
            .index(&items)
            .map(|i| i.saturating_add_signed(delta))
            .unwrap_or(0);
        self.selected = items
            .get(index.min(items.len().saturating_sub(1)))
            .map(|v| identity(v));
        self.scroll = 0;
    }
    fn refresh(&mut self, mut report: Report) {
        if self.pending.take().is_some() {
            self.notice = "Refresh canceled confirmation. Inspect again.".into();
        }
        self.loading = report.data["refresh_pending"] == true;
        if self.loading {
            // Keep inspections intact while their source is still pending.
            // The health strip marks these rows as previous observations.
            let fields: &[&str] = if report.data["pending_provider"] == "rcop" {
                &["resources", "workloads", "events"]
            } else {
                &["services"]
            };
            for &field in fields {
                if let Some(value) = self.report.data.get(field) {
                    report.data[field] = value.clone();
                }
            }
        } else {
            self.count += 1;
        }
        for (name, source) in &report.sources {
            if source.state == State::Fresh {
                self.last_good.insert(
                    name.clone(),
                    source.observed_ms.unwrap_or(report.collected_ms),
                );
            }
        }
        let old = self
            .selected
            .as_ref()
            .and_then(|id| {
                rows(&self.report, self.view)
                    .iter()
                    .find(|row| identity(row) == *id)
            })
            .map(|row| row["id"].as_str().unwrap_or("?").to_owned());
        self.report = report;
        if old.is_some() && self.index(&self.filtered()).is_none() {
            self.notice = format!(
                "{} left this list. Selection cleared.",
                old.unwrap_or_default()
            );
            self.inspect = false;
            self.selected = None;
            self.scroll = 0;
        } else if self.selected.is_none() && self.notice.is_empty() {
            self.select(0);
        }
    }
    fn switch(&mut self, view: View) {
        self.view = view;
        self.inspect = false;
        self.query.clear();
        self.notice.clear();
        self.selected = None;
        self.sorted = false;
        self.nav = false;
        self.select(0);
    }
    fn has_rows(&self) -> bool {
        !self.view.field().is_empty() || (self.report.host == "mesh" && self.view == View::Overview)
    }
    fn action_preview(&self, verb: &str) -> Result<Plan, &'static str> {
        if self.narrow {
            return Err("Resize to 80x24 to review the full confirmation");
        }
        if self.loading {
            return Err("Wait for refresh");
        }
        let items = self.filtered();
        let id = self
            .index(&items)
            .and_then(|i| items[i]["id"].as_str())
            .ok_or("Select a service")?;
        if self.last_action.as_ref().is_some_and(|last| {
            last.command == verb
                && last.data["id"] == id
                && (last.outcome == "indeterminate"
                    || ops_man::now_ms().saturating_sub(last.collected_ms) < 5000)
        }) {
            return Err("Already submitted. Check status before retrying.");
        }
        action::preview(&self.report, verb, id, self.controls)
    }
    fn key(&mut self, key: Key) -> bool {
        if !self.editing && self.pending.is_none() {
            match key {
                Key::Char('h' | 'H') => {
                    self.hints = !self.hints;
                    return false;
                }
                Key::Char('p') => {
                    self.pin = !self.pin;
                    return false;
                }
                Key::Char('w' | 'c') if self.compact => return false,
                _ => (),
            }
        }
        if self.editing {
            match key {
                Key::Esc => {
                    self.query.clear();
                    self.editing = false;
                }
                Key::Enter => self.editing = false,
                Key::Backspace => {
                    self.query.pop();
                }
                Key::Char(c) if self.query.len() < 100 && !c.is_control() => self.query.push(c),
                _ => (),
            }
            self.select(0);
            return false;
        }
        if key == Key::Char('q') {
            return true;
        }
        if self.help {
            if matches!(key, Key::Esc | Key::Char('?')) {
                self.help = false;
            }
            return false;
        }
        self.notice.clear();
        if let Some(plan) = self.pending.take() {
            if key == Key::Char('y') && self.action_preview(plan.verb).as_ref() == Ok(&plan) {
                self.submit = Some(plan);
                self.notice = "Revalidating target with Sleepi...".into();
                return false;
            }
            if matches!(key, Key::Esc | Key::Char('n' | 'y')) {
                self.notice = "Confirmation canceled".into();
                return false;
            }
        }
        match key {
            Key::Char(c @ ('w' | 'c'))
                if self.report.host == "local"
                    && self.view == View::Services
                    && self.inspect
                    && !self.nav =>
            {
                match self.action_preview(if c == 'w' { "wake" } else { "cancel" }) {
                    Ok(plan) => {
                        self.pending = Some(plan);
                        self.scroll = 0;
                    }
                    Err(why) => self.notice = why.into(),
                }
            }
            Key::Char(n @ '1'..='6') => self.switch(VIEWS[n as usize - '1' as usize]),
            Key::Char('?') => self.help = true,
            Key::Tab | Key::BackTab => self.nav = !self.nav,
            Key::Esc if self.inspect => {
                self.inspect = false;
                self.scroll = 0;
            }
            Key::Esc if self.nav => self.nav = false,
            Key::Esc if !self.query.is_empty() => {
                self.query.clear();
                self.select(0);
            }
            Key::Esc => self.switch(View::Overview),
            Key::Enter if self.nav => self.nav = false,
            Key::Left | Key::Right => {
                let i = (self.view as usize + if key == Key::Right { 1 } else { 5 }) % 6;
                let nav = self.nav;
                self.switch(VIEWS[i]);
                self.nav = nav;
            }
            Key::Up | Key::Down if self.nav => {
                let i = (self.view as usize + if key == Key::Down { 1 } else { 5 }) % 6;
                self.switch(VIEWS[i]);
                self.nav = true;
            }
            Key::Up | Key::Down if self.inspect || !self.has_rows() => {
                self.scroll =
                    self.scroll
                        .saturating_add_signed(if key == Key::Up { -1 } else { 1 });
            }
            Key::Up | Key::Down => self.select(if key == Key::Up { -1 } else { 1 }),
            Key::Char('w') if self.view == View::Overview && self.report.host != "mesh" => {
                self.switch(View::Workloads);
                self.inspect = self.selected.is_some();
            }
            Key::Enter if self.view == View::Overview && self.report.host != "mesh" => {
                self.switch(View::Services);
                if let Some(service) = rows(&self.report, self.view)
                    .iter()
                    .find(|row| row["state"] == "waiting")
                {
                    self.selected = Some(identity(service));
                }
                self.inspect = self.selected.is_some();
            }
            Key::Enter if self.selected.is_some() => {
                self.inspect = !self.inspect;
                self.scroll = 0;
            }
            Key::Char('/') if self.has_rows() => {
                self.editing = true;
                self.inspect = false;
                self.nav = false;
            }
            Key::Char('s') if self.has_rows() => self.sorted = !self.sorted,
            _ => (),
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refresh_tracks_identity_then_clears_vanished_selection() {
        let mut first = Report::new(&Request::default());
        first.data = json!({"services":[{"id":"build"},{"id":"cache"}]});
        let mut app = App::new(first.clone(), Display::default());
        app.switch(View::Services);
        app.key(Key::Enter);
        first.data["services"].as_array_mut().unwrap().reverse();
        app.refresh(first.clone());
        assert_eq!(app.index(&app.filtered()), Some(1));
        assert!(app.inspect);
        first.data["services"].as_array_mut().unwrap().pop();
        app.refresh(first);
        assert!(app.selected.is_none() && !app.inspect && app.notice.contains("build"));
    }
}
