use crate::{diagnostics::Diagnostic, mesh::MeshAvailability};
use crate::{
    profile::{Glyphs, Metric, Mode, Profile, Theme},
    sample::{Observation, Reading, Status},
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::prelude::Stylize;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    symbols,
    widgets::{Block, BorderType, Paragraph},
};
use std::time::Duration;
use unicode_width::UnicodeWidthStr;

mod local;

#[derive(Clone, Copy)]
enum GridSort {
    Profile,
    Pressure,
    Cpu,
    Memory,
    Connectivity,
    Name,
}

impl GridSort {
    fn next(self) -> Self {
        match self {
            Self::Profile => Self::Pressure,
            Self::Pressure => Self::Cpu,
            Self::Cpu => Self::Memory,
            Self::Memory => Self::Connectivity,
            Self::Connectivity => Self::Name,
            Self::Name => Self::Profile,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Profile => " profile",
            Self::Pressure => " I/O pressure",
            Self::Cpu => " CPU",
            Self::Memory => " Memory avail",
            Self::Connectivity => " Connection",
            Self::Name => " Name",
        }
    }

    fn apply(self, order: &mut [usize], p: &Profile, observations: &[Observation], now: Duration) {
        let status = |index: usize| observations[index].status(now, p.stale_seconds).0;
        let value = |index: usize, metric| {
            if !matches!(status(index), Status::Fresh | Status::Recovered) {
                return None;
            }
            match observations[index].reading(metric) {
                Reading::Percent(x) => Some(x),
                Reading::Space(usage) => Some(usage.total.saturating_sub(usage.used) as f64),
                Reading::AvailableBytes(bytes) => Some(bytes as f64),
                _ => None,
            }
        };
        match self {
            Self::Profile => {}
            Self::Pressure | Self::Cpu | Self::Memory => {
                let metric = match self {
                    Self::Pressure => Metric::IoPressure,
                    Self::Cpu => Metric::Cpu,
                    _ => Metric::Memory,
                };
                order.sort_by(|&a, &b| {
                    let a = value(a, metric);
                    let b = value(b, metric);
                    match (a, b) {
                        (Some(a), Some(b)) if matches!(self, Self::Memory) => a.total_cmp(&b),
                        (Some(a), Some(b)) => b.total_cmp(&a),
                        _ => b.is_some().cmp(&a.is_some()),
                    }
                });
            }
            Self::Connectivity => order.sort_by_key(|&index| match status(index) {
                Status::Offline | Status::Failed => 0,
                Status::Stale => 1,
                Status::Waiting => 2,
                Status::Recovered => 3,
                Status::Fresh => 4,
            }),
            Self::Name => order.sort_by(|&a, &b| p.hosts[a].label.cmp(&p.hosts[b].label)),
        }
    }
}

fn sample_command() -> String {
    let mut args = std::env::args_os().skip(1);
    if args.any(|v| v == "--config")
        && let Some(path) = args.next()
    {
        if let Some(path) = path.to_str().filter(|v| !v.chars().any(char::is_control)) {
            return format!(
                "ops-mon --sample-all --config '{}'",
                path.replace(char::from(39), "'\\''")
            );
        }
        return "ops-mon --sample-all --config FILE".into();
    }
    "ops-mon --sample-all".into()
}

