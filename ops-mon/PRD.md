# Ops Mon product requirements

Revision 1.0 · [Roadmap](ROADMAP.md) · [Profile schema](schema/profile-v1.json)

## R1 · Purpose and boundaries

An operator leaves a terminal visible while working, compares hosts at a glance and occasionally changes the view. Deliver one small Rust executable using Ratatui and Crossterm. Support headless Linux and conventional SSH terminals first. Treat Herdr split panes and narrow Moshi sessions as primary environments.

All interaction is host navigation or display selection. No service actions, process management, shell console, alerts, database, web UI, agent installation, daemon or mandatory Ops Man dependency. No persistent history. No remote writes. Collect only from configured targets as the invoking user.

## R2 · Launch and profiles

- Bare `ops-mon` opens an in-memory local-only profile. `ops-mon --config FILE` selects exactly one JSON document. Never merge ambient host lists, write preferences or fall back after an error. Independent processes may show different profiles.
- `ops-mon --check --config FILE` validates offline, prints field-specific diagnostics and exits without opening a TUI or connecting. Return 0 on success and 2 for invalid input. Support help and version. No interactive setup.
- The v1 schema defines allowed keys, bounds and defaults. Apply defaults explicitly. Reject duplicate keys, duplicate host IDs, blank labels, unsafe terminal sequences, parent path components, staleSeconds at or below either refreshSeconds or timeoutSeconds, and warn at or above critical. Report the file and field path. Treat $schema as editor metadata only.
- Hosts follow array order. Each has one local source or an existing SSH alias. Default label to ID. Host metrics replace the global ordered list. Thresholds apply only where configured, at or above the specified percentages. No threshold implies no emphasis. Never interpret JSON values as commands or credentials.
- Switching files means launching with the new path. Runtime view changes expire on exit. Keep v1 small. Exclude embedded scripting, arbitrary widgets and a configuration editor.

## R3 · Observations

Use Linux kernel counters and filesystem statistics locally. For a remote host use one bounded, noninteractive OpenSSH collection per refresh with a fixed read-only query and ordinary Linux utilities. Honor existing SSH aliases and host-key verification. No password prompts, automatic trust changes, arbitrary remote commands or installation. Select configured mount and interface from returned data locally. Bound bytes, wall time and concurrency. Cancel and reap collectors on exit.

| Field | Meaning |
| --- | --- |
| cpu | Busy percent over successive samples, excluding idle and I/O wait. Avoid double-counting guest time. |
| memory, swap | Used percentage and optional used/total IEC bytes. Memory uses MemAvailable. Distinguish disabled swap. |
| disk | Usage of the exact selected mount, labeled with its path. Never substitute root for a missing mount. |
| ioPressure, memoryPressure | Linux PSI some avg10, labeled as stall percent over ten seconds. |
| load, uptime | One-minute load average and elapsed time since boot. |
| networkRx, networkTx | IEC bytes per second from successive counters on the named interface, or summed non-loopback interfaces when omitted. |

First delta, reboot, counter regression or changed interface set requires a fresh baseline. Show unknown rather than zero. Track age with a monotonic clock. Separate unavailable fields, never connected, fresh, failed with last reading, stale and recovered states. On failure immediately flag the host and show the age of any retained values. Mark stale at the configured boundary. Never use stale values as a current health claim.

Refresh all hosts on a fair bounded schedule, independent of visibility and slide timing. Skip overlapping polls, bound retries and avoid catch-up bursts after resume. Keep one last observation and delta baseline per host. No per-frame network activity. A slow host cannot block input, rendering or healthy collectors.

## R4 · Terminal contract

- **Grid.** One pane per visible host. Fit as many as possible. Zero columns means automatic. A positive count is an upper bound. Reflow and paginate in profile order before clipping data. Show page number, selection, host identity, freshness and the highest-priority metrics that fit. Indicate omitted rows.
- **Slideshow.** One host fills the available terminal. Advance in configured order, including offline hosts, and wrap. Show host position and paused state. Manual advance resets the dwell timer. Pause freezes rotation only. A single host never flickers or advances.
- **Focus.** Enter inspects the selection full-screen with no automatic advance. Enter or Esc returns to the prior mode and pause state, preserving the selected host. Keep the same host ID across resize, reconnect and layout changes.
- **Keys.** h/l or left/right move one host with wrap, j/k or down/up scroll metrics, g selects grid, s selects slideshow, Space toggles rotation in slideshow, b toggles bars, f toggles footer, ? toggles help, q quits. Help suspends rotation while open. Show feedback when a key has no applicable action. No mouse, chords or function keys required.
- **Readability.** Numeric values and units take priority over bars and borders. Keep status visible with the footer hidden. Distinguish selection, warning and critical with text or symbols even in monochrome. Honor NO_COLOR. Provide plain ASCII and avoid special font dependencies. Sanitize control characters and fit by terminal-cell width. Disambiguate truncated host labels with stable position numbers.
- **Small screens.** Support 80×24 and 120×40 grids, a 40×12 split and 32×16 portrait. A one-pane page is valid. At less than 24 columns or eight rows, show a short resize message and retain quit. Restore cursor, alternate screen and input mode on quit, interrupt and handled error. Use differential redraws and no animation.

