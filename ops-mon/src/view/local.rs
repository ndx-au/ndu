use super::*;
use crate::{
    diagnostics::{Field, WINDOW},
    profile::Host,
};

const TABS: [&str; 6] = [
    "Overview",
    "Processes",
    "CPU cores",
    "Devices",
    "Network",
    "Trends",
];

#[derive(Default)]
pub(super) struct LocalView {
    tab: usize,
    scroll: usize,
    max_scroll: usize,
    memory_sort: bool,
    process_io: bool,
}

pub(super) struct Context<'a> {
    pub hints: bool,
    pub pinned: Option<&'a str>,
    pub host: &'a Host,
    pub ascii: bool,
    pub help: bool,
    pub focused: bool,
    pub can_resume_auto: bool,
    pub mesh_status: &'static str,
    pub fleet_available: bool,
    pub profile: &'a Profile,
    pub observation: &'a Observation,
    pub diagnostic: &'a Diagnostic,
    pub now: Duration,
}

impl LocalView {
    pub fn key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char(n @ '1'..='6') => {
                self.tab = n as usize - '1' as usize;
                self.scroll = 0;
            }
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                self.tab = (self.tab + 1) % TABS.len();
                self.scroll = 0;
            }
            KeyCode::BackTab | KeyCode::Left => {
                self.tab = (self.tab + TABS.len() - 1) % TABS.len();
                self.scroll = 0;
            }
            KeyCode::Char('m' | 's') if self.tab == 1 => {
                self.memory_sort = !self.memory_sort;
                self.scroll = 0;
            }
            KeyCode::Char('i') if self.tab == 1 => self.process_io = !self.process_io,
            KeyCode::Char('j') | KeyCode::Down => {
                self.scroll = (self.scroll + 1).min(self.max_scroll)
            }
            KeyCode::Char('k') | KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            _ => {}
        }
    }

    pub fn draw(&mut self, frame: &mut Frame, ctx: Context<'_>) {
        let area = frame.area();
        let width = area.width as usize;
        let (status, age) = ctx.observation.status(ctx.now, ctx.profile.stale_seconds);
        let state = match status {
            Status::Waiting => "WAIT",
            Status::Offline => "OFFLINE",
            Status::Fresh => "OK",
            Status::Failed => "FAILED",
            Status::Stale => "STALE",
            Status::Recovered => "BACK",
        };
        let age = age.map_or(String::new(), |age| format!(" {age}s"));
        let host = terminal_text(&ctx.host.label, ctx.ascii);
        let header = format!(
            "> {}  LOCAL {state}{age}",
            fit(&host, width.saturating_sub(state.len() + age.len() + 10))
        );
        let mut rows = area.rows();
        draw_line(frame, rows.next().unwrap(), ctx.pinned.unwrap_or(&header));
        let tab = format!("[{}] {}", self.tab + 1, TABS[self.tab]);
        let tab_line = if width >= tab.len() + ctx.mesh_status.len() + 2 {
            format!("{tab}  {}", ctx.mesh_status)
        } else {
            let status = match ctx.mesh_status {
                "Waiting for live peers" => "Mesh waiting",
                "Mesh unavailable" => "Mesh offline",
                status => status,
            };
            format!("{tab}  {status}")
        };
        draw_line(frame, rows.next().unwrap(), &tab_line);

        let wide_overview = self.tab == 0 && width >= 75 && area.height >= 20 && !ctx.help;
        let lines = if ctx.help {
            let mut lines = vec![
                "? / Esc close  q quit".into(),
                "1 Overview  2 Processes".into(),
                "3 CPU cores  4 Devices".into(),
                "5 Network  6 Trends".into(),
                "Tab next section".into(),
            ];
            if self.tab == 1 {
                lines.push("m CPU/memory sort  i I/O".into());
            }
            if ctx.can_resume_auto {
                lines.push("a automatic views".into());
            }
            if ctx.focused {
                lines.push("Enter / Esc return".into());
            } else if ctx.fleet_available {
                lines.push("g grid  s slideshow".into());
            }
            if self.max_scroll > 0 {
                lines.push("j/k scroll".into());
            }
            lines
        } else {
            self.lines(&ctx, if wide_overview { width / 2 - 1 } else { width })
        };
        let compact = width < 67;
        let ribbon = ctx.hints && !ctx.help && !compact && area.height >= 12;
        let footer_rows = if ctx.help {
            0
        } else if width >= 67 {
            2
        } else {
            4
        };
        let caps = area.height as usize - 2 - footer_rows - usize::from(ribbon);
        if !ctx.help {
            self.max_scroll = lines.len().saturating_sub(caps);
        }
        let scroll = self.scroll.min(self.max_scroll);
        // Keep the logical scroll through resize temporarily showing more rows.
        let max_rows = if ctx.help { 0 } else { scroll };
        for (offset, row) in rows.by_ref().take(caps).enumerate() {
            if let Some(line) = lines.get(max_rows + offset) {
                let row = if wide_overview {
                    Rect::new(row.x, row.y, area.width / 2 - 1, 1)
                } else {
                    row
                };
                draw_line(frame, row, line);
            }
        }
        if wide_overview {
            let x = area.width / 2;
            let processes = self.process_lines(&ctx, (area.width - x) as usize);
            for (offset, line) in processes.iter().take(caps.min(8)).enumerate() {
                draw_line(
                    frame,
                    Rect::new(x, 2 + offset as u16, area.width - x, 1),
                    line,
                );
            }
            let preview = self.trend_lines(&ctx, (area.width - x) as usize);
            for (offset, line) in preview.iter().take(caps.saturating_sub(9)).enumerate() {
                draw_line(
                    frame,
                    Rect::new(x, 11 + offset as u16, area.width - x, 1),
                    line,
                );
            }
        }

        let y = area.bottom() - footer_rows as u16;
        if ribbon {
            let meaning = [
                "PSI = time stalled",
                "CPU and RSS by process",
                "Utilization by core",
                "Device throughput",
                "Traffic per interface",
                "Recent sample history",
            ][self.tab];
            draw_line(
                frame,
                Rect::new(area.x, y - 1, area.width, 1),
                &format!("{meaning} | h hints  p pin | ops-mon --agent"),
            );
        }
        let footer = |offset| Rect::new(area.x, y + offset, area.width, 1);
        if !ctx.help {
            if compact && ctx.hints {
                let label = [
                    "PSI = time stalled",
                    "CPU and RSS by process",
                    "Utilization by core",
                    "Device throughput",
                    "Traffic per interface",
                    "Recent sample history",
                ][self.tab];
                draw_line(frame, footer(0), label);
                draw_line(frame, footer(1), "ops-mon --agent");
                draw_line(
                    frame,
                    footer(2),
                    if ctx.focused {
                        "Esc return  1-6 view"
                    } else {
                        "1-6 view  j/k scroll"
                    },
                );
                draw_line(frame, footer(3), "h hints  ? help  q quit");
                return;
            }
            if width >= 67 {
                draw_line(
                    frame,
                    footer(0),
                    "1 Overview  2 Processes  3 Cores  4 Devices  5 Network  6 Trends",
                );
            } else {
                draw_line(frame, footer(0), "1 Overview 2 Procs 3 CPU");
                draw_line(frame, footer(1), "4 Devs 5 Network 6 Trend");
            }
            let mut actions = vec!["? help", "q quit"];
            if ctx.hints && !ribbon {
                actions.push("h hints");
            }
            if ctx.focused {
                actions.push("Esc return");
            } else if ctx.fleet_available {
                actions.push("g grid");
            }
            if self.tab == 1
                && ctx
                    .diagnostic
                    .details
                    .as_ref()
                    .is_some_and(|d| matches!(d.processes, Field::Value(_)))
            {
                actions.push("m sort");
                actions.push("i I/O");
            }
            if self.max_scroll > 0 {
                actions.push("j/k scroll");
            }
            let mut lines = vec![String::new()];
            for action in actions {
                let last = lines.last_mut().unwrap();
                if last.len() + action.len() + 2 > width {
                    lines.push(action.into());
                } else {
                    if !last.is_empty() {
                        last.push_str("  ");
                    }
                    last.push_str(action);
                }
            }
            lines.truncate(footer_rows);
            for (i, line) in lines.iter().enumerate() {
                draw_line(
                    frame,
                    footer(footer_rows as u16 - lines.len() as u16 + i as u16),
                    line,
                );
            }
        }
    }

    fn lines(&self, ctx: &Context<'_>, width: usize) -> Vec<String> {
        let details = ctx.diagnostic.details.as_ref();
        match self.tab {
            0 => {
                let reading = |metric| {
                    let reading = ctx.observation.reading(metric);
                    match reading {
                        Reading::Unknown => "warming/reset".into(),
                        Reading::Unavailable => "unavailable".into(),
                        _ => {
                            let (value, _, detail) = format_reading(reading);
                            format!("{value}{detail}")
                        }
                    }
                };
                let pressure = details.map_or([Field::Unavailable; 3], |d| d.pressure);
                vec![
                    format!(
                        "CPU busy      {}",
                        details
                            .map_or_else(|| reading(Metric::Cpu), |d| field(d.cpu_busy, percent))
                    ),
                    format!("Memory        {}", reading(Metric::Memory)),
                    format!("Swap          {}", reading(Metric::Swap)),
                    format!("Load 1m       {}", reading(Metric::Load)),
                    format!(
                        "Capacity {}  {}",
                        fit(
                            &terminal_text(&ctx.host.mount, ctx.ascii),
                            (width / 4).max(1)
                        ),
                        reading(Metric::Disk)
                    ),
                    format!("CPU stall10s  {}", field(pressure[0], percent)),
                    format!("Mem stall10s  {}", field(pressure[1], percent)),
                    format!("I/O stall10s  {}", field(pressure[2], percent)),
                ]
            }
            1 => self.process_lines(ctx, width),
            2 => {
                let mut lines = vec!["CPU core busy (%)".into()];
                list(details.map(|d| &d.cores), &mut lines, |name, value| {
                    format!(
                        "{}  {}",
                        fit(&terminal_text(name, ctx.ascii), 15),
                        field(*value, percent)
                    )
                });
                lines
            }
            3 => {
                let (value, _, exact) = format_reading(ctx.observation.reading(Metric::Disk));
                let mount = fit(
                    &terminal_text(&ctx.host.mount, ctx.ascii),
                    (width / 4).max(1),
                );
                let capacity = if value == "--" { "unavailable" } else { &value };
                let mut lines = vec![
                    "Device activity  R/W rate, busy%".into(),
                    format!("Capacity {mount}  {capacity}{exact}"),
                ];
                list(details.map(|d| &d.devices), &mut lines, |name, value| {
                    format!(
                        "{}  {}",
                        fit(
                            &terminal_text(name.split(' ').next().unwrap_or(name), ctx.ascii),
                            width.saturating_sub(32).max(9)
                        ),
                        field(*value, |[r, w, busy]| format!(
                            "{} {} {busy:.0}%",
                            rate(r),
                            rate(w)
                        ))
                    )
                });
                lines
            }
            4 => {
                let mut lines = vec!["Network  RX/TX rate".into()];
                list(details.map(|d| &d.interfaces), &mut lines, |name, value| {
                    format!(
                        "{}  {}",
                        fit(
                            &terminal_text(name, ctx.ascii),
                            width.saturating_sub(24).max(9)
                        ),
                        field(*value, |[r, w]| format!("{} {}", rate(r), rate(w)))
                    )
                });
                lines
            }
            _ => self.trend_lines(ctx, width),
        }
    }

    fn process_lines(&self, ctx: &Context<'_>, width: usize) -> Vec<String> {
        let details = ctx.diagnostic.details.as_ref();
        let metric = if self.memory_sort { "RSS" } else { "CPU %" };
        let mut lines = vec![format!("Processes  sort {metric}")];
        let Some(Field::Value(rows)) = details.map(|d| &d.processes) else {
            lines.push(details.map_or("waiting".into(), |d| {
                field(state(&d.processes), |_: ()| String::new())
            }));
            return lines;
        };
        if details.is_some_and(|d| d.scan_limited) {
            lines.push("Partial scan (limit/permission)".into());
        }
        let value_width = if width >= 40 { 13 } else { 8 };
        let name_width = width.saturating_sub(10 + 2 * value_width).min(24);
        let columns = |pid: &str, name: &str, first: &str, second: &str| {
            let compact = |value: &str| match value {
                "warming/reset" if value_width < 13 => "warming".into(),
                "unavailable" | "unsupported" if value_width < 13 => "n/a".into(),
                "restricted" if value_width < 13 => "denied".into(),
                _ => fit(value, value_width),
            };
            let first = compact(first);
            let second = compact(second);
            let name = fit(name, name_width);
            let padding = " ".repeat(name_width.saturating_sub(name.width()));
            format!("{pid:>7} {name}{padding} {first:>value_width$} {second:>value_width$}")
        };
        let (first, second) = if self.process_io {
            ("Read/s", "Write/s")
        } else {
            ("CPU%", "RSS")
        };
        lines.push(columns("PID", "Name", first, second));
        let mut rows: Vec<_> = rows.iter().collect();
        let rank = |p: &crate::diagnostics::ProcessRow| {
            if self.memory_sort {
                p.rss.value().map(|v| v as f64)
            } else {
                p.cpu.value()
            }
        };
        rows.sort_unstable_by(|a, b| {
            rank(b)
                .partial_cmp(&rank(a))
                .unwrap()
                .then(a.pid.cmp(&b.pid))
        });
        let empty = rows.is_empty();
        lines.extend(rows.into_iter().take(40).map(|p| {
            let (first, second) = if self.process_io {
                match p.io {
                    Field::Value([r, w]) => (rate(r), rate(w)),
                    other => (field(other, |_: [f64; 2]| String::new()), String::new()),
                }
            } else {
                (
                    if p.cpu == Field::Baseline {
                        "warming".into()
                    } else {
                        field(p.cpu, percent)
                    },
                    field(p.rss, |n| iec(n as f64)),
                )
            };
            columns(
                &p.pid.to_string(),
                &terminal_text(&p.name, ctx.ascii),
                &first,
                &second,
            )
        }));
        if empty {
            lines.push("No readable processes".into());
        }
        lines
    }

    fn trend_lines(&self, ctx: &Context<'_>, width: usize) -> Vec<String> {
        let points: Vec<_> = ctx.diagnostic.history.points(ctx.now).collect();
        let span = points
            .first()
            .map_or(Duration::ZERO, |(time, _)| ctx.now.saturating_sub(*time));
        let cols = width.saturating_sub(23).clamp(5, 60);
        let mut lines = vec![if span
            >= WINDOW.saturating_sub(Duration::from_secs(ctx.profile.refresh_seconds))
        {
            "Trends 5m  . gap".into()
        } else {
            format!("Trends 5m  {}s observed  . gap", span.as_secs())
        }];
        for (i, name) in [
            "CPU", "Mem", "Dev max", "Net max", "CPU PSI", "Mem PSI", "I/O PSI",
        ]
        .iter()
        .enumerate()
        {
            let mut bins = vec![None; cols];
            let mut gaps = vec![false; cols];
            for (time, values) in &points {
                let age = ctx.now.saturating_sub(*time).as_secs_f64();
                let offset = (age * cols as f64 / WINDOW.as_secs_f64()) as usize;
                let slot = cols - 1 - offset.min(cols - 1);
                gaps[slot] |= values[i].is_none();
                bins[slot] = values[i];
            }
            let max = bins.iter().flatten().copied().fold(0., f64::max);
            let graph: String = bins
                .iter()
                .zip(gaps)
                .map(|(n, gap)| {
                    n.filter(|_| !gap).map_or('.', |n| {
                        let height = if max > 0. {
                            (n * 7. / max).round() as u8
                        } else {
                            0
                        };
                        (b'1' + height.min(7)) as char
                    })
                })
                .collect();
            let mut recent = points.iter().rev().map(|(_, values)| values[i]);
            let value = match (recent.next().flatten(), recent.next().flatten()) {
                (Some(current), previous)
                    if matches!(
                        ctx.observation.status(ctx.now, ctx.profile.stale_seconds).0,
                        Status::Fresh | Status::Recovered
                    ) =>
                {
                    let direction = match previous {
                        Some(p) if current > p => "up",
                        Some(p) if current < p => "down",
                        Some(_) => "flat",
                        None => "new",
                    };
                    let value = if matches!(i, 2 | 3) {
                        rate(current)
                    } else {
                        percent(current)
                    };
                    format!("{value} {direction}")
                }
                _ => "gap".into(),
            };
            lines.push(format!("{name:<7} {value:<12} {graph}"));
        }
        lines
    }
}