pub struct View {
    sample_command: String,
    hints: bool,
    pin: bool,
    filter: String,
    editing: bool,
    pub local_default: bool,
    manual_local: bool,
    manual_fleet: bool,
    automatic_layout: bool,
    fleet_available: bool,
    local_status: &'static str,
    grid_order: Vec<usize>,
    grid_sort: GridSort,
    local: local::LocalView,
    bars: bool,
    footer: bool,
    selected: usize,
    selected_id: Option<String>,
    fleet_selection: Option<String>,
    mode: Mode,
    focused: bool,
    paused: bool,
    help: bool,
    due: Duration,
    notice: Option<(&'static str, Duration)>,
    scroll: usize,
    max_scroll: usize,
    ascii: bool,
    mono: bool,
}

impl View {
    pub fn new(profile: &Profile) -> Self {
        let ascii = match profile.glyphs {
            Glyphs::Ascii => true,
            Glyphs::Unicode => false,
            Glyphs::Auto => !["LC_ALL", "LC_CTYPE", "LANG"]
                .iter()
                .filter_map(|key| std::env::var(key).ok())
                .find(|s| !s.is_empty())
                .is_some_and(|s| s.to_ascii_lowercase().contains("utf")),
        };
        Self {
            sample_command: sample_command(),
            local_default: false,
            manual_local: false,
            manual_fleet: false,
            automatic_layout: false,
            fleet_available: false,
            hints: true,
            pin: true,
            filter: String::new(),
            editing: false,
            local_status: "Standalone",
            grid_order: Vec::new(),
            grid_sort: GridSort::Profile,
            local: local::LocalView::default(),
            bars: profile.bars,
            footer: profile.footer,
            selected: 0,
            selected_id: None,
            fleet_selection: None,
            mode: profile.mode,
            paused: false,
            focused: false,
            help: false,
            due: Duration::from_secs(profile.slide_seconds),
            notice: None,
            scroll: 0,
            max_scroll: 0,
            ascii,
            mono: profile.theme == Theme::Mono || std::env::var_os("NO_COLOR").is_some(),
        }
    }

    pub fn update_mesh(
        &mut self,
        local_first: bool,
        reporting: bool,
        availability: &MeshAvailability,
        profile: &Profile,
        now: Duration,
    ) -> bool {
        self.automatic_layout = local_first;
        let old_status = self.local_status;
        self.local_status = match availability {
            MeshAvailability::Off => "Standalone",
            MeshAvailability::Unavailable { .. } => "Mesh unavailable",
            MeshAvailability::Active { .. } if reporting => "Mesh live",
            MeshAvailability::Active { .. } => "Waiting for live peers",
        };
        self.fleet_available = reporting
            || (!local_first && profile.hosts.iter().filter(|host| !host.mesh).count() > 1);
        let use_local = self.manual_local || (local_first && !self.manual_fleet && !reporting);
        if self.local_default != use_local {
            self.select_local(use_local, profile);
            self.reset_dwell(profile, now);
            return true;
        }
        old_status != self.local_status
    }

    // Use the same monotonic clock as sampling, but never trigger a poll.
    pub fn tick(&mut self, p: &Profile, now: Duration) -> bool {
        let previous = self.selected;
        let selected = self
            .selected_id
            .as_ref()
            .and_then(|id| p.hosts.iter().position(|host| &host.id == id));
        let removed_selection = self.selected_id.is_some() && selected.is_none();
        self.selected =
            selected.unwrap_or_else(|| self.selected.min(p.hosts.len().saturating_sub(1)));
        if removed_selection || previous != self.selected {
            self.scroll = 0;
            self.reset_dwell(p, now);
        }
        if self.selected_id.as_deref() != p.hosts.get(self.selected).map(|h| h.id.as_str()) {
            self.selected_id = p.hosts.get(self.selected).map(|h| h.id.clone());
        }
        let expired = self.notice.is_some_and(|(_, until)| now >= until);
        if expired {
            self.notice = None;
        }
        if !self.local_default
            && self.mode == Mode::Slideshow
            && !self.paused
            && !self.focused
            && !self.help
            && p.hosts.len() > 1
            && now >= self.due
        {
            self.move_host(p, 1, now);
            return true;
        }
        expired || removed_selection || previous != self.selected
    }

