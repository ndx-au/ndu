# Ops Mon roadmap

**Resume M7.** P12 and P13 passed. Complete P14 #178 by repeating the [physical LAN trial](../docs/ux/physical-lan.md) with changing CPU and memory in both directions, separate transport runs, expiry and recovery. Extend the [WSL 2 standalone check](../docs/ux/wsl-trial.md) to guest connectivity. P15 requires live readings, responsive navigation and isolation across the fleet. Count only fresh reporting peers.

Plan 1.3 · [Requirements](PRD.md) · [Workflow](AGENTS.md)

| Milestone | Phases | Acceptance |
| --- | --- | --- |
| M0 · Local display | P00–P01 | One binary can validate a profile and show accurate local readings. |
| M1 · Multi-host monitor | P02–P03 | Both layouts work across reachable and unavailable hosts with bounded collection. |
| M2 · Terminal qualification | P04 | Installable release with measured overhead and independent Herdr and Moshi evidence. |

At each phase entry inspect existing issues and compose stable Pnn-Snn workslices with dependencies, concrete exit gates and independent verification. Map real issues here and create ROADMAP.state.json at the first mapping. Use synthetic hostnames and sanitized evidence. Record the tested revision, environment, normal result and a known-bad failure for each decisive check. Keep unavailable live setups on separate external slices.

## P00 · Launch a profile

**M0 entry.** Start from R1–R2, the checked-in schema and examples. No live hosts required.

1. Bootstrap Rust, Ratatui, Crossterm and JSON parsing, with lockfile, CLI help, version and automated build, lint and test checks.
2. Implement offline validation, defaults, semantic checks and diagnostics. Establish deterministic fixture clocks and an invocation counter for collectors.
3. Independently run the executable against all three examples and malformed variants. Verify two simultaneous profiles never share settings.