fn terminal_text(text: &str, ascii: bool) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| if ascii && !c.is_ascii() { '?' } else { c })
        .collect()
}

fn draw_line(frame: &mut Frame, area: Rect, line: &str) {
    let text = fit(line, area.width as usize);
    frame.render_widget(Paragraph::new(text), area);
}

fn state<T, U>(f: &Field<T>) -> Field<U> {
    match f {
        Field::Restricted => Field::Restricted,
        Field::Unavailable => Field::Unavailable,
        Field::Unsupported => Field::Unsupported,
        _ => Field::Baseline,
    }
}

fn field<T>(f: Field<T>, format: impl FnOnce(T) -> String) -> String {
    match f {
        Field::Value(v) => format(v),
        Field::Baseline => "warming/reset".into(),
        Field::Restricted => "restricted".into(),
        Field::Unsupported => "unsupported".into(),
        Field::Unavailable => "unavailable".into(),
    }
}

fn percent(n: f64) -> String {
    format!("{n:.1}%")
}
fn rate(n: f64) -> String {
    format!("{}/s", iec(n))
}

fn list<T>(
    data: Option<&Field<Vec<(String, T)>>>,
    lines: &mut Vec<String>,
    format: impl Fn(&str, &T) -> String,
) {
    match data {
        Some(Field::Value(rows)) if rows.is_empty() => lines.push("none".into()),
        Some(Field::Value(rows)) => lines.extend(rows.iter().map(|(name, v)| format(name, v))),
        Some(other) => lines.push(field(state(other), |_: ()| String::new())),
        None => lines.push("waiting".into()),
    }
}
