# Ops Man product requirements

Revision 1.0 · 15 December 2026 · [Delivery roadmap](ROADMAP.md)

## R1 · Operator and agent outcomes

Ops Man is an operations manager for the software factory floor. A developer connected over SSH needs to decide whether a slow job is waiting on resources, a service or something the available evidence cannot explain. A coding agent needs the same facts without parsing a screen. A maintainer investigating a reset needs to distinguish recovered evidence from observations made after restart.

The first release targets one headless Linux host. Ship a single Rust executable named `ops-man` with a Ratatui interface and a noninteractive CLI. Run as the invoking user without a resident Ops Man daemon, GUI, root requirement, external telemetry or mandatory network access. Providers are independently installed. Running inside an existing SSH session is sufficient for the first release.

## R2 · Authority and compatibility

One application layer serves the CLI and TUI. Each adapter advertises supported reads and actions, source version when known, target identity and limitations. Test real outputs at recorded revisions before claiming support. Initial discovery candidates follow.

| Provider | Read paths to verify | Authority |
| --- | --- | --- |
| Resource Cop | `rcop status --json`, `rcop incidents --json`, documented read-only budget, workload and lease queries | Pressure classification, containment, resource estimates and admission |
| Sleepi | `sleepi status` JSON and documented local operator API | Service identity, activity, readiness, shutdown eligibility, wake and cancellation |

Prefer documented machine interfaces. Never scrape rendered text, run setup as discovery, open an application URL, invoke a probe that counts as activity, or run a bare daemon command. Verify passive behavior including first-run configuration writes. Invoke executables with explicit arguments, bounded output and deadlines. Isolate failures per provider. If an interface is missing, show the gap and record an upstream request. Do not edit sibling repositories or infer support from their presence on disk.

Store source, host, stable entity ID, observation time, collection time, freshness and units with each reading where available. Distinguish unavailable, unsupported, stale, denied, malformed and timed-out data from zero or empty results. A fresh collection cannot make an old observation fresh. Expose partial responses even when one provider fails. Use explicit timeouts and backoff with at most one refresh in flight per provider and host. Never double-count parent and child memory or claim savings from an unmeasured counterfactual.

## R3 · CLI contract

Every operational view and action has a noninteractive equivalent. Navigation, focus and display preferences stay local to the interface. Required read commands are `status`, `resources`, `workloads`, `services`, `events` and `doctor`. Provide entity selection by stable ID, capability discovery, help and version output. A diagnostic must work even with neither provider installed.

- With `--json`, write exactly one versioned JSON object to stdout, including on handled errors. Include schema version, command, host, collection timestamp, overall outcome, per-source state, data and structured errors. Keep human diagnostics on stderr. Publish example responses and a machine-checkable schema. Readers tolerate additive fields and reject unsupported major versions explicitly.
- Freeze exit codes at P00. Use 0 for success, 2 for invalid invocation, 3 for partial data, 4 for no usable source and 5 for a refused, failed or indeterminate action. Distinguish the latter outcomes in the payload. A successful diagnostic can describe unavailable sources. No command may silently enter an interactive session when run through a pipe.
- Use stable ordering for equal inputs. Support deterministic replay of explicitly selected synthetic fixtures. Clearly label replay, disable all writes and never silently replace missing live data with demo values.

## R4 · Terminal interaction contract

The interface must help operators answer a question within a few keystrokes. Start on Overview with target, mode, last refresh and provider health visible. Preserve entity selection by identity through sorting and refresh. If an entity disappears, explain the loss and clear pending actions.

| View | Required information and interactions |
| --- | --- |
| Overview | Pressure, capacity, build availability, service counts by state and recent changes. Jump to a contributing workload or service. Separate host pressure from provider health. |
| Resources | Available and total memory, swap, CPU, storage by filesystem, pressure windows, governor level, limits and reported budget reasons. Show bytes in IEC units and label rates and windows. |
| Services | Filter by ID and state. Inspect sleep reason, last activity, minimum awake interval, readiness, group membership and pending admission when supported. Show permitted actions and why others are unavailable. |
| Workloads | Inspect reported groups, resource usage, build slots, lease owner and deferral reason. Preserve source grouping and indicate missing attribution. |
| Events | Filter by time, source and entity. Drill into a timeline entry with provenance, age and related evidence. Expose discontinuities and uncertain ordering. |
| Diagnostics | Show capabilities, adapter versions, effective read-only mode, last successful sample, errors and recovery hints. Keep sensitive settings out of the display. |

Use numbered view shortcuts, Tab to move focus, arrows to navigate, Enter to inspect, / to filter, Esc to back out, ? for contextual help and q to quit outside text entry. No mouse or function key dependency. Confirmations never inherit a previous selection. Handle loading, no matches, partial success, failure and recovery without hiding the last good timestamp. Support 80×24 and 120×40, resizing, plain ASCII and no-color terminals. Below minimum size provide a readable resize message and quit key. Indicate severity and focus without relying on color. Restore the terminal on normal exit, interruption and handled error.