    pub fn key(&mut self, key: KeyEvent, p: &Profile, now: Duration) -> bool {
        use KeyCode::*;
        self.notice = None;
        if self.editing {
            match key.code {
                Esc => {
                    self.editing = false;
                    self.filter.clear()
                }
                Enter => self.editing = false,
                Backspace => {
                    self.filter.pop();
                }
                Char(c) if !c.is_control() && self.filter.len() < 64 => self.filter.push(c),
                _ => (),
            }
            return false;
        }
        let message = match key.code {
            Char('/')
                if !self.help
                    && self.mode == Mode::Grid
                    && !self.focused
                    && !self.local_default =>
            {
                self.editing = true;
                return false;
            }
            Esc if !self.help && !self.focused && !self.filter.is_empty() => {
                self.filter.clear();
                return false;
            }
            Char('q') => return true,
            Char('h' | 'H') => {
                self.hints = !self.hints;
                return false;
            }
            Char('p') => {
                self.pin = !self.pin;
                return false;
            }
            Char('?') | Esc if self.help => {
                self.help = false;
                self.reset_dwell(p, now);
                return false;
            }
            _ if self.help => return false,
            Char('a') if self.automatic_layout && (self.manual_local || self.manual_fleet) => {
                self.manual_local = false;
                self.manual_fleet = false;
                self.mode = Mode::Grid;
                self.focused = false;
                self.reset_dwell(p, now);
                return false;
            }
            Char('?') => {
                self.help = true;
                return false;
            }
            Esc | Enter if self.focused && self.diagnostic_target(p).is_some() => {
                self.focused = false;
                self.reset_dwell(p, now);
                return false;
            }
            Char('d')
                if p.hosts.iter().any(|host| !host.mesh && host.ssh.is_none())
                    && self.diagnostic_target(p).is_none() =>
            {
                self.manual_local = true;
                self.manual_fleet = false;
                self.select_local(true, p);
                self.reset_dwell(p, now);
                return false;
            }
            Char('g' | 's') if self.local_default && self.fleet_available => {
                self.manual_local = false;
                self.manual_fleet = true;
                self.select_local(false, p);
                self.mode = if key.code == Char('s') {
                    Mode::Slideshow
                } else {
                    Mode::Grid
                };
                self.reset_dwell(p, now);
                return false;
            }
            _ if self.diagnostic_target(p).is_some() => {
                self.local.key(key.code);
                return false;
            }
            Char('l') | Left | Right if p.hosts.len() == 1 => "1 host",
            Char('l') | Right => {
                self.move_host(p, 1, now);
                return false;
            }
            BackTab | Left => {
                self.move_host(p, p.hosts.len() - 1, now);
                return false;
            }
            Char('s' | 'g') => {
                self.manual_fleet = true;
                let mode = if key.code == Char('s') {
                    Mode::Slideshow
                } else {
                    Mode::Grid
                };
                if self.mode != mode || self.focused {
                    self.mode = mode;
                    self.focused = false;
                    self.reset_dwell(p, now);
                    return false;
                }
                "Active"
            }
            Enter | Esc if self.focused || key.code == Enter => {
                self.focused = !self.focused;
                self.reset_dwell(p, now);
                return false;
            }
            Char(' ') if self.focused => "Focus",
            Char(' ') if self.mode == Mode::Grid => "Grid",
            Char(' ') if p.hosts.len() == 1 => "1 host",
            Char(' ') => {
                self.paused = !self.paused;
                self.reset_dwell(p, now);
                return false;
            }
            Char('o') if !self.focused && self.mode == Mode::Grid && p.hosts.len() > 1 => {
                self.grid_sort = self.grid_sort.next();
                self.scroll = 0;
                return false;
            }
            Char('f') => {
                self.footer = !self.footer;
                return false;
            }
            Char('b') => {
                self.bars = !self.bars;
                if self.bars { "Bars +" } else { "Bars -" }
            }
            Char('j' | 'k') | Up | Down if self.max_scroll == 0 => "All fit",
            Char('j') | Down if self.scroll < self.max_scroll => {
                self.scroll += 1;
                return false;
            }
            Char('k') | Up if self.scroll > 0 => {
                self.scroll -= 1;
                return false;
            }
            Char('j') | Down => "End",
            Char('k') | Up => "Top",
            _ => "? help",
        };
        self.notice = Some((message, now + Duration::from_secs(1)));
        false
    }

    fn select_local(&mut self, local: bool, profile: &Profile) {
        self.local_default = local;
        self.focused = false;
        self.scroll = 0;
        if local {
            self.fleet_selection = self.selected_id.take();
            self.selected = profile
                .hosts
                .iter()
                .position(|host| !host.mesh && host.ssh.is_none())
                .unwrap_or_default();
            self.selected_id = profile.hosts.get(self.selected).map(|host| host.id.clone());
        } else if self.fleet_selection.is_some() {
            self.selected_id = self.fleet_selection.take();
        }
    }

