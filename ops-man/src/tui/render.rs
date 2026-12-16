use super::{App, Display, VIEWS, View, rows};
use ops_man::State;
use ratatui::{
    Frame,
    layout::{Constraint::*, Layout, Rect},
    style::{Color, Style, Stylize},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};
use serde_json::Value;
use std::collections::BTreeMap;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const DARK: Color = Color::Rgb(11, 14, 17);
const INK: Color = Color::Rgb(226, 232, 240);
const AMBER: Color = Color::Rgb(245, 158, 11);
const CYAN: Color = Color::Rgb(6, 182, 212);
const GREEN: Color = Color::Rgb(16, 185, 129);
const SLATE: Color = Color::Rgb(125, 143, 167);
const RED: Color = Color::Rgb(239, 68, 68);
const NDX_ASCII_78: &str = include_str!("../../docs/branding/ndx-ascii-78.txt");
const NDX_ASCII_80: &str = include_str!("../../docs/branding/ndx-ascii-80.txt");

fn brand_mark(width: u16, height: u16, ascii: bool) -> Option<&'static str> {
    if ascii || height < 42 {
        return None;
    }
    if width >= 83 {
        Some(NDX_ASCII_80)
    } else if width >= 80 {
        Some(NDX_ASCII_78)
    } else {
        None
    }
}
const ASCII: border::Set = border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    horizontal_top: "-",
    horizontal_bottom: "-",
    vertical_left: "|",
    vertical_right: "|",
};

fn prov_tag(v: &Value) -> &'static str {
    match v.as_str() {
        Some("fresh") => "OK",
        Some("stale") => "STL",
        Some("expired") => "EXP",
        Some("unknown") => "UNK",
        Some("malformed") => "ERR",
        _ => "N/A",
    }
}

fn value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "N/A".into(),
        _ => v.to_string(),
    }
}
fn bytes(v: &Value) -> String {
    let Some(n) = v.as_u64() else {
        return "N/A".into();
    };
    let mut size = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if size < 1024.0 {
            return format!("{size:.1} {unit}");
        }
        size /= 1024.0;
    }
    "N/A".into()
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}Z", s / 3600 % 24, s / 60 % 60, s % 60)
}

fn age(now: u64, ms: Option<u64>) -> String {
    match ms {
        Some(t) if now >= t => format!("{}s ago", (now - t) / 1000),
        Some(_) => "clock skew".into(),
        None => "age unknown".into(),
    }
}

impl Display {
    fn clean(self, text: &str) -> String {
        text.chars()
            .map(|c| {
                if c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                    || (self.ascii && !c.is_ascii())
                {
                    '?'
                } else {
                    c
                }
            })
            .collect()
    }
    fn column(self, s: &str, width: usize) -> String {
        let s = self.clean(s);
        let mut used = 0;
        let mut result = String::new();
        for c in s.chars() {
            let size = c.width().unwrap_or(0);
            if used + size > width {
                break;
            }
            result.push(c);
            used += size;
        }
        result.push_str(&" ".repeat(width.saturating_sub(result.width())));
        result
    }
    fn color(self, color: Color) -> Style {
        if self.plain {
            Style::default()
        } else {
            Style::default().fg(color).bg(DARK)
        }
    }
    fn focus(self) -> Style {
        if self.plain {
            Style::default().bold().reversed()
        } else {
            Style::default().fg(DARK).bg(AMBER).bold()
        }
    }
    fn pane(self, frame: &mut Frame, rect: Rect, title: &str, focus: bool) -> Rect {
        let label = if focus {
            format!(" > {title} ")
        } else {
            format!(" {title} ")
        };
        let panel = Block::bordered()
            .border_set(if self.ascii { ASCII } else { border::PLAIN })
            .border_style(self.color(if focus { AMBER } else { SLATE }))
            .title(Span::styled(self.clean(&label), self.color(AMBER).bold()));
        let inner = panel.inner(rect);
        frame.render_widget(panel, rect);
        inner
    }
    fn line(self, frame: &mut Frame, rect: Rect, index: u16, text: &str, style: Style) {
        if index < rect.height {
            frame.render_widget(
                Paragraph::new(self.clean(text)).style(style),
                Rect::new(rect.x, rect.y + index, rect.width, 1),
            );
        }
    }
    fn meter(self, available: &Value, total: &Value) -> String {
        let (Some(avail), Some(total)) = (available.as_u64(), total.as_u64()) else {
            return "[N/A]".into();
        };
        if total == 0 || avail > total {
            return "[N/A]".into();
        }
        let n = ((avail as u128 * 12) / total as u128) as usize;
        let fill = if self.ascii { "#" } else { "█" };
        format!("[{}{}]", fill.repeat(n), ".".repeat(12 - n))
    }
}

