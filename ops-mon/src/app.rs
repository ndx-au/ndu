use crate::terminal_output::{NonblockingFd, TerminalOutput};
use crate::{
    mesh::{MeshAvailability, MeshSession},
    pool::Pool,
    profile::Profile,
    sample::Observation,
    view::View,
};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend, buffer::Buffer};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    flag,
};
use std::{
    io::{self, BufWriter, IsTerminal, Write},
    os::fd::AsRawFd,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(TerminalOutput::best_effort(), LeaveAlternateScreen, Show);
        let _ = disable_raw_mode();
    }
}

// Crossterm drains incomplete escape sequences after a readiness event. Keep
// those reads nonblocking so an incomplete sequence cannot trap the event loop.
struct NonblockingInput {
    fd: std::os::fd::RawFd,
    flags: libc::c_int,
}

impl NonblockingInput {
    fn start() -> io::Result<Self> {
        let fd = io::stdin().as_raw_fd();
        // SAFETY: fd is the live standard input for this interactive session.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, flags })
    }
}

impl Drop for NonblockingInput {
    fn drop(&mut self) {
        // SAFETY: stdin stays open for the lifetime of the session.
        unsafe { libc::fcntl(self.fd, libc::F_SETFL, self.flags) };
    }
}

pub fn run(profile: Profile, local_first: bool) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("a terminal is required"));
    }
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        flag::register(signal, stop.clone())?;
    }

    let mut mesh = if profile.mesh {
        MeshSession::acquire().unwrap_or_else(|error| MeshSession::unavailable(error.to_string()))
    } else {
        MeshSession::inactive()
    };
    let _output = NonblockingFd::start(libc::STDOUT_FILENO)?;
    enable_raw_mode()?;
    let _restore = Restore;
    execute!(TerminalOutput::new(&stop), EnterAlternateScreen, Hide)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(BufWriter::new(TerminalOutput::new(
        &stop,
    ))))?;
    let static_profile = Arc::new(profile);
    let mut view = View::new(&static_profile);
    view.local_default = local_first;
    let start = Instant::now();
    // Pool collects only configured local/SSH hosts — never mesh peers.
    let pool = Pool::start(
        &static_profile,
        start,
        stop.clone(),
        view.diagnostic_target(&static_profile),
    )?;
    let mut dirty = true;
    let mut previous = Buffer::default();
    let mut display = display_profile(&static_profile, &mesh);
    while !stop.load(Ordering::Relaxed) {
        let now = start.elapsed();
        if mesh.refresh() {
            display = display_profile(&static_profile, &mesh);
            dirty = true;
        }
        dirty |= view.update_mesh(
            local_first,
            mesh.has_reporting_peer(),
            mesh.availability(),
            &display,
            now,
        );
        dirty |= view.tick(&display, now);
        pool.set_diagnostic_target(if local_first {
            static_profile
                .hosts
                .iter()
                .position(|host| host.ssh.is_none())
        } else {
            view.diagnostic_target(&display)
        });
        if dirty {
            terminal.autoresize()?;
        }
        let mut state = pool.state();
        dirty |= state.changed(now, static_profile.stale_seconds);
        let mesh_observations = (dirty && static_profile.mesh)
            .then(|| merge_observations(&state.observations, &display, &mesh, now));
        if dirty {
            view.draw_with_diagnostics(
                &mut terminal.get_frame(),
                &display,
                mesh_observations.as_deref().unwrap_or(&state.observations),
                &state.diagnostics,
                now,
            );
        }
        drop(state);
        if dirty {
            dirty = false;
            // Crossterm otherwise emits color resets even for an empty diff.
            if terminal.current_buffer_mut() != &previous {
                previous.clone_from(terminal.current_buffer_mut());
                terminal.flush()?;
                terminal.backend_mut().flush()?;
            }
            terminal.swap_buffers();
        }
        let input = {
            let _input = NonblockingInput::start()?;
            if event::poll(Duration::from_millis(30))? {
                Some(event::read()?)
            } else {
                None
            }
        };
        if let Some(input) = input {
            match input {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
                        || view.key(key, &display, start.elapsed())
                    {
                        break;
                    }
                    dirty = true;
                }
                Event::Resize(_, _) => dirty = true,
                _ => {}
            }
        }
    }
    Ok(())
}

fn display_profile(static_profile: &Profile, mesh: &MeshSession) -> Profile {
    let mut display = static_profile.clone();
    if static_profile.mesh {
        display.hosts = mesh.extend_hosts(&static_profile.hosts);
        display.title = match mesh.availability() {
            MeshAvailability::Unavailable { reason } => Some(format!("MESH UNAVAILABLE: {reason}")),
            MeshAvailability::Active { scenario } => Some(format!("MESH: {scenario}")),
            MeshAvailability::Off => display.title,
        };
    }
    display
}

fn merge_observations(
    static_obs: &[Observation],
    display: &Profile,
    mesh: &MeshSession,
    now: Duration,
) -> Vec<Observation> {
    let static_count = display.hosts.iter().filter(|h| !h.mesh).count();
    let mut out = Vec::with_capacity(display.hosts.len());
    for i in 0..static_count {
        out.push(static_obs.get(i).cloned().unwrap_or_default());
    }
    while out.len() < display.hosts.len() {
        out.push(Observation::default());
    }
    mesh.apply_observations(&mut out, now);
    out
}