    fn reset_dwell(&mut self, p: &Profile, now: Duration) {
        self.due = now + Duration::from_secs(p.slide_seconds);
    }

    fn move_host(&mut self, p: &Profile, step: usize, now: Duration) {
        let index = (self.selected + step) % p.hosts.len();
        self.selected = if self.mode == Mode::Grid
            && !self.focused
            && !self.grid_order.is_empty()
            && self.grid_order.iter().all(|i| *i < p.hosts.len())
            && let Some(position) = self
                .grid_order
                .iter()
                .position(|&index| index == self.selected)
        {
            let len = self.grid_order.len();
            self.grid_order[(position + if step == 1 { 1 } else { len - 1 }) % len]
        } else {
            index
        };
        self.selected_id = Some(p.hosts[self.selected].id.clone());
        self.scroll = 0;
        self.reset_dwell(p, now);
    }

    fn text(&self, s: &str) -> String {
        if self.ascii {
            s.chars()
                .map(|c| if c.is_ascii() { c } else { '?' })
                .collect()
        } else {
            s.into()
        }
    }

    pub fn diagnostic_target(&self, p: &Profile) -> Option<usize> {
        let host = p.hosts.get(self.selected)?;
        ((self.local_default || self.focused) && !host.mesh && host.ssh.is_none())
            .then_some(self.selected)
    }

    #[cfg(test)]
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        p: &Profile,
        observations: &[Observation],
        now: Duration,
    ) {
        self.draw_with_diagnostics(frame, p, observations, &[], now);
    }

    pub fn draw_with_diagnostics(
        &mut self,
        frame: &mut Frame,
        p: &Profile,
        observations: &[Observation],
        diagnostics: &[Diagnostic],
        now: Duration,
    ) {
        let mut area = frame.area();
        if area.width < 24 || area.height < 8 {
            frame.render_widget(Paragraph::new("Resize 24x8  q quit"), area);
            return;
        }
        let pressure = if self.pin {
            observations
                .iter()
                .enumerate()
                .filter(|(_, obs)| {
                    matches!(
                        obs.status(now, p.stale_seconds).0,
                        Status::Fresh | Status::Recovered
                    )
                })
                .flat_map(|(idx, obs)| {
                    [(Metric::MemoryPressure, "mem"), (Metric::IoPressure, "IO")]
                        .into_iter()
                        .filter_map(move |(metric, label)| match obs.reading(metric) {
                            Reading::Percent(v)
                                if v >= p.thresholds.get(&metric).map_or(10., |t| t.warn) =>
                            {
                                Some((idx, label, v))
                            }
                            _ => None,
                        })
                })
                .max_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(idx, label, v)| {
                    format!("! {label} PSI {v:.0}% {}", self.text(&p.hosts[idx].label))
                })
        } else {
            None
        };
        if let Some(index) = self.diagnostic_target(p) {
            let empty = Diagnostic::default();
            self.local.draw(
                frame,
                local::Context {
                    hints: self.hints,
                    pinned: pressure.as_deref(),
                    host: &p.hosts[index],
                    ascii: self.ascii,
                    help: self.help,
                    focused: self.focused,
                    mesh_status: self.local_status,
                    can_resume_auto: self.automatic_layout && self.manual_local,
                    fleet_available: self.local_default && self.fleet_available,
                    profile: p,
                    observation: &observations[index],
                    diagnostic: diagnostics.get(index).unwrap_or(&empty),
                    now,
                },
            );
            return;
        }
        if self.help {
            let mut lines = vec![
                "OPS MON HELP",
                "? / Esc close  q quit",
                "h hints p pin / filter",
                self.sample_command.as_str(),
            ];
            if !self.focused {
                lines.push("Enter focus");
                lines.push(if self.mode == Mode::Grid {
                    "s slideshow"
                } else {
                    "g grid"
                });
            } else {
                lines.push("Enter / Esc return");
                lines.push("g grid  s slideshow");
            }
            if p.hosts.len() > 1 {
                lines.push("Left/Right change host");
                if self.mode == Mode::Slideshow && !self.focused {
                    lines.push(if self.paused {
                        "Space resume"
                    } else {
                        "Space pause"
                    });
                }
            }
            if self.max_scroll > 0 {
                lines.push("j/k scroll");
            }
            if !self.focused && self.mode == Mode::Grid && p.hosts.len() > 1 {
                lines.push("o change grid sort");
            }
            if p.hosts.iter().any(|host| !host.mesh && host.ssh.is_none()) {
                lines.push("d local diagnostics");
            }
            if self.automatic_layout && self.manual_fleet {
                lines.push("a automatic views");
            }
            lines.push("b bars  f footer");
            let mut help = lines.join("\n");
            for metric in [Metric::MemoryPressure, Metric::IoPressure] {
                let warn = p.thresholds.get(&metric).map_or(10., |t| t.warn);
                help.push_str(&format!("\n{metric:?} warn {warn}%"));
            }
            frame.render_widget(
                Paragraph::new(help).wrap(ratatui::widgets::Wrap { trim: false }),
                area,
            );
            return;
        }
        let top = area.rows().next().unwrap();
        area.y += 1;
        area.height -= 1 + u16::from(self.footer);

