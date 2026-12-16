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

pub struct View {
    bars: bool,
    footer: bool,
    selected: usize,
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
            bars: profile.bars,
            footer: profile.footer,
            selected: 0,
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

    // Use the same monotonic clock as sampling, but never trigger a poll.
    pub fn tick(&mut self, p: &Profile, now: Duration) -> bool {
        let removed_selection = self.selected >= p.hosts.len();
        if removed_selection {
            self.selected = p.hosts.len().saturating_sub(1);
            self.scroll = 0;
            self.reset_dwell(p, now);
        }
        let expired = self.notice.is_some_and(|(_, until)| now >= until);
        if expired {
            self.notice = None;
        }
        if self.mode == Mode::Slideshow
            && !self.paused
            && !self.focused
            && !self.help
            && p.hosts.len() > 1
            && now >= self.due
        {
            self.move_host(p, 1, now);
            return true;
        }
        expired || removed_selection
    }

    pub fn key(&mut self, key: KeyEvent, p: &Profile, now: Duration) -> bool {
        use KeyCode::*;
        self.notice = None;
        let message = match key.code {
            Char('q') => return true,
            Char('?') | Esc if self.help => {
                self.help = false;
                self.reset_dwell(p, now);
                return false;
            }
            _ if self.help => return false,
            Char('?') => {
                self.help = true;
                return false;
            }
            Char('l' | 'h') | Left | Right if p.hosts.len() == 1 => "1 host",
            Char('l') | Right => {
                self.move_host(p, 1, now);
                return false;
            }
            Char('h') | Left => {
                self.move_host(p, p.hosts.len() - 1, now);
                return false;
            }
            Char('s' | 'g') => {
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

    fn reset_dwell(&mut self, p: &Profile, now: Duration) {
        self.due = now + Duration::from_secs(p.slide_seconds);
    }

    fn move_host(&mut self, p: &Profile, step: usize, now: Duration) {
        self.selected = (self.selected + step) % p.hosts.len();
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

    pub fn draw(
        &mut self,
        frame: &mut Frame,
        p: &Profile,
        observations: &[Observation],
        now: Duration,
    ) {
        let mut area = frame.area();
        if area.width < 24 || area.height < 8 {
            frame.render_widget(Paragraph::new("Resize 24x8  q quit"), area);
            return;
        }
        if self.help {
            let brand = if area.width >= 40 {
                if self.ascii {
                    "NDU - OPS MON"
                } else {
                    "NDU · OPS MON"
                }
            } else {
                "OPS MON"
            };
            let keys = format!(
                "{brand}    ? / Esc close\n\
                 h/l  previous / next\n\
                 j/k  scroll down / up\n\
                 g/s  grid / slideshow\n\
                 Space  pause / resume\n\
                 Enter  focus / return\n\
                 b bars    f footer\n\
                 q quit    ! warn !! crit"
            );
            frame.render_widget(Paragraph::new(keys), area);
            return;
        }
        let top = area.rows().next().unwrap();
        area.y += 1;
        area.height -= 1;
        if self.footer {
            area.height -= 1;
            let hint = if area.width >= 80 {
                "h/l host  j/k scroll  g grid  s slides  Space pause  Enter focus  ? help  q quit"
            } else if area.width >= 40 {
                "h/l host  g/s mode  ? help  q quit"
            } else {
                "h/l host  ? help  q quit"
            };
            frame.render_widget(
                Paragraph::new(hint),
                Rect::new(area.x, area.bottom(), area.width, 1),
            );
        }

        // Keep a stable page size across hosts with different metric lists.
        // Reserve enough rows for readings before spending any on borders.
        let count = p.hosts.len();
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
        let page = self.selected / size;
        let mut info = format!("{tag} {}/{}", self.selected + 1, count);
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
        let title = self.text(
            self.notice
                .map(|(message, _)| message)
                .or(p.title.as_deref())
                .unwrap_or(default_title),
        );
        let room = top.width as usize - info.len();
        let name = fit(&title, room.saturating_sub(1));
        let gap = " ".repeat(room.saturating_sub(name.width()));
        frame.render_widget(Paragraph::new(format!("{name}{gap}{info}")).bold(), top);

        for slot in 0..size.min(count - page * size) {
            let index = page * size + slot;
            let x = |c: usize| area.x + (area.width as usize * c / columns) as u16;
            let y = |r: usize| area.y + (area.height as usize * r / rows) as u16;
            let (c, r) = (slot % columns, slot / columns);
            let cell = Rect::new(x(c), y(r), x(c + 1) - x(c), y(r + 1) - y(r));
            self.pane(frame, cell, p, index, &observations[index], now);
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