Use these journeys as the functional contract for terminal design. Follow the shared Stitch workflow for the initial design language, reuse sufficient exports and DESIGN.md, and adapt locally to actual cell geometry. Use only fictional readings. A design image cannot establish terminal compatibility.

## R5 · Acceptance budgets

On a release build with eight simulated hosts, five-second polling, parallelism four and one stalled host, measure ten minutes of steady use. Target under 1% of one core on average for the dashboard process, under 32 MiB peak dashboard RSS and p95 key-to-visible-response below 100 ms over 100 inputs. Report collector overhead separately, including child count and traffic. Require no unbounded memory, descriptor or child growth. Render the first frame within one second without waiting for remote results. No updates on an unchanged frame. Test real client compatibility separately from pseudo-terminal tests.

## NDU suite extension · approved scope

This extension applies to P05 onward. Preserve the original standalone behavior and constraints for all earlier phases. The optional mesh is an explicit extension to the original local and configured-target scope. No listener, announcement or network discovery by default. Only a user request can enable sharing. NDU owns the single user-scoped meshd, release installer, branding and versioned contracts. This product owns its local interface. Never add network control paths, disclose raw operational data or require a sibling checkout. Use versioned synthetic fixtures until live compatibility is verified.

Support agent-first CLI operation and stable JSON. Give concise usage, one valid example and https://github.com/ndx-au/ops-mon/wiki on unusable human invocations. Preserve meaningful bare defaults and keep diagnostics out of machine output. Use NDU visual assets with ASCII and narrow-terminal fallbacks. Neon owns the wiki. Verify released documentation against the actual binary.

Target a public beta after independent qualification. Review licensing, history, private data, security, anonymous standalone installation, platform coverage, update and rollback before promotion. Preserve existing access settings until an explicit publication decision.

## R6 · First-use diagnostics and fleet monitoring

P12–P15 update bare launch, the default single-host layout and in-memory history. Earlier phase contracts describe the behavior qualified in those phases. Explicit profile selection and offline validation remain supported.

- Bare `ops-mon` displays full local diagnostics immediately and uses the existing read-only meshd observer contract automatically. Only peers delivering fresh, accepted host telemetry make up the live fleet. When the first live peer arrives, the automatic view becomes a compact summary grid including the local host. When the last expires it returns to local diagnostics. Explicit operator view choices take precedence during the session. Surface unavailable mesh with local sampling continuing.
- `ops-mon --standalone` starts local diagnostics with no meshd socket contact, discovery, lease or mesh traffic. Keep explicitly configured profiles and the existing affirmative `--mesh` flag. Document and validate conflicting flags and mesh/profile settings before connecting. Automatic observing stays within existing configured LAN and tailnet scope and cannot enable sharing or widen exposure silently.
- The local diagnostic view shows aggregate and per-core CPU, memory, swap, load, mount capacity, CPU/memory/I/O pressure where available, storage device activity, interface traffic and ranked local processes. Rankings identify PID and the active metric, with CPU and memory at minimum. Include disk rates where readable. Show read-only labels and bounded summaries. Treat process exit, permission restrictions, missing native counters and unsupported fields as explicit states. Distinguish interval-dependent warmup, genuine zero and stale data.
- Retain up to the last five minutes of observations in memory, subject to a fixed sample-count ceiling. Show direction, units and the window in diagnostic trends. Show missing, reset and stale intervals as gaps. Drop history on exit and keep raw process data and local device detail out of mesh payloads.
- Prioritize numeric labels, sample age and keyboard access while resizing. At 80×24 and 132×42, expose all diagnostics through visible data or labeled sections. At 40×12 and 32×16, prioritize useful current observations and make remaining sections reachable without a mouse. Focus the local host into its diagnostics and remote hosts into the metrics the configured transport actually supplies. Expose source, sample age and data limitations directly in the view. See the [terminal UI contract](docs/UI-SPEC.md).