        // Keep a stable page size across hosts with different metric lists.
        // Reserve enough rows for readings before spending any on borders.
        let grid = self.mode == Mode::Grid && !self.focused;
        let filter = self.filter.to_lowercase();
        self.grid_order = (0..p.hosts.len())
            .filter(|&idx| {
                !grid
                    || filter.is_empty()
                    || p.hosts[idx].label.to_lowercase().contains(&filter)
                    || p.hosts[idx].id.to_lowercase().contains(&filter)
            })
            .collect();
        let count = self.grid_order.len();
        if count == 0 {
            frame.render_widget(
                Paragraph::new(format!("/{}\nNo matches | Esc clear", self.filter)),
                area,
            );
            return;
        }
        if grid && !self.grid_order.contains(&self.selected) {
            self.selected = self.grid_order[0];
            self.selected_id = Some(p.hosts[self.selected].id.clone());
            self.scroll = 0;
        }
        let (columns, rows, tag) = if self.focused {
            (1, 1, "FOCUS")
        } else if self.mode == Mode::Slideshow {
            (1, 1, if self.paused { "SLIDE PAUSED" } else { "SLIDE" })
        } else {
            let cap = if p.columns == 0 { count } else { p.columns };
            let columns = cap.min(count).min((area.width as usize / 28).max(1));
            let height = 1 + p.hosts.iter().map(|h| h.metrics.len()).max().unwrap();
            let rows = count
                .div_ceil(columns)
                .min((area.height as usize / height.max(4)).max(1));
            (columns, rows, "GRID")
        };
        let size = columns * rows;
        if grid {
            self.grid_sort
                .apply(&mut self.grid_order, p, observations, now);
        }
        let position = self
            .grid_order
            .iter()
            .position(|&index| index == self.selected)
            .unwrap_or(0);
        let page = position / size;
        let mut info = format!("{tag} {}/{}", position + 1, count);

        if self.mode == Mode::Grid && !self.focused {
            info.push_str(&format!(" p{}/{}", page + 1, count.div_ceil(size)));
        }
        let default_title = if area.width >= 40 {
            if self.ascii {
                "NDU - OPS MON"
            } else {
                "NDU · OPS MON"
            }
        } else {
            "OPS MON"
        };
        let mut title = self.text(
            self.notice
                .map(|(message, _)| message)
                .or(p.title.as_deref())
                .unwrap_or(default_title),
        );
        if grid && count > 1 && !matches!(self.grid_sort, GridSort::Profile) {
            title = format!("Sort:{}", self.grid_sort.label());
        }
        if let Some(alert) = pressure {
            title = alert;
            if area.width < 40 {
                info = format!("{}/{}", position + 1, count);
                title = title.replace(" PSI ", " ");
            }
        }
        if grid && (self.editing || !self.filter.is_empty()) {
            title = format!("/{}", self.filter);
        }
        let room = (top.width as usize).saturating_sub(info.len());
        let name = fit(&title, room.saturating_sub(1));
        let gap = " ".repeat(room.saturating_sub(name.width()));
        frame.render_widget(Paragraph::new(format!("{name}{gap}{info}")).bold(), top);