Use this section as the functional brief for Stitch at the design phase. Reuse sufficient exports and the original DESIGN.md. Adapt the design to terminal cells and keyboard behavior locally. Use fictional datasets for all design work. Validate the running TUI in a pseudo-terminal.

## R5 · Explicit service operations

Default to read-only. Require an explicit controls opt-in and a fresh, capable local target. Support only Sleepi wake and cancellation of a pending capacity wait in the first control release. Use documented Sleepi operations. Sleepi owns admission and recovery. Never acquire a second lease in Ops Man.

Preview the verb, host, service ID, current state and consequence. Require explicit confirmation in the TUI or an explicit confirmation flag with a target in the CLI. Revalidate identity and eligibility immediately before dispatch. Reject stale, changed, vanished or ambiguous targets. Canceling a wait must never stop a running service. Distinguish accepted, queued, starting, ready, rejected, failed and unknown outcomes as supported. On timeout after dispatch, refresh status without repeating the action. Prevent duplicate submissions. Show the last result and time without recording sensitive arguments.

## R6 · Incident review

Merge provider records and bounded in-session observations. Preserve original time, source, boot ID and event ID when available. Deduplicate only with defensible identity. Mark local observations separately. Persist no raw telemetry by default. Support explicit, bounded, redacted export and offline replay without live calls. Label gaps, clock skew and resets. Link by shared IDs when available and label time-only matches as coincident. Never infer that a particular process caused a stall solely from overlap.

## R7 · Operating limits and qualification

Initial acceptance budgets apply to an optimized Linux build with two local fixture providers, 100 services, 100 workloads and 1,000 events. Record hardware, terminal dimensions, backend versions and sampling method. Report provider process cost separately and combined with the console.

- At a five-second refresh interval over ten minutes, average console CPU must stay below 2% of one core and peak RSS below 64 MiB. Bound history and output buffers. Verify no accumulating child processes or descriptors.
- Render the first usable frame within one second with a stalled provider. Keep p95 key-to-frame latency below 100 ms over 100 inputs. Default local collection deadline is two seconds per provider, with concurrent collection. A hung source must not delay a healthy result.
- Test fresh install, upgrade and removal with no provider configuration changes. Sanitize terminal control sequences in provider data and redact sensitive values in output, exports and evidence. Require zero application starts, wake requests or lease mutations during passive use.

## R8 · Scope boundaries and expansion

Exclude direct container control, process termination, filesystem cleanup, service policy editing, automatic remediation, a web dashboard and a plugin marketplace. Retain both upstream TUIs, especially the emergency interface. Additional providers require a demonstrated operator need and independent read contracts.

After local qualification, allow optional read-only collection from explicitly configured SSH targets using an installed remote Ops Man CLI and existing SSH configuration. No host discovery, remote installation, credential management or remote writes. Scope identity by host. Keep local operation independent of remote availability. Qualify remote support separately.

## NDU suite extension · approved scope

This extension applies to P08 onward. Preserve the original standalone behavior and constraints for all earlier phases. The optional mesh is an explicit extension to the original local and configured-target scope. No listener, announcement or network discovery by default. Only a user request can enable sharing. NDU owns the single user-scoped meshd, release installer, branding and versioned contracts. This product owns its local interface. Never add network control paths, disclose raw operational data or require a sibling checkout. Use versioned synthetic fixtures until live compatibility is verified.

Support agent-first CLI operation and stable JSON. Give concise usage, one valid example and https://github.com/ndx-au/ops-man/wiki on unusable human invocations. Preserve meaningful bare defaults and keep diagnostics out of machine output. Use NDU visual assets with ASCII and narrow-terminal fallbacks. Neon owns the wiki. Verify released documentation against the actual binary.

Target a public beta after independent qualification. Review licensing, history, private data, security, anonymous standalone installation, platform coverage, update and rollback before promotion. Preserve existing access settings until an explicit publication decision.

## NDU suite M7 · First-use investigation and automatic fleet console

The console explains absent providers and shows the path from a clean local install to a demo and an incident investigation. At 80×24, an installed fresh console explains each unavailable provider, preserves configured unreachable services, and gives runnable next commands. Export and read back the demo using event ID and entity filters. Replay identifies its events-only scope and keeps uncertain ordering visible.

Normal interactive entry opens the same fleet model as Ops Mon, including a useful local view during missing peers, startup and disconnect. `--standalone` gives an explicit offline local route. At 80×24, common navigation and status vocabulary distinguish discovery, reporting, staleness and absent providers. Verify broker lifecycle and action isolation. Retain offline, demo, replay and configured SSH behavior.

Automatic local broker integration applies to normal suite operation. Remain passive when reading local or offline observations, honor explicit standalone mode, and require consent before sharing read-only telemetry beyond the device.