impl App {
    pub(super) fn draw(&mut self, frame: &mut Frame) {
        let d = self.display;
        let mut area = frame.area();
        self.compact = area.width < 32 || area.height < 12;
        self.narrow = area.width < 80 || area.height < 24;
        frame.render_widget(Block::default().style(d.color(INK)), area);
        let (meaning, op) = match self.view {
            View::Overview => ("Provider health", "status"),
            View::Resources => ("Capacity and pressure", "resources"),
            View::Services => ("Service state and waits", "services"),
            View::Workloads => ("Workload limits", "workloads"),
            View::Events => ("Recent transitions", "events"),
            View::Diagnostics => ("Provider availability", "doctor"),
        };
        let target = if let Some(f) = &self.fixture {
            format!(" --fixture {f}")
        } else if self.report.host == "local" {
            String::new()
        } else if ops_man::remote::valid(&self.report.host) {
            format!(" --host {}", self.report.host)
        } else {
            String::new()
        };
        let command = if self.report.host == "mesh" {
            "ops-man mesh --json".to_owned()
        } else if self.replay {
            "Replay only".into()
        } else {
            format!("ops-man {op}{target} --json")
        };
        let problem = self
            .report
            .sources
            .iter()
            .find(|(_, v)| v.state != State::Fresh);
        let banner = if self.pin
            && let Some((name, provider)) = problem
        {
            format!("! {name} {:?}", provider.state)
        } else {
            meaning.into()
        };
        if self.compact {
            let rows = self.filtered();
            let selected = self
                .index(&rows)
                .and_then(|i| rows.get(i))
                .or_else(|| rows.first());
            let detail = selected
                .map(|v| format!("{} {}", value(&v["id"]), value(&v["state"])))
                .unwrap_or_else(|| format!("{} sources", self.report.sources.len()));
            let prompt = if self.editing {
                format!("/{}", self.query)
            } else if self.pending.is_some() {
                "Esc cancel".into()
            } else if self.help {
                "1-6 view / find s sort".into()
            } else {
                detail
            };
            let mut lines = vec![
                d.column(
                    &format!("{} {}", self.view.title(), self.report.host),
                    area.width as usize,
                ),
                self.report.outcome.clone(),
                d.column(&banner, area.width as usize),
                d.column(&prompt, area.width as usize),
            ];
            if self.hints {
                lines.push("1-6 view h hints q quit".into());
                lines.push(d.clean(&command));
            }
            frame.render_widget(
                Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>())
                    .wrap(Wrap { trim: true })
                    .style(d.color(INK)),
                area,
            );
            return;
        }
        if self.hints && !self.editing && self.pending.is_none() {
            area.height -= 2;
            d.line(
                frame,
                Rect::new(area.x, area.bottom(), area.width, 1),
                0,
                &format!(" {banner} | h hints  p pin"),
                d.color(AMBER),
            );
            d.line(
                frame,
                Rect::new(area.x, area.bottom() + 1, area.width, 1),
                0,
                &format!(" {command}"),
                d.color(CYAN),
            );
        }
        // The status prompt is replaced by filters and notices. Keep the full
        // target in the header even when it exceeds the compact host column.
        let r = &self.report;
        if self.narrow {
            self.narrow(frame, area);
            return;
        }
        let mode = if self.replay {
            "EVENTS ONLY".into()
        } else if self.fixture.as_deref() == Some("demo") {
            "DEMO".into()
        } else {
            r.mode.to_uppercase()
        };
        let long_host = self.multi && r.host.len() > 14;
        let [header, target, health, tabs, body, status, footer] = Layout::vertical([
            Length(1),
            Length(u16::from(long_host)),
            Length(1),
            Length(1),
            Min(1),
            Length(1),
            Length(1),
        ])
        .areas(area);
        let heading = if long_host {
            d.line(
                frame,
                target,
                0,
                &format!(" Target  {}", r.host),
                d.color(CYAN).bold(),
            );
            "SSH"
        } else {
            r.host.as_str()
        };
        let stamp = if self.count == 0 {
            "loading".to_string()
        } else {
            clock(r.collected_ms)
        };
        let brand = if d.ascii {
            " [NDX] OPS MAN "
        } else {
            " NDX // OPS MAN "
        };
        frame.render_widget(
            Line::from(vec![
                Span::styled(brand, d.color(AMBER).bold()),
                Span::styled(format!(" {} ", d.column(heading, 14)), d.color(INK)),
                Span::styled(
                    format!(
                        "[{}] ",
                        if d.standalone {
                            "STANDALONE".into()
                        } else {
                            d.clean(&r.mode.to_uppercase())
                        }
                    ),
                    d.color(CYAN),
                ),
                Span::styled(
                    if self.controls {
                        "[CONTROLS] "
                    } else {
                        "[READ-ONLY] "
                    },
                    d.color(AMBER),
                ),
                Span::raw(format!("Refresh {stamp} #{}", self.count)),
                Span::styled(
                    if mode == r.mode.to_uppercase() || d.standalone {
                        String::new()
                    } else {
                        format!(" [{mode}]")
                    },
                    d.color(CYAN),
                ),
            ]),
            header,
        );
        let mut line = Line::default();
        if let Some(transport) = r.sources.get("ssh") {
            line.push_span(Span::styled(
                format!(" SSH [{:?}]   6 Diagnostics   r Retry", transport.state).to_uppercase(),
                d.color(RED).bold(),
            ));
        } else if self.replay {
            line.push_span(" Events-only replay | Archived observations");
        } else if r.host == "mesh" {
            let s = &r.data["summary"];
            let state_color = match r.outcome.as_str() {
                "ok" => GREEN,
                "partial" => AMBER,
                _ => RED,
            };
            line.push_span(" Mesh ");
            line.push_span(Span::styled(
                format!("[{}] ", d.clean(&r.outcome.to_uppercase())),
                d.color(state_color).bold(),
            ));
            line.push_span(format!(
                "Seen {}  Reporting {}  Stale {}  Expired {}",
                value(&s["total"]),
                value(&s["reporting"]),
                value(&s["telemetry_stale"]),
                value(&s["expired"]),
            ));
        } else {
            for (id, name) in [("rcop", "Resource Cop"), ("sleepi", "Sleepi")] {
                let state = r.sources.get(id).map(|s| s.state);
                let color = match state {
                    Some(State::Fresh) => GREEN,
                    Some(State::Stale | State::ClockSkew) => AMBER,
                    None => SLATE,
                    _ => RED,
                };
                let tag = state
                    .map(|s| format!("{s:?}").to_uppercase())
                    .unwrap_or_else(|| {
                        if self.count > 0 {
                            "PREVIOUS".into()
                        } else {
                            "LOADING".into()
                        }
                    });
                line.push_span(format!(" {name} "));
                line.push_span(Span::styled(format!("[{tag}] "), d.color(color).bold()));
            }
            if self.loading {
                line.push_span(" Collecting...");
            } else {
                line.push_span(format!(" [{}]", d.clean(&r.outcome.to_uppercase())));
            }
        }
        if r.host != "local" {
            line.push_span(" Clock uncertain");
        }
        frame.render_widget(line, health);
        let mut line = Line::default();
        for (i, v) in VIEWS.iter().enumerate() {
            let name = format!("{} {}", i + 1, v.title());
            line.push_span(if self.view == *v {
                Span::styled(format!("[{name}]"), d.focus())
            } else {
                Span::styled(format!(" {name} "), d.color(INK))
            });
        }
        frame.render_widget(line, tabs);