        for slot in 0..size.min(count - page * size) {
            let index = self.grid_order[page * size + slot];
            let x = |c: usize| area.x + (area.width as usize * c / columns) as u16;
            let y = |r: usize| area.y + (area.height as usize * r / rows) as u16;
            let (c, r) = (slot % columns, slot / columns);
            let cell = Rect::new(x(c), y(r), x(c + 1) - x(c), y(r + 1) - y(r));
            self.pane(frame, cell, p, index, &observations[index], now);
        }
        if self.footer {
            let mut hints = vec!["? help", "q quit"];
            if self.hints {
                hints.extend([
                    "h hints",
                    "p pin",
                    "PSI: stalled time",
                    self.sample_command.as_str(),
                ]);
            }
            if self.automatic_layout && self.manual_fleet {
                hints.push("a auto");
            }
            if count > 1 && self.mode == Mode::Slideshow && !self.focused {
                hints.push(if self.paused {
                    "Space resume"
                } else {
                    "Space pause"
                });
            }
            hints.push(if self.focused {
                "Esc return"
            } else {
                "Enter focus"
            });
            if count > 1 {
                hints.push("arrows host");
                if grid {
                    hints.push("o sort");
                }
            }
            if !self.focused {
                hints.push(if self.mode == Mode::Grid {
                    "s slides"
                } else {
                    "g grid"
                });
            }
            let mut hint = hints[0].to_owned();
            for item in &hints[1..] {
                if hint.len() + item.len() + 2 <= area.width as usize {
                    hint.push_str("  ");
                    hint.push_str(item);
                }
            }
            frame.render_widget(
                Paragraph::new(hint),
                Rect::new(area.x, area.bottom(), area.width, 1),
            );
        }
    }

    fn pane(
        &mut self,
        frame: &mut Frame,
        mut area: Rect,
        p: &Profile,
        index: usize,
        obs: &Observation,
        now: Duration,
    ) {
        let host = &p.hosts[index];
        if p.borders && area.height as usize >= host.metrics.len() + 3 && area.width >= 28 {
            let mut block = Block::bordered().border_type(BorderType::Plain);
            if self.ascii {
                block = block.border_set(symbols::border::Set {
                    top_left: "+",
                    top_right: "+",
                    bottom_left: "+",
                    bottom_right: "+",
                    horizontal_top: "-",
                    horizontal_bottom: "-",
                    vertical_left: "|",
                    vertical_right: "|",
                });
            }
            let inner = block.inner(area);
            frame.render_widget(block, area);
            area = inner;
        }
        let mut rows = area.rows();
        let Some(top) = rows.next() else {
            return;
        };
        let (status, age) = obs.status(now, p.stale_seconds);
        let tag = match status {
            Status::Waiting => "WAIT",
            Status::Offline => "OFFLINE",
            Status::Fresh => "OK",
            Status::Failed => "FAILED",
            Status::Stale => "STALE",
            Status::Recovered => "BACK",
        };
        let current = matches!(status, Status::Fresh | Status::Recovered);
        let state = match age {
            Some(age) => format!("{tag} {age}s"),
            None => tag.into(),
        };
        let width = area.width as usize;
        let label = self.text(&host.label);
        let selected = self.selected == index;
        let prefix = format!("{}{} ", if selected { ">" } else { " " }, index + 1);
        let room = width.saturating_sub(state.len() + prefix.len() + 1);
        let name = fit(&label, room);
        let spaces = " ".repeat(width.saturating_sub(prefix.len() + name.width() + state.len()));
        let header = format!("{prefix}{name}{spaces}{state}");
        let header = if selected {
            Paragraph::new(header).add_modifier(Modifier::REVERSED)
        } else {
            Paragraph::new(header).bold()
        };
        frame.render_widget(header, top);
        let omitted = host.metrics.len() > area.height.saturating_sub(1) as usize;
        let capacity = area.height.saturating_sub(1 + u16::from(omitted)) as usize;
        let skip = if selected {
            self.max_scroll = host.metrics.len().saturating_sub(capacity);
            self.scroll = self.scroll.min(self.max_scroll);
            self.scroll
        } else {
            0
        };
        for (&metric, row) in host
            .metrics
            .iter()
            .skip(skip)
            .take(capacity)
            .zip(rows.by_ref())
        {
            let label = match metric {
                Metric::Cpu => "cpu",
                Metric::Memory => "mem",
                Metric::Swap => "swap",
                Metric::Disk => &host.mount,
                Metric::IoPressure => "io stall10s",
                Metric::MemoryPressure => "mem stall10s",
                Metric::Load => "load 1m",
                Metric::Uptime => "uptime",
                Metric::NetworkRx => "rx",
                Metric::NetworkTx => "tx",
            };
            let (value, pct, detail) = format_reading(obs.reading(metric));
            let mut alert = "  ";
            let mut style = Style::new();
            if current
                && let (Some(limit), Some(v)) = (p.thresholds.get(&metric), pct)
                && v >= limit.warn
            {
                let critical = v >= limit.critical;
                alert = if critical { "!!" } else { "! " };
                style = style.bold();
                if !self.mono {
                    style = style.fg(match (critical, p.theme) {
                        (true, Theme::Light) => Color::Red,
                        (false, Theme::Light) => Color::Blue,
                        (true, _) => Color::Rgb(248, 81, 73),
                        (false, _) => Color::Rgb(210, 153, 34),
                    });
                }
            }
            let name = fit(
                label,
                width
                    .saturating_sub(value.len().max(6) + 3)
                    .min(12.max(label.len())),
            );
            let column = 12_usize.min(width.saturating_sub(value.len() + 3));
            let mut line = format!("{alert}{name:<column$} {value:>6}");
            if line.len() + detail.len() <= width {
                line.push_str(&detail);
            }
            if self.bars
                && let Some(v) = pct
                && width >= line.len() + 9
            {
                let n = (width - line.len() - 3).min(24);
                let on = (v * n as f64 / 100.).round() as usize;
                line.push_str(&format!(
                    " [{}{}]",
                    if self.ascii { "|" } else { "█" }.repeat(on),
                    ".".repeat(n - on)
                ));
            }
            frame.render_widget(Paragraph::new(line).style(style), row);
        }
        if omitted && let Some(row) = rows.next() {
            frame.render_widget(
                Paragraph::new(format!(
                    "{}-{}/{}  j/k scroll",
                    skip + 1,
                    skip + capacity,
                    host.metrics.len()
                )),
                row,
            );
        }
    }
}