**Exit.** Validation accepts the examples, rejects duplicate IDs, ambiguous sources, invalid timings and unknown keys, identifies the bad field and performs zero polls or writes. A broken fallback to local after an invalid file must fail.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P00-S01 | [#1](https://github.com/ndx-au/ops-mon/issues/1) | Build the terminal executable and CLI | None |
| P00-S02 | [#2](https://github.com/ndx-au/ops-mon/issues/2) | Validate v1 profiles offline | P00-S01 |
| P00-S03 | [#3](https://github.com/ndx-au/ops-mon/issues/3) | Independently verify the profile launch gate | P00-S01 P00-S02 |

## P01 · Read one Linux host

**M0 entry.** P00. Cover R3 and the single-pane portion of R4.

Implement local sampling, time and counter deltas, freshness and a minimal keyboard-driven display. Compare readings to controlled counters and independent local observations. Cover counter reset, missing PSI, disabled swap and missing mounts.

**Exit.** Launch the local example in a pseudo-terminal. First delta is unknown, the next matches the fixture, unavailable fields stay explicit and quit restores the terminal. A collector silently selecting root for an absent mount fails.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P01-S01 | [#5](https://github.com/ndx-au/ops-mon/issues/5) | Measure local Linux counters and track freshness | P00-S03 |
| P01-S02 | [#6](https://github.com/ndx-au/ops-mon/issues/6) | Display one local host in a terminal pane | P01-S01 |
| P01-S03 | [#7](https://github.com/ndx-au/ops-mon/issues/7) | Independently verify the local display gate | P01-S01 P01-S02 |

## P02 · Collect multiple hosts without blocking

**M1 entry.** P01 observation model. Independent of layout development.

Implement bounded SSH collection and fair scheduling. Exercise slow, unavailable, malformed, oversized and recovered sources alongside healthy peers. Use a fake SSH executable recording calls before checking a disposable real Linux target.

**Exit.** Under a controlled clock, show no overlapping calls per host, no excess parallelism, no starvation, explicit sample ages and no child left after exit. A deliberately serial blocked refresh fails. Record real SSH compatibility separately from simulated results.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P02-S01 | [#8](https://github.com/ndx-au/ops-mon/issues/8) | Collect bounded Linux readings over OpenSSH | P01-S01 |
| P02-S02 | [#9](https://github.com/ndx-au/ops-mon/issues/9) | Schedule all hosts fairly without blocking the terminal | P02-S01 P01-S02 |
| P02-S03 | [#10](https://github.com/ndx-au/ops-mon/issues/10) | Qualify collection on disposable Linux OpenSSH | P02-S02 |
| P02-S04 | [#11](https://github.com/ndx-au/ops-mon/issues/11) | Independently verify the multi-host collection gate | P02-S01 P02-S02 P02-S03 |

## P03 · Compare hosts and rotate views

**M1 entry.** P00 profile model and P01 presentation. Use fixture hosts while P02 proceeds. Integrate P02 before M1 sign-off.

Implement R4 with one shared pane renderer, grid pagination, slideshow, focus, help, scrolling and display toggles. Use the functional contract and reuse design assets. Test 1, 4, 8 and 64 hosts including duplicate labels, long names and partial outages.

**Exit.** Replay keys at every R4 size. Verify exact host order, full dwell after manual navigation, wrap, pause with continuing samples, help, resize and reconnect. Every host remains reachable. Reject a timer that advances during pause and a grid that silently loses hosts. Confirm native and ASCII output over an SSH terminal.

P03-S01 and P03-S02 can use fixture observations in a separate worktree while P02 proceeds. Run P03-S03 with the integrated collector and scheduler. M1 sign-off also requires the independent P02 gate.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P03-S01 | [#12](https://github.com/ndx-au/ops-mon/issues/12) | Compare hosts in a responsive paged grid | P01-S02 |
| P03-S02 | [#13](https://github.com/ndx-au/ops-mon/issues/13) | Navigate slides, focus and display options | P03-S01 |
| P03-S03 | [#14](https://github.com/ndx-au/ops-mon/issues/14) | Exercise integrated views through PTYs and OpenSSH | P03-S02 P02-S01 P02-S02 |
| P03-S04 | [#15](https://github.com/ndx-au/ops-mon/issues/15) | Independently verify the multi-host display gate | P03-S01 P03-S02 P03-S03 P02-S04 |

## P04 · Qualify Herdr and Moshi

**M2 entry.** P02 and P03 integrated. R4–R5. Keep client trials independent.

- Measure the release binary under the specified workload. Include slow input and continuous redraw controls that must fail the budget checks. Document installation, example selection, keyboard reference and removal.
- In Herdr, run the grid alongside another pane. Split, resize, switch away and return. Verify focus, key delivery, readable data and clean exit.
- In Moshi, run the slideshow in a narrow session. Use single-character navigation, pause, change orientation and reconnect to a persistent session. Verify continued sampling and no burst of queued polls on return.

**Exit.** Record client versions, terminal dimensions, transport, measurements and observed behavior. Do not claim either client from a simulated terminal alone. If access is pending, finish all other checks and report the precise remaining trial.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P04-S01 | [#16](https://github.com/ndx-au/ops-mon/issues/16) | Measure the release dashboard under sustained load | P03-S03 |
| P04-S02 | [#17](https://github.com/ndx-au/ops-mon/issues/17) | Install and operate the standalone dashboard | P03-S03 |
| P04-S03 | [#18](https://github.com/ndx-au/ops-mon/issues/18) | Qualify a live Herdr grid in a split workspace | P03-S03 |
| P04-S04 | [#100](https://github.com/ndx-au/ndu/issues/100) | Qualify a live Moshi slideshow and reconnect | P03-S03 |
| P04-S05 | [#101](https://github.com/ndx-au/ndu/issues/101) | Independently verify terminal qualification and release readiness | P03-S04 P04-S01 P04-S02 P04-S03 P04-S04 |


## M3 · NDU integration and public beta

P05–P07 · [Product requirements](PRD.md). Start at P05. At phase entry, search live issues and compose the phase’s Pnn-Snn mappings with dependencies, observable acceptance and independent verification. Keep earlier external gates open. Continue independent work when a trial or sibling blocks integration. Use pinned fixtures first, then record live versions, negative controls, platform limits and operator evidence separately. No visibility changes, production deployment, trial restarts or live workload actions during development.

NDU owns release assembly, shared assets and meshd. Start with ndx-au/ndu revision 09d0941, protocol/README.md and protocol/examples/summary.json, or equivalent local fixtures. Follow the versioned NDU P02 contract once published. Standalone builds and tests must work without private dependencies. Mesh summaries are untrusted and read-only. Support approved LAN and tailnet interfaces only, no app login, no wildcard exposure, no raw provider data and no remote control. Gate public beta on the PRD review and all applicable acceptance evidence.

## P05 · Reusable host sampling loop

**M3 entry.** P01 local samples and current CLI. Physical Moshi review remains independent.

**Outcome.** Expose a fixed passive local sampling entry point for meshd with explicit schema version, units, age and unavailable counters. Share implementation with the dashboard. Preserve Linux and macOS differences.

**Exit gates.** Prove one bounded loop serves several subscribers with cancellation, no TUI escapes in machine output and no duplicate collectors. Regression test unconfigured local startup, SSH profiles and no listeners by default.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P05-S01 | [#22](https://github.com/ndx-au/ops-mon/issues/22) | Share a versioned local sample producer | P01-S01 |
| P05-S02 | [#23](https://github.com/ndx-au/ops-mon/issues/23) | Bound one sampling loop across subscribers | P05-S01 |
| P05-S03 | [#24](https://github.com/ndx-au/ops-mon/issues/24) | Expose a passive machine sample entry point | P05-S01 P05-S02 |
| P05-S04 | [#25](https://github.com/ndx-au/ops-mon/issues/25) | Independently verify the reusable sampling loop gate | P05-S01 P05-S02 P05-S03 |

## P06 · Opt-in mesh dashboard

**M3 entry.** P05. Start with NDU P02 fixtures. Require P03 for live interop.

**Outcome.** Implement ops-mon --mesh and explicit profile opt-in. Acquire a user-scoped listener lease and display participating hosts in grid and slideshow. Preserve static SSH targets, stable selection, ordering, pause and focus. Surface transport, conflicts and missing data.

**Exit gates.** Exercise LAN-only, tailnet-only, overlap, spoofed identity, stale expiry, disconnect, restart, unavailable meshd and last-viewer cleanup. Confirm no remote writes or SSH fallback to discovered hosts.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P06-S01 | [#26](https://github.com/ndx-au/ops-mon/issues/26) | Opt-in `--mesh` and user-scoped listener lease | P05-S03 |
| P06-S02 | [#27](https://github.com/ndx-au/ops-mon/issues/27) | Fixtures-first mesh peer grid and slideshow | P06-S01 P03-S03 |
| P06-S03 | [#28](https://github.com/ndx-au/ops-mon/issues/28) | Mesh lease and transport edge cases | P06-S01 P06-S02 |
| P06-S04 | [#29](https://github.com/ndx-au/ops-mon/issues/29) | Independently verify the opt-in mesh dashboard gate | P06-S01 P06-S02 P06-S03 |

## P07 · Terminal experience and public beta

**M3 entry.** Help and wiki updates can start now. Integrated exit requires P06 and retained P04 evidence.

**Outcome.** Add wiki pointers to invalid invocations and help, explain mesh exposure and profiles, and keep the bare local dashboard. Test branding only where it fits.

**Exit gates.** Repeat eight-host benchmarks under the existing PRD limits with mesh overhead separately reported. Qualify Herdr splits, real Moshi portrait and reconnect, platform packages and clean shutdown. Preserve outstanding terminal review.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P07-S01 | [#30](https://github.com/ndx-au/ops-mon/issues/30) | CLI wiki pointers, bare-local preservation, branding fallbacks, and mesh docs | P06-S04 |
| P07-S02 | [#31](https://github.com/ndx-au/ops-mon/issues/31) | Repeat R5 8-host release benchmarks with mesh overhead and qualify Herdr/shutdown | P06-S04 |
| P07-S03 | [#32](https://github.com/ndx-au/ops-mon/issues/32) | Public-beta readiness audit, Linux packaging/rollback, and doc-vs-binary parity | P07-S01 P07-S02 |
| P07-S04 | [#102](https://github.com/ndx-au/ndu/issues/102) | Qualify real physical Moshi portrait and reconnect (external; preserves NDU #100/#101) | P07-S01 P07-S02 |
| P07-S05 | [#103](https://github.com/ndx-au/ndu/issues/103) | Qualify non-Linux packages and human public-beta promotion (external) | P07-S03 |
| P07-S06 | [#104](https://github.com/ndx-au/ndu/issues/104) | Independently verify terminal experience and public beta gate | P07-S01 P07-S02 P07-S03 P07-S04 P07-S05 |

## M4 · Reliable telemetry on constrained links

Use the [NDU contract](https://github.com/ndx-au/ndu/tree/main/protocol) and [P07–P08 fleet tests](https://github.com/ndx-au/ndu/blob/main/ROADMAP.md). Pin a revision for reproducible checks. Keep mesh off by default. At phase entry, reconcile existing issues before mapping new slices. Run independent fixture checks while live dependencies are pending. Record sanitized evidence and exact revisions separately for simulations and real hosts. Preserve existing trial, release and human visibility gates.

## P08 · Low-bandwidth collection profiles

**M4 entry.** Build on P05–P06. Use pinned NDU vectors for mesh and test configured SSH independently.

**Outcome.** Offer a declarative constrained profile with bounded cadence, timeout, stale age and retry settings. Reuse owned SSH connections where supported. Compare compact samples with compression on and off. Track per-host bytes, age and retry count. Preserve the default profile, host trust and transport choice.

**Exit gates.** Replay a link where short polls time out. Compare ten-minute cold-poll and persistent trials at equal cadence. Report success rate, p95 age and bytes per delivered sample. Demonstrate lower traffic, bounded children, no implicit SSH fallback, no catch-up burst and responsive keys while a peer is offline. For real constrained-link runs, report payload and wire bytes separately where observable, first valid data, refresh gaps, stale samples and clean exit. Pin the binary and compare cold and reused SSH at equal cadence; record mesh separately. Existing SSH-only field evidence cannot qualify mesh.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P08-S01 | [#36](https://github.com/ndx-au/ops-mon/issues/36) | Declarative constrained profile and bounded retry scheduling | P05-S04 P06-S04 |
| P08-S02 | [#37](https://github.com/ndx-au/ops-mon/issues/37) | Owned SSH connection reuse, compact samples, and per-host telemetry | P08-S01 |
| P08-S03 | [#38](https://github.com/ndx-au/ops-mon/issues/38) | Link-timeout replay, 10-minute cold-poll vs persistent trial, and pinned NDU vectors | P08-S02 |
| P08-S04 | [#39](https://github.com/ndx-au/ops-mon/issues/39) | Independently verify the low-bandwidth collection profiles gate | P08-S01 P08-S02 P08-S03 |

## P09 · macOS sampling and mixed fleet display

**M4 entry.** Start cold-sample tests from P05. Use P08 and the NDU fleet harness for end-to-end review.

**Outcome.** Keep CPU counters warm across subscriptions. Mark the first insufficient interval as warming up. Show unavailable metrics explicitly. Test both Linux and macOS as collector and viewer in grid and slideshow.

**Exit gates.** Run 100 cold starts on a real Mac. Require a valid CPU delta by the second valid interval and no fabricated zero. Test reconnect, resize and pause under loss against existing terminal budgets. Attach platform evidence to #34. Physical Moshi #19 and #33 require a separate device session.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P09-S01 | [#40](https://github.com/ndx-au/ops-mon/issues/40) | Warm CPU counters, explicit `warming_up` state, and Linux/macOS unavailable metrics | P05-S04 P08-S04 |
| P09-S02 | [#41](https://github.com/ndx-au/ops-mon/issues/41) | Mixed Linux/macOS fleet display and reconnect/resize/pause under packet loss | P09-S01 P08-S04 |
| P09-S03 | [#105](https://github.com/ndx-au/ndu/issues/105) | Run 100 cold starts and live macOS collector/viewer qualification (external) | P09-S01 P09-S02 |
| P09-S04 | [#106](https://github.com/ndx-au/ndu/issues/106) | Independently verify the macOS sampling and mixed fleet display gate | P09-S01 P09-S02 P09-S03 |


## M5 · Dashboard lifecycle reliability

## P10 · Terminal disconnect and bounded shutdown

**M5 entry.** The existing P03-S03 fixture and terminal checks. Independent of live mesh, provider qualification and physical device access.

**Outcome.** Prevent the dashboard from spinning after terminal input disappears. Shut down after PTY owner loss or termination signals and release owned resources. Preserve the normal terminal controls and read-only contract.

**Exit gates.** After terminal hangup, PTY owner exit or SIGTERM, the dashboard exits within two seconds with no owned collectors left. Ordinary quit still restores the terminal and navigation retains its responsiveness budget. An independent reviewer reruns the bounded regression and checks that a known-bad loop or child leak fails.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P10-S01 | [#44](https://github.com/ndx-au/ops-mon/issues/44) | Exit the dashboard on terminal hangup and reap owned workers | P03-S03 |
| P10-S02 | [#45](https://github.com/ndx-au/ops-mon/issues/45) | Regress abrupt terminal loss, signal delivery and parent teardown | P10-S01 |
| P10-S03 | [#46](https://github.com/ndx-au/ops-mon/issues/46) | Independently verify terminal lifecycle and cleanup | P10-S01 P10-S02 |

## M6 · Live NDU mesh subscriptions

## P11 · Real meshd viewer integration

**Entry.** P10-S03 and the [NDU observer contract at 27dadee](https://github.com/ndx-au/ndu/blob/27dadee8e108584b5aeca22ed86eb32eb634fcae/src/bin/meshd/local.rs) are available. Live provider and cross-host evidence remains tracked by its owning issues.

**Outcome.** An explicitly enabled Ops Mon viewer subscribes to NDU's real observer socket with the read-only `ops-mon.sample` capability. Keep standalone and fixture behavior intact.

**Exit gates.** Run the installed opt-in entry points with a pinned running daemon. Verify handshake and freshness, bounded reconnect, two independent viewers sharing one daemon sampler, viewer cleanup and existing terminal shutdown deadlines. Exercise omitted-handshake and leaked-viewer controls. Record controlled publishers, live providers, local IPC and physical transport evidence separately. Preserve prior external qualification and release gates.

Continue real macOS CPU and mixed-platform grid/slideshow qualification in #42, and physical Moshi checks in #19 and #33.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P11-S01 | [#48](https://github.com/ndx-au/ops-mon/issues/48) | Subscribe to the real NDU viewer socket as Ops Mon | P10-S03 |
| P11-S02 | [#49](https://github.com/ndx-au/ops-mon/issues/49) | Qualify Ops Mon against a pinned running NDU meshd | P11-S01 |
| P11-S03 | [#50](https://github.com/ndx-au/ops-mon/issues/50) | Independently verify Ops Mon live mesh subscription | P11-S01 P11-S02 |

## M7 · Local diagnostics and first-use fleet monitoring

Respond to the [Ops Mon trial](../docs/ux/ops-mon-trial.md), the [monitor comparison](../docs/ux/comparison.md) and the [mesh first-use trial](../docs/ux/mesh-trial.md). The [terminal UI contract](docs/UI-SPEC.md) and [product requirements](PRD.md#r6--first-use-diagnostics-and-fleet-monitoring) govern P12–P15. Preserve all earlier external client, platform and release qualification gates.

## P12 · Diagnose the local host in the terminal

**Entry.** The reusable local sampler, terminal lifecycle and native workspace are available through P05-S04, P10-S03 and [NDU P12-S04](https://github.com/ndx-au/ndu/issues/88). No live peer, physical client or package promotion is required for this phase.

**Outcome.** With one local host, the normal dashboard opens diagnostics directly. An operator can identify saturated CPU cores and rank processes, distinguish mount capacity and pressure from device activity, and see interface traffic. Local collection is read-only and bounded. Existing configured host summaries remain usable. Local diagnostics are never sent over the mesh.

**Exit.** Independently reproduce a local symptom through the executable in 80×24 and 132×42 PTYs. Identify a recognizable PID and the metric that ranked it, an active CPU core, the affected block device or interface, and which pressure or capacity observation can support the diagnosis. Verify baseline/reset, restricted and unavailable fields, bounded process scanning, key response and cleanup. A host-only process placeholder, a fabricated zero, and a mislabeled device/capacity measure must each fail the checks.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P12-S01 | [#167](https://github.com/ndx-au/ndu/issues/167) | Collect bounded local diagnostic observations | P05-S04 |
| P12-S02 | [#168](https://github.com/ndx-au/ndu/issues/168) | Open diagnostics by default for the local host | P12-S01 P10-S03 |
| P12-S03 | [#169](https://github.com/ndx-au/ndu/issues/169) | Independently verify the local diagnostics gate | P12-S01 P12-S02 |

## P13 · Observe recent changes in any pane size

**Entry.** P12 diagnostics. Reuse the checked-in Stitch language and fleet reference. Obtain a focused structural diagnostics export through the shared Stitch workflow if the existing handoff lacks enough detail for the diagnostics layout.

**Outcome.** Add bounded in-memory five-minute trends and adaptive local diagnostics. The first frame and later gaps explain warming, restricted and unavailable states. Mode-aware hints and in-app help expose only actions that can work, preserve the selected host or diagnostics section across resize, and explain how to return from host detail.

**Exit.** Replay a controlled rise, hold and fall at 80×24 and 132×42 with visible units, direction and window. Cross the five-minute expiry boundary and prove missing samples stay gaps. At 40×12 and 32×16, use keys to access every diagnostic section and recover after resizing. In a simulated two-host slideshow, Space pauses rotation while sampling continues and resumes on a second press. Reject a frozen trend, a gap converted to zero, and an advertised no-op.

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P13-S01 | [#174](https://github.com/ndx-au/ndu/issues/174) | Qualify local diagnostic trends and five-minute history | P12-S03 |
| P13-S02 | [#175](https://github.com/ndx-au/ndu/issues/175) | Qualify adaptive diagnostics and mode-aware navigation | P12-S03 |
| P13-S03 | [#176](https://github.com/ndx-au/ndu/issues/176) | Independently verify the adaptive diagnostics and trends gate | P13-S01 P13-S02 |

## P14 · Default to mesh and show the live fleet

**Entry.** P11-S03 observer integration, P12 diagnostic startup and the owning NDU transport/provider evidence for live peer delivery. Develop against isolated daemon fixtures while physical peer evidence is pending.

**Outcome.** Bare launch observes the sanctioned user-scoped mesh automatically and switches from local diagnostics to a compact fleet grid on fresh remote telemetry. Keep local diagnostics usable while there are no live peers or meshd is unavailable. Supply `--standalone` for a local-only launch with no daemon contact, discovery, lease or network traffic. Preserve explicit profile behavior and the explicit `--mesh` entry point.

**Exit.** In an isolated runtime prove local fallback, first live peer, duplicates, stale/expiry, reconnect, explicit view selection and quit. Check with approved live hosts that the grid reflects actual nonempty remote samples. Empty discovery and local IPC success alone cannot qualify physical delivery. Reject unintended peer scope, a grid based on discovered names alone, and daemon contact under `--standalone`.

The isolated fixture slice can proceed now. Live qualification depends on the [NDU Ops Mon provider integration](https://github.com/ndx-au/ndu/issues/170) and [independent packaged provider qualification](https://github.com/ndx-au/ndu/issues/173).

| Slice | Issue | Outcome | Depends on |
| --- | --- | --- | --- |
| P14-S01 | [#177](https://github.com/ndx-au/ndu/issues/177) | Qualify automatic fleet switching and standalone in isolated fixtures | P11-S03 P12-S03 |
| P14-S02 | [#178](https://github.com/ndx-au/ndu/issues/178) | Independently qualify automatic fleet monitoring on approved live hosts | P14-S01 |

## P15 · Qualify the first-use diagnostic and fleet journeys

**Entry.** P12–P14 independently verified; applicable package and external transport evidence available from its owners.

**Outcome.** Verify the installed candidate using fresh evaluator tasks from the first-use trials. Update operator guidance to cover launch modes, diagnostic attribution, missing data and terminal navigation. Repeat the existing R5 dashboard workload and measure local diagnostic collection overhead separately.

**Exit.** Independently reproduce first local launch, PID/device attribution and trend interpretation, live fleet arrival, fallback, standalone isolation and terminal restoration. Record normal and known-bad controls with exact revision, dimensions, commands and outputs. Report simulated, live and physical client results separately and keep any unresolved external qualification visible.