        if let Some(plan) = &self.pending {
            self.text(
                frame,
                body,
                "CONFIRM / SLEEPI",
                vec![
                    format!("Operation   {}", plan.verb),
                    "Host        local".into(),
                    format!("Service     {}", plan.id),
                    format!("State       {}", plan.state),
                    String::new(),
                    plan.consequence.into(),
                    String::new(),
                    "y Confirm once     Esc Cancel".into(),
                ],
            );
        } else if self.help {
            self.help_screen(frame, body);
        } else if self.count == 0 && r.sources.is_empty() {
            d.line(frame, body, 1, " Loading providers...", d.color(CYAN));
        } else {
            match self.view {
                View::Overview => self.overview(frame, body),
                View::Resources | View::Diagnostics => self.information(frame, body),
                _ => self.list(frame, body),
            }
        }
        let prompt = if self.pending.is_some() {
            " Review the service and consequence before confirming".into()
        } else if self.editing {
            format!(" / {}_", self.query)
        } else if !self.notice.is_empty() {
            format!(" ! {}", self.notice)
        } else if let Some(last) = &self.last_action {
            format!(
                " Last {}  {}  {}  {}",
                clock(last.collected_ms),
                last.command,
                value(&last.data["result"]),
                value(&last.data["id"])
            )
        } else if self.nav {
            " > Navigation   Use arrows to choose a view, Enter to focus content".into()
        } else if !self.query.is_empty() {
            format!(" Filter / {}   Esc clears", self.query)
        } else if r.host == "mesh" && self.fixture.is_none() {
            format!(" [ ] Switch target | {}", self.fleet_summary())
        } else if self.view == View::Diagnostics && !self.replay && self.fixture.is_none() {
            " Read-only demo   ops-man tui --fixture demo".into()
        } else if self.automatic {
            format!(" f Fleet | {}", self.fleet_status)
        } else if self.multi {
            " [ ]  Switch target".into()
        } else if self.view == View::Services && self.controls {
            " Enter  Inspect service and available operations".into()
        } else if self.view == View::Events && r.data["sleepi_history"] == "unsupported" {
            " Sleepi history unavailable   Local observations cover this session only".into()
        } else if self.view == View::Services {
            " Wake and cancel disabled [READ-ONLY]".into()
        } else if self.view == View::Overview {
            " Enter  Inspect service     w  Inspect workload     5  Recent events".into()
        } else {
            " r Refresh   1-6 Switch view".into()
        };
        d.line(frame, status, 0, &prompt, d.color(AMBER));
        let keys = if self.pending.is_some() {
            " y confirm   Esc cancel   Changing the selection clears confirmation"
        } else if self.editing {
            " Enter apply  Esc clear  Backspace delete"
        } else if self.help {
            " ? or Esc close help   q quit"
        } else {
            " Tab focus  Arrows move  Enter view  / filter  s sort  Esc back  ? help  q quit"
        };
        d.line(frame, footer, 0, keys, d.color(CYAN).bold());
    }
    fn narrow(&self, frame: &mut Frame, area: Rect) {
        let d = self.display;
        let [head, status, body, keys] =
            Layout::vertical([Length(1), Length(1), Min(1), Length(1)]).areas(area);
        d.line(
            frame,
            head,
            0,
            &format!("{} / {}", self.report.host, self.view.title()),
            d.focus(),
        );
        let status_text = if self.replay {
            "Events-only replay"
        } else if self.fixture.as_deref() == Some("demo") {
            "Demo | Read-only"
        } else if d.standalone {
            "Standalone"
        } else if self.automatic {
            self.fleet_status.as_str()
        } else {
            self.report.outcome.as_str()
        };
        d.line(frame, status, 0, status_text, d.color(AMBER));
        if let Some(plan) = &self.pending {
            self.text(
                frame,
                body,
                "CONFIRM",
                vec![
                    format!("{} {}", plan.verb, plan.id),
                    plan.consequence.into(),
                    "y Confirm once   Esc Cancel".into(),
                ],
            );
        } else if self.help {
            self.help_screen(frame, body);
        } else {
            match self.view {
                View::Overview if self.report.host == "mesh" => self.mesh_overview(frame, body),
                View::Overview => self.text(
                    frame,
                    body,
                    "LOCAL",
                    vec![
                        format!(
                            "Resource Cop {}",
                            self.report
                                .sources
                                .get("rcop")
                                .map_or("loading".into(), |s| format!("{:?}", s.state))
                        ),
                        format!(
                            "Sleepi {}",
                            self.report
                                .sources
                                .get("sleepi")
                                .map_or("loading".into(), |s| format!("{:?}", s.state))
                        ),
                        "2 Resources • 3 Services".into(),
                        "4 Workloads • 5 Events • 6 Diagnostics".into(),
                    ],
                ),
                View::Resources | View::Diagnostics => self.information(frame, body),
                _ => self.list(frame, body),
            }
        }
        let footer = if self.editing {
            format!("/ {}_", self.query)
        } else if self.automatic {
            "1-6 view f fleet ? help q quit".into()
        } else {
            if self.multi {
                "1-6 view [ ] host ? help q quit".into()
            } else {
                "1-6 view ? help q quit".into()
            }
        };
        d.line(frame, keys, 0, &footer, d.color(CYAN));
    }
    fn help_screen(&self, f: &mut Frame, a: Rect) {
        let d = self.display;
        let area = d.pane(f, a, &format!("HELP / {}", self.view.title()), true);
        let hint = match self.view {
            View::Overview if self.report.host == "mesh" => {
                "Enter inspects a read-only fleet peer. Esc returns to the list."
            }
            View::Overview => {
                "Enter inspects the first waiting service, or first available service."
            }
            View::Resources => "Gauges show available memory. N/A means the reading was absent.",
            View::Services if self.controls => {
                "Inspect then w wake or c cancel wait. Review, y confirm, Esc cancel."
            }
            View::Services => "Filter by ID, state or reason. Wake and cancel are disabled.",
            View::Workloads => "Filter by group or owner. Only provider attribution is shown.",
            View::Events => "Filter by ID, clock, source, entity, gap or shared evidence ID.",
            View::Diagnostics => "Compare current health with each provider's last good sample.",
        };
        for (i, line) in [
            hint,
            "",
            if self.automatic {
                "f / [ / ]    Switch between local investigation and Fleet"
            } else if self.multi {
                "[ / ]        Previous/next target (separate filters and selection)"
            } else {
                "1-6          Switch view"
            },
            "Tab          Toggle navigation and content focus",
            "Left/Right   Previous/next view",
            "Up/Down      Select row or scroll details",
            "Enter        Inspect the selected row",
            "/            Filter services, workloads or events",
            "s            Switch between provider order and state/ID order",
            "r            Refresh now (automatic every 5 seconds)",
            "Esc          Back out, clear filter or return to Overview",
            "q            Quit outside text entry",
        ]
        .iter()
        .enumerate()
        {
            d.line(
                f,
                area,
                i as u16,
                &format!(" {line}"),
                d.color(if i == 0 { CYAN } else { INK }),
            );
        }
    }
    fn mesh_overview(&self, f: &mut Frame, a: Rect) {
        let d = self.display;
        let items = self.filtered();
        let selected = self.index(&items);
        let data = &self.report.data;
        let summary = &data["summary"];

        let [top, main] = Layout::vertical([Length(3), Min(3)]).areas(a);
        let floor = d.pane(f, top, "MESH FLOOR (READ-ONLY)", false);
        d.line(
            f,
            floor,
            0,
            &format!(
                " Seen {}  Reporting {}  Stale {}  Expired {}  Malformed {}",
                value(&summary["total"]),
                value(&summary["reporting"]),
                value(&summary["telemetry_stale"]),
                value(&summary["expired"]),
                value(&summary["malformed"]),
            ),
            d.color(INK),
        );

        let (list_area, detail_area) = if a.width >= 100 {
            let [l, r] = Layout::horizontal([Percentage(54), Min(30)]).areas(main);
            (Some(l), Some(r))
        } else if self.inspect {
            (None, Some(main))
        } else {
            (Some(main), None)
        };

        if let Some(area) = list_area {
            let panel = d.pane(f, area, "MESH PEERS", !self.nav && !self.inspect);
            if items.is_empty() {
                let msg = self
                    .report
                    .errors
                    .first()
                    .map(|e| e.message.as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.fleet_summary());
                d.line(f, panel, 0, &format!(" {msg}"), d.color(AMBER));
            } else {
                let height = panel.height.saturating_sub(1) as usize;
                let offset = selected
                    .unwrap_or(0)
                    .saturating_sub(height.saturating_sub(1));
                d.line(
                    f,
                    panel,
                    0,
                    &format!(
                        " {}  {}  {}  {}  {}",
                        d.column("PEER", 12),
                        d.column("LABEL", 12),
                        d.column("TELEMETRY", 11),
                        d.column("PRESSURE", 9),
                        d.column("PROVIDERS", 18),
                    ),
                    d.color(SLATE).bold(),
                );
                for (row_idx, item) in items.iter().skip(offset).take(height).enumerate() {
                    let is_selected = selected == Some(offset + row_idx);
                    let fresh = value(&item["telemetry"]).to_uppercase();
                    let press = value(&item["pressure"]).to_uppercase();
                    let p = &item["providers"];
                    let prov_line = format!(
                        "om:{} rc:{} sl:{}",
                        prov_tag(&p["ops-mon"]["availability"]),
                        prov_tag(&p["resource-cop"]["availability"]),
                        prov_tag(&p["sleepi"]["availability"]),
                    );
                    let line = format!(
                        " {}  {}  {}  {}  {}",
                        d.column(item["peer"].as_str().unwrap_or("?"), 12),
                        d.column(item["label"].as_str().unwrap_or("?"), 12),
                        d.column(&fresh, 11),
                        d.column(&press, 9),
                        d.column(&prov_line, 18),
                    );
                    let style = if is_selected {
                        d.focus()
                    } else {
                        match item["freshness"].as_str() {
                            Some("fresh") => d.color(INK),
                            Some("stale") => d.color(AMBER),
                            _ => d.color(RED),
                        }
                    };
                    d.line(f, panel, (row_idx + 1) as u16, &line, style);
                }
            }
        }

        if let Some(area) = detail_area {
            let mut lines = Vec::new();
            if let Some(idx) = selected {
                let row = items[idx];
                lines.push(format!(
                    "Peer        {}   Label {}",
                    value(&row["peer"]),
                    value(&row["label"])
                ));
                lines.push(format!(
                    "Namespace   {}   Session {}   Seq {}",
                    value(&row["namespace"]),
                    value(&row["session"]),
                    value(&row["seq"])
                ));
                lines.push(format!(
                    "Freshness   {}   Age {} ms",
                    value(&row["freshness"]).to_uppercase(),
                    value(&row["age_ms"])
                ));
                lines.push(format!(
                    "Pressure    {}   Avail {}",
                    value(&row["pressure"]).to_uppercase(),
                    value(&row["availability"]).to_uppercase()
                ));
                let last_valid = match row["last_valid_age"].as_u64() {
                    Some(ms) => format!("{ms}ms"),
                    None => "N/A".into(),
                };
                let rate = match row["rate"].as_f64() {
                    Some(r) => format!("{r:.2}/s"),
                    None => "N/A".into(),
                };
                lines.push(format!(
                    "Transport   {}   Retries {}",
                    value(&row["transport"]),
                    value(&row["retries"])
                ));
                lines.push(format!("LastValid   {last_valid}   Rate {rate}"));
                lines.push(format!(
                    "Degraded    {}",
                    row["degraded_reason"].as_str().unwrap_or("none")
                ));
                lines.push("Controls    Disabled [READ-ONLY mesh target]".into());
                let p = &row["providers"];
                let om = &p["ops-mon"];
                lines.push(format!(
                    "ops-mon     [{}] age={}ms cpu={}% mem={}",
                    value(&om["availability"]).to_uppercase(),
                    value(&om["age_ms"]),
                    value(&om["cpu_percent"]),
                    bytes(&om["memory_available_bytes"])
                ));
                let rc = &p["resource-cop"];
                lines.push(format!(
                    "resource-cop[{}] age={}ms pressure={}",
                    value(&rc["availability"]).to_uppercase(),
                    value(&rc["age_ms"]),
                    value(&rc["pressure"])
                ));
                let sl = &p["sleepi"];
                lines.push(format!(
                    "sleepi      [{}] age={}ms awake={} asleep={}",
                    value(&sl["availability"]).to_uppercase(),
                    value(&sl["age_ms"]),
                    value(&sl["awake"]),
                    value(&sl["asleep"])
                ));
                if !row["error"].is_null() {
                    lines.push(format!("Error       {}", value(&row["error"])));
                }
            } else {
                lines.push("Select a peer to inspect".into());
            }
            self.text(f, area, "PEER / INSPECT", lines);
        }
    }
    fn overview(&self, f: &mut Frame, a: Rect) {
        if self.report.host == "mesh" {
            self.mesh_overview(f, a);
            return;
        }
        let d = self.display;
        let [top, counts, waiting, bottom] =
            Layout::vertical([Length(5), Length(3), Percentage(25), Min(5)]).areas(a);
        let [host, admit] = Layout::horizontal([Percentage(55), Min(1)]).areas(top);
        let [work, events] = Layout::horizontal([Percentage(50), Min(1)]).areas(bottom);
        let data = &self.report.data;
        let r = &data["resources"];
        let panel = d.pane(
            f,
            host,
            if r["historical"] == true {
                "HOST / HISTORY"
            } else {
                "HOST PRESSURE"
            },
            false,
        );
        d.line(
            f,
            panel,
            0,
            &format!(" Pressure  [{}]", value(&r["pressure"]).to_uppercase()),
            d.color(INK).bold(),
        );
        d.line(
            f,
            panel,
            1,
            &format!(
                " Available {}",
                d.meter(&r["available_bytes"], &r["total_bytes"])
            ),
            d.color(CYAN),
        );
        d.line(
            f,
            panel,
            2,
            &format!(
                " {} free / {}",
                bytes(&r["available_bytes"]),
                bytes(&r["total_bytes"])
            ),
            d.color(INK),
        );
        let panel = d.pane(f, admit, "BUILD ADMISSION", false);
        d.line(
            f,
            panel,
            0,
            &format!(" Free slots  [{}]", value(&r["build_slots"])),
            d.color(AMBER).bold(),
        );
        d.line(
            f,
            panel,
            1,
            &format!(" {}", value(&r["reason"])),
            d.color(INK),
        );
        d.line(
            f,
            panel,
            2,
            &format!(" Governor   {}", value(&r["governor_level"])),
            d.color(SLATE),
        );
        let services = rows(&self.report, View::Services);
        let mut by_state = BTreeMap::new();
        for s in services {
            *by_state.entry(value(&s["state"])).or_insert(0) += 1;
        }
        let counts = d.pane(f, counts, "3 SERVICES", false);
        let summary = by_state
            .iter()
            .map(|(state, n)| format!(" {} [{n}]", state.to_uppercase()))
            .collect::<Vec<_>>()
            .join("  ");
        d.line(
            f,
            counts,
            0,
            if summary.is_empty() {
                empty(&data["services"])
            } else {
                &summary
            },
            d.color(INK),
        );
        let panel = d.pane(f, waiting, "WAITING SERVICES / ENTER", !self.nav);
        let mut items = services
            .iter()
            .filter(|s| s["state"] == "waiting")
            .peekable();
        if items.peek().is_none() {
            d.line(
                f,
                panel,
                0,
                if data["services"].is_array() {
                    if self.report.mode == "live" {
                        " No explicit wait. Starting may include admission."
                    } else {
                        " No waiting services"
                    }
                } else {
                    " N/A"
                },
                d.color(SLATE),
            );
        }
        for (i, s) in items.take(panel.height as usize).enumerate() {
            d.line(
                f,
                panel,
                i as u16,
                &format!(
                    "{} {} [WAIT] {}",
                    if i == 0 { ">" } else { " " },
                    d.column(&value(&s["id"]), 18),
                    value(&s["reason"])
                ),
                if i == 0 && !self.nav {
                    d.focus()
                } else {
                    d.color(INK)
                },
            );
        }
        for (rect, v, title) in [
            (work, View::Workloads, "4 WORKLOADS"),
            (events, View::Events, "5 RECENT EVENTS"),
        ] {
            let panel = d.pane(f, rect, title, false);
            let list = rows(&self.report, v);
            if list.is_empty() {
                d.line(f, panel, 0, empty(&data[v.field()]), d.color(SLATE));
            }
            for (i, row) in list.iter().take(panel.height as usize).enumerate() {
                let text = if v == View::Workloads {
                    format!(
                        " {} {}",
                        d.column(&value(&row["id"]), 18),
                        bytes(&row["memory_bytes"])
                    )
                } else {
                    format!(
                        " {}  {}",
                        age(self.report.collected_ms, row["observed_ms"].as_u64()),
                        event_reason(row)
                    )
                };
                d.line(f, panel, i as u16, &text, d.color(INK));
            }
        }
    }
    fn information(&self, f: &mut Frame, a: Rect) {
        let r = &self.report;
        let mut lines = Vec::new();
        if self.view == View::Resources {
            let stats = &r.data["resources"];
            lines.push(format!(
                "AVAILABLE   {} free / {}   {}",
                bytes(&stats["available_bytes"]),
                bytes(&stats["total_bytes"]),
                self.display
                    .meter(&stats["available_bytes"], &stats["total_bytes"])
            ));
            lines.push(format!(
                "SWAP        {} used / {}",
                bytes(&stats["swap_used_bytes"]),
                bytes(&stats["swap_total_bytes"])
            ));
            lines.push(format!("CPU (%)     {}", value(&stats["cpu_percent"])));
            lines.push(format!(
                "PRESSURE    {}   Memory some (10s %) {}",
                value(&stats["pressure"]),
                value(&stats["memory_some_avg10"])
            ));
            lines.push(format!(
                "GOVERNOR    {}   Limits {}",
                value(&stats["governor_level"]),
                value(&stats["limits"])
            ));
            lines.push(format!(
                "SLOTS       {} free   {}",
                value(&stats["build_slots"]),
                value(&stats["reason"])
            ));
            lines.push(format!(
                "OBSERVED    {}  {}",
                if stats["historical"] == true {
                    "HISTORICAL"
                } else {
                    "SAMPLE"
                },
                age(
                    r.collected_ms,
                    stats["observed_ms"]
                        .as_u64()
                        .or_else(|| stats["timestamp_unix_ms"].as_u64())
                        .or_else(|| r.sources.get("rcop")?.observed_ms)
                )
            ));
            for key in ["memory_full_avg10", "io_some_avg10", "io_full_avg10"] {
                if !stats[key].is_null() {
                    lines.push(format!("{key} (10s %)  {}", value(&stats[key])));
                }
            }
            for metric in ["memory", "cpu", "io"] {
                for level in ["some", "full"] {
                    let averages = &stats["psi"][metric][level];
                    if !averages.is_null() {
                        lines.push(format!(
                            "{metric} {level} % (10/60/300s)  {} / {} / {}",
                            value(&averages["avg10"]),
                            value(&averages["avg60"]),
                            value(&averages["avg300"])
                        ));
                    }
                }
            }
            lines.push("".into());
            lines.push("FILESYSTEMS".into());
            if let Some(list) = stats["filesystems"].as_array() {
                for fs in list {
                    lines.push(format!(
                        "{}   {} free / {}",
                        value(&fs["id"]),
                        bytes(&fs["available_bytes"]),
                        bytes(&fs["total_bytes"])
                    ));
                }
            } else {
                lines.push("N/A".into());
            }
        } else {
            if r.host == "mesh" {
                lines.push(self.fleet_summary());
            } else if r.host != "local" {
                lines.push(format!("SSH {}   Read only   Clock uncertain", r.host));
            }
            if self.replay {
                lines.push("Events-only replay. Source status is archived.".into());
            }
            let last_good = |name: &str| {
                let time = self
                    .last_good
                    .get(name)
                    .map(|t| clock(*t))
                    .unwrap_or_else(|| "none".into());
                format!("Last good   {time}")
            };
            if let Some(name) = r.data["pending_provider"].as_str() {
                lines.push(format!("{}   [PENDING]", name.to_uppercase()));
                lines.push(last_good(name));
                lines.push(String::new());
            }
            for (name, src) in &r.sources {
                lines.push(format!(
                    "{}   [{:?}]   Version {}",
                    name.to_uppercase(),
                    src.state,
                    src.version.as_deref().unwrap_or("N/A")
                ));
                lines.push(last_good(name));
                lines.push(format!(
                    "Reads       {}",
                    if src.reads.is_empty() {
                        "N/A".into()
                    } else {
                        src.reads.join(", ")
                    }
                ));
                for error in r.errors.iter().filter(|e| e.source == *name) {
                    lines.push(format!("! {}", error.message));
                }
                if src.state != State::Fresh && !self.replay && self.fixture.is_none() {
                    let missing_config = r.errors.iter().any(|error| {
                        error.source == *name && error.message == "Sleepi configuration missing"
                    });
                    let missing_binary = r.errors.iter().any(|error| {
                        error.source == *name && error.message == "Provider binary not found"
                    });
                    let next = match name.as_str() {
                        _ if missing_binary => "ndu doctor",
                        "sleepi" if missing_config => "sleepi init --guide",
                        "sleepi" => "sleepi status",
                        "rcop" => "rcop status",
                        "mesh" => "ndu mesh status",
                        _ => "ops-man doctor --json",
                    };
                    lines.push(format!("Next        {next}"));
                }
                lines.push(String::new());
            }
            lines.push(format!("Wiki        {}", ops_man::WIKI_URL));
            if let Some(mark) = brand_mark(a.width, a.height, self.display.ascii) {
                lines.push(String::new());
                lines.extend(mark.lines().map(str::to_string));
            }
        }
        self.text(f, a, &self.view.title().to_uppercase(), lines);
    }
    fn text(&self, f: &mut Frame, a: Rect, title: &str, lines: Vec<String>) {
        let d = self.display;
        let panel = d.pane(f, a, title, !self.nav);
        let body = lines
            .iter()
            .map(|l| format!(" {}", d.clean(l)))
            .collect::<Vec<_>>()
            .join("\n");
        let n = body
            .lines()
            .map(|l| l.width().div_ceil(panel.width.max(1) as usize).max(1))
            .sum::<usize>();
        let scroll = self
            .scroll
            .min(n.saturating_sub(panel.height as usize) as u16);
        f.render_widget(
            Paragraph::new(body)
                .style(d.color(INK))
                .wrap(Wrap { trim: false })
                .scroll((scroll, 0)),
            panel,
        );
    }
    fn list(&self, f: &mut Frame, a: Rect) {
        let d = self.display;
        let items = self.filtered();
        let index = self.index(&items);
        let label = self.view.title().to_uppercase();
        let [list, detail] = if self.inspect && a.width >= 110 {
            Layout::horizontal([Percentage(43), Min(1)]).areas(a)
        } else if self.inspect {
            [Rect::default(), a]
        } else {
            [a, Rect::default()]
        };
        if list.width > 0 {
            let suffix = if self.view == View::Workloads
                && self.report.data["resources"]["historical"] == true
            {
                " / HISTORY"
            } else {
                ""
            };
            let title = format!(
                "{label}{suffix}  {} / {}  {}",
                items.len(),
                rows(&self.report, self.view).len(),
                if self.sorted {
                    "SORTED"
                } else {
                    "SOURCE ORDER"
                }
            );
            let panel = d.pane(f, list, &title, !self.nav && !self.inspect);
            let height = panel.height.saturating_sub(1) as usize;
            let start = index.unwrap_or(0).saturating_sub(height.saturating_sub(1));
            let heading = match self.view {
                View::Services => "  SERVICE            STATE          REASON",
                View::Workloads => "  WORKLOAD           MEMORY         OWNER",
                _ => "  EVENT              SOURCE         ENTITY / EVIDENCE",
            };
            d.line(f, panel, 0, heading, d.color(CYAN).bold());
            if items.is_empty() {
                d.line(
                    f,
                    panel,
                    1,
                    if self.query.is_empty() {
                        empty(&self.report.data[self.view.field()])
                    } else {
                        " No matches. Esc clears filter."
                    },
                    d.color(SLATE),
                );
            }
            for (i, row) in items.iter().enumerate().skip(start).take(height) {
                let selected = Some(i) == index;
                let (tag, reason) = match self.view {
                    View::Services => (
                        format!("[{}]", value(&row["state"]).to_uppercase()),
                        value(&row["reason"]),
                    ),
                    View::Workloads => (bytes(&row["memory_bytes"]), value(&row["owner"])),
                    _ => (
                        value(&row["source"]),
                        format!(
                            "{}{}  {}",
                            if row["order_uncertain"] == true {
                                "? "
                            } else {
                                ""
                            },
                            value(&row["entity"]),
                            event_reason(row)
                        ),
                    ),
                };
                let text = format!(
                    "{} {} {} {}",
                    if selected { ">" } else { " " },
                    d.column(&value(&row["id"]), 18),
                    d.column(&tag, 14),
                    reason
                );
                let style = if selected && !self.nav && !self.inspect {
                    d.focus()
                } else if selected {
                    d.color(AMBER)
                } else {
                    d.color(INK)
                };
                d.line(f, panel, 1 + (i - start) as u16, &text, style);
            }
        }
        if let Some(i) = index
            && self.inspect
        {
            let row = items[i];
            let mut lines = vec![
                format!("ID          {}", value(&row["id"])),
                format!("Reason      {}", event_reason(row)),
            ];
            if self.view == View::Services {
                lines.push(format!(
                    "State       {}   Ready {}",
                    value(&row["state"]),
                    value(&row["ready"])
                ));
                if self.controls {
                    for (verb, key) in [("wake", "w"), ("cancel", "c")] {
                        let hint = self
                            .action_preview(verb)
                            .map(|_| "Preview")
                            .unwrap_or_else(|why| why);
                        lines.push(format!("{key} {verb:<9} {hint}"));
                    }
                    if let Some(last) = &self.last_action {
                        lines.push(format!(
                            "Last action {} {} {} {}",
                            clock(last.collected_ms),
                            last.command,
                            value(&last.data["id"]),
                            value(&last.data["result"])
                        ));
                        if let Some(error) = last.errors.last() {
                            lines.push(error.message.clone());
                        }
                    }
                } else {
                    lines.push("Actions     Wake and cancel disabled [READ-ONLY]".into());
                }
                lines.push(format!(
                    "Last active {}   Group {}",
                    value(&row["last_activity"]),
                    value(&row["group"])
                ));
                lines.push(format!(
                    "Min awake   {} s   Remaining {} s",
                    value(&row["min_awake_seconds"]),
                    value(&row["remaining_min_awake_seconds"])
                ));
                lines.push(format!("Admission   {}", value(&row["admission"])));
                lines.push(format!("Provider    Sleepi   Host {}", self.report.host));
            } else if self.view == View::Events {
                lines.push(format!(
                    "Age         {}",
                    age(self.report.collected_ms, row["observed_ms"].as_u64())
                ));
                let flags = row["flags"]
                    .as_array()
                    .map(|list| {
                        list.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                lines.push(format!(
                    "Order       {}",
                    if row["order_uncertain"] == true {
                        "UNCERTAIN"
                    } else {
                        "Source order"
                    }
                ));
                if !flags.is_empty() {
                    lines.push(format!("Flags       {flags}"));
                }
                lines.push(format!(
                    "Evidence    {}  {}",
                    value(&row["relation"]),
                    row["evidence_id"].as_str().unwrap_or_default()
                ));
                for key in ["source", "host", "boot_id", "observed_ms", "entity"] {
                    lines.push(format!("{key:<12} {}", value(&row[key])));
                }
            }
            if let Some(fields) = row.as_object() {
                for (key, v) in fields {
                    if matches!(key.as_str(), "id" | "reason")
                        || (self.view == View::Events
                            && matches!(
                                key.as_str(),
                                "flags"
                                    | "relation"
                                    | "evidence_id"
                                    | "order_uncertain"
                                    | "host"
                                    | "source"
                                    | "entity"
                                    | "observed_ms"
                                    | "boot_id"
                            ))
                        || (self.view == View::Services
                            && matches!(
                                key.as_str(),
                                "state"
                                    | "daemon_instance"
                                    | "ready"
                                    | "last_activity"
                                    | "group"
                                    | "admission"
                                    | "min_awake_seconds"
                                    | "remaining_min_awake_seconds"
                            ))
                    {
                        continue;
                    }
                    let text = if key.ends_with("_bytes") {
                        bytes(v)
                    } else {
                        value(v)
                    };
                    lines.push(format!("{key:<12} {text}"));
                }
            }
            self.text(f, detail, &format!("{label} / INSPECT"), lines);
        }
    }
}

fn event_reason(row: &Value) -> String {
    if row["reason"].is_null() && !row["action"].is_null() {
        format!("{} / {}", value(&row["action"]), value(&row["outcome"]))
    } else {
        value(&row["reason"])
    }
}

fn empty(value: &Value) -> &'static str {
    if value.is_array() {
        " No records"
    } else {
        " N/A - no provider data"
    }
}

#[test]
fn display_width_and_sanitization() {
    let mut d = Display::default();
    assert_eq!(d.column("ビルド", 5), "ビル ");
    assert_eq!(d.clean("x\x1b[2J\x07\n\u{202e}"), "x?[2J???");
    d.ascii = true;
    assert_eq!(d.clean("巨"), "?");
}

#[test]
fn branding_fallbacks() {
    assert!(brand_mark(80, 24, false).is_none());
    assert!(brand_mark(120, 40, false).is_none());
    assert!(brand_mark(100, 50, true).is_none());
    assert!(brand_mark(79, 50, false).is_none());
    assert_eq!(brand_mark(80, 42, false), Some(NDX_ASCII_78));
    assert_eq!(brand_mark(83, 42, false), Some(NDX_ASCII_80));
}