fn fit(s: &str, room: usize) -> String {
    if s.width() <= room {
        return s.into();
    }
    if room == 0 {
        return String::new();
    }
    let mut out = String::new();
    for c in s.chars() {
        if out.width() + unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) >= room {
            break;
        }
        out.push(c);
    }
    out.push('~');
    out
}

fn iec(bytes: f64) -> String {
    let mut scaled = bytes;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if scaled < 1024. {
            return if scaled >= 100. || scaled.fract() == 0. {
                format!("{scaled:.0}{unit}")
            } else {
                format!("{scaled:.1}{unit}")
            };
        }
        scaled /= 1024.;
    }
    format!("{scaled:.1}ZiB")
}

fn format_reading(reading: Reading) -> (String, Option<f64>, String) {
    use Reading::*;
    let mut pct = None;
    let mut detail = String::new();
    let value = match reading {
        Unavailable => "--".into(),
        Unknown => "?".into(),
        Disabled => "off".into(),
        Percent(v) => {
            pct = Some(v);
            format!("{v:.2}%")
        }
        Space(u) => {
            let v = 100. * u.used as f64 / u.total as f64;
            pct = Some(v);
            detail = format!("  {}/{}", iec(u.used as f64), iec(u.total as f64));
            format!("{v:.1}%")
        }
        AvailableBytes(bytes) => format!("{} free", iec(bytes as f64)),
        Load(v) => format!("{v:.2}"),
        Uptime(s) => format!("{}d {:02}:{:02}", s / 86400, (s / 3600) % 24, (s / 60) % 60),
        Rate(bytes) => format!("{}/s", iec(bytes)),
    };
    (value, pct, detail)
}

#[cfg(test)]
mod tests;
