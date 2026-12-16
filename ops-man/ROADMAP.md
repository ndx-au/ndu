# Ops Man roadmap

**Resume M7.** Complete P16 and P17 using the [viewer acceptance results](../docs/ux/viewer-acceptance.md) and [broker ownership trial](../docs/ux/viewer-ownership.md). Distinguish discovery from fresh data and verify read-only fleet isolation, pressure severity and recovery across constrained links. Retain the [historical executable comparison](full-auto-exit.md) gates for #98 and #99.

Plan 1.2 · 15 December 2026 · [Authoritative PRD](PRD.md) · [Delivery workflow](AGENTS.md)

Start with P00. The first usable release answers operational questions without changing either provider. Each later release adds a separately verifiable capability.

## Milestones

| ID | Operator outcome | Phases and release gate |
| --- | --- | --- |
| M0 | Inspect one host over SSH or JSON | P00–P03. Installed CLI and TUI agree with both providers, each alone and neither. Passive use has zero observable side effects. |
| M1 | Wake a service or cancel its pending wait | P04 after M0. Only the confirmed target receives one eligible operation. |
| M2 | Review a stall and qualify local distribution | P05 after M0, P06 after P04–P05. Replay works offline and the packaged console passes the PRD budgets. |
| M3 | Inspect explicitly named hosts | P07 after M2. Optional read-only SSH qualification on two isolated hosts. Local releases remain independent. |

## Execution and evidence

At phase entry, search open and closed issues, then compose stable Pnn-Snn workslices using the [template](.github/ISSUE_TEMPLATE/workslice.md). Add live links and dependencies under the phase. Create ROADMAP.state.json with the first real mappings. Each phase ends with independent verification at a recorded revision. Keep existing IDs and evidence when replanning.

Run `python3 scripts/refresh_state.py` from a checkout with authenticated GitHub CLI access. Link each issue once as `[Pnn-Snn](issue-url)` in the phase table and put the independent review last. Include the tested commit SHA in evidence comments and record `PHASE_CLEAN` in the final passing review comment. Check the linked evidence before accepting a snapshot.

Use synthetic providers and disposable services by default. Capture sanitized results from pinned released or development builds separately. Record provider revision, fixture version, exact commands, environment, measured values, known-bad failures and linked evidence. A fixture pass cannot qualify a live integration. Put missing access or upstream contracts on explicit external slices. Advance every independent branch while they remain open. Do not exercise controls on a production service.

## P00 · Establish the command and provider contracts

**M0 entry.** Start from this repository and PRD R1–R3. Requires no running providers.

Compose in dependency order.

1. Bootstrap the Rust binary, reproducible lockfile, help, version, noninteractive behavior and automated formatting, lint and test checks. Keep the manual runner check available.
2. Define adapter capabilities, typed observations, stable identity, error taxonomy, schema v1 and exit codes. Publish sample payloads and a compatibility matrix that distinguishes observed upstream support from proposals.
3. Build deterministic fixture providers with invocation logs and a controllable clock. Cover independent failure, delayed output, invalid data, oversized responses, clock skew and additive fields. Add a replay mode with no live fallback.
4. Verify the built CLI from a clean directory. Pipe JSON to a schema validator and separately capture stderr and exit status. Simulate no providers and a broken major version.

**Exit.** A new contributor can build and reproduce the matrix from documented commands without a provider checkout. Repeated frozen inputs agree. A deliberately mixed stdout stream, silent demo fallback and an unbounded fixture response each fail the appropriate check.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P00-S01](https://github.com/ndx-au/ops-man/issues/2) | Bootstrap the Rust CLI and checks | None |
| [P00-S02](https://github.com/ndx-au/ops-man/issues/3) | Publish the v1 contracts and compatibility matrix | P00-S01 |
| [P00-S03](https://github.com/ndx-au/ops-man/issues/4) | Simulate independent providers and deterministic replay | P00-S01, P00-S02 |
| [P00-S04](https://github.com/ndx-au/ops-man/issues/5) | Automate clean-directory CLI acceptance | P00-S01, P00-S02, P00-S03 |
| [P00-S05](https://github.com/ndx-au/ops-man/issues/6) | Independently verify P00 exit gates | P00-S01, P00-S02, P00-S03, P00-S04 |

## P01 · Read Resource Cop and Sleepi independently

**M0 entry.** P00 adapter and fixture contracts. Implement the two adapters in parallel if useful. Covers R2, R3 and R7.

- Verify Resource Cop status, resource and workload availability against actual structured output. Document every unavailable field. Confirm any budget query is passive before enabling it.
- Verify Sleepi status with awake, asleep, waiting, failed and unreachable services. Distinguish no configured services from an inaccessible operator endpoint. Confirm listing never contacts a sleeping application.
- Assemble status, resources, workloads, services and doctor commands. Apply deadlines, bounded capture, backoff and per-source freshness. Record exact support for supported upstream revisions and gaps.

**Exit.** Exercise both, either alone and neither through the executable. Interrupt one provider mid-refresh, recover it and prove the healthy source stays available. Verify exit codes, explicit gaps and no orphan children. Compare fixture call logs and real disposable service counters before and after 100 reads. A provider that wakes on status and a parser that converts missing values to zero must fail. Track real-provider checks independently of the fixture suite.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P01-S01](https://github.com/ndx-au/ops-man/issues/11) | Read Resource Cop observations safely | P00-S02, P00-S03 |
| [P01-S02](https://github.com/ndx-au/ops-man/issues/12) | Read Sleepi service snapshots independently | P00-S02, P00-S03 |
| [P01-S03](https://github.com/ndx-au/ops-man/issues/13) | Collect bounded snapshots and verify CLI recovery | P01-S01, P01-S02 |
| [P01-S04](https://github.com/ndx-au/ops-man/issues/14) | Qualify pinned Resource Cop on a disposable host | P01-S01, P01-S03 |
| [P01-S05](https://github.com/ndx-au/ops-man/issues/15) | Qualify pinned Sleepi on disposable services | P01-S02, P01-S03 |
| [P01-S06](https://github.com/ndx-au/ops-man/issues/16) | Independently verify P01 provider isolation and passivity | P01-S01, P01-S02, P01-S03, P01-S04, P01-S05 |

## P02 · Establish terminal navigation and visual language

**M0 entry.** P00 fixtures and PRD R4. Independent of live P01 adapters.

- Review the functional contract with the Stitch skill. Reuse existing design assets if sufficient. Otherwise obtain an overview and a service detail state with fictional data, the original DESIGN.md and provenance. Document terminal-specific adaptations separately. Keep visual polish local.
- Build the Ratatui shell, view navigation, focus, filtering, help and responsive layout against the shared application model. Include a partial outage and a pending service. Keep controls disabled.
- Exercise keyboard-only tasks through a pseudo-terminal. Include Unicode width, terminal control characters in labels, ASCII mode, no color, narrow resize and interrupted exit.

**Exit.** At 80×24 and 120×40, an operator can find a waiting service, read its reason and return to the same selection after a refresh. Verify the below-minimum fallback and restored terminal settings. A row reorder that moves selection to another ID fails. Record real terminal captures separately from design references.

Design can proceed from R4 while P00-S03 fixtures are pending. The shell uses those fixtures independently of P01.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P02-S01](https://github.com/ndx-au/ops-man/issues/7) | Preserve the Stitch handoff and terminal adaptations | PRD R4 |
| [P02-S02](https://github.com/ndx-au/ops-man/issues/8) | Build a keyboard-driven read-only Ratatui console | P02-S01, P00-S03 |
| [P02-S03](https://github.com/ndx-au/ops-man/issues/9) | Exercise keyboard journeys and terminal recovery through a PTY | P02-S02 |
| [P02-S04](https://github.com/ndx-au/ops-man/issues/10) | Independently verify P02 terminal exit gates | P02-S01, P02-S02, P02-S03 |

## P03 · Ship the read-only floor console

**M0 entry.** P01 data paths and P02 shell. Integrate against fixtures while external qualification is pending. Covers R1–R4 and R7.

- Bind all six views to real adapters. Start Events with current-session observations. Include timestamps, source health and links from overview to detail. Implement the events CLI and document read-only installation, SSH operation and limitations.
- Run the same scenarios through JSON and the TUI. Compare identity, units, missing values and reasons. Exercise a frozen provider while navigating, disconnect and reconnect, and inspect a system with no providers.

**Exit.** On an isolated Linux host over SSH, verify the four provider combinations and R7 responsiveness, memory, CPU and passivity gates. Demonstrate that a blocked render loop and a wake on refresh fail. Publish the measured compatibility matrix before declaring M0 ready.

Local fixture integration and measurement can proceed while pinned provider and SSH qualifications remain open. P03-S07 owns the external SSH gate.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P03-S01](https://github.com/ndx-au/ops-man/issues/17) | Expose bounded session observations through Events and JSON | P00-S03 |
| [P03-S02](https://github.com/ndx-au/ops-man/issues/18) | Connect all six terminal views to progressive collection | P01-S03, P02-S02, P03-S01 |
| [P03-S03](https://github.com/ndx-au/ops-man/issues/19) | Verify CLI and terminal parity across provider combinations | P03-S02, P02-S03 |
| [P03-S04](https://github.com/ndx-au/ops-man/issues/20) | Build a repeatable Linux console measurement harness | P00-S03 |
| [P03-S05](https://github.com/ndx-au/ops-man/issues/21) | Document read-only installation and measured compatibility | P03-S02 |
| [P03-S06](https://github.com/ndx-au/ops-man/issues/22) | Measure the optimized console against the full R7 workload | P03-S02, P03-S04 |
| [P03-S07](https://github.com/ndx-au/ops-man/issues/23) | Qualify installed read-only operation over isolated SSH | P01-S04, P01-S05, P03-S03, P03-S05, P03-S06 |
| [P03-S08](https://github.com/ndx-au/ops-man/issues/24) | Independently verify M0 read-only console gates | P01-S06, P02-S04, P03-S01, P03-S02, P03-S03, P03-S04, P03-S05, P03-S06, P03-S07 |

## P04 · Delegate explicit service actions

**M1 entry.** P03 local model and P01 Sleepi capability checks. R5 governs all writes.

- Implement shared preview, confirmation, revalidation and dispatch for wake and cancellation of a pending wait. Add CLI and TUI parity. Document outcomes and recovery when an acknowledgement is lost.
- Exercise a disposable provider with capacity available, waiting, denied and lost after dispatch. Verify Sleepi alone owns any Resource Cop lease. Cover rapid repeat input, selection changes and service removal.

**Exit.** Default mode, replay, stale state, unsupported capabilities, changed targets and canceled confirmation produce zero writes. A confirmed request reaches exactly one intended ID once. A lost acknowledgement never triggers automatic resubmission. Demonstrate that canceling a wait cannot stop a running service. Reject a duplicate-dispatch control. Qualify real actions only on a disposable service.

The P03 local model is available while provider cleanup and M0 qualification remain open. Test actions only with disposable providers. Keep real cancellation disabled until Sleepi exposes structured wait eligibility.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P04-S01](https://github.com/ndx-au/ops-man/issues/25) | Preview and revalidate local service operations | P01-S02, P03-S02 |
| [P04-S02](https://github.com/ndx-au/ops-man/issues/26) | Expose confirmed Sleepi actions in the JSON CLI | P04-S01 |
| [P04-S03](https://github.com/ndx-au/ops-man/issues/27) | Confirm actions from the terminal service inspector | P04-S02 |
| [P04-S04](https://github.com/ndx-au/ops-man/issues/28) | Qualify wake on a disposable Sleepi service | P04-S02, P01-S05 |
| [P04-S05](https://github.com/ndx-au/ops-man/issues/29) | Qualify wait cancellation against structured Sleepi eligibility | P04-S02, P01-S05 |
| [P04-S06](https://github.com/ndx-au/ops-man/issues/30) | Independently verify M1 action safety and parity | P03-S08, P04-S01, P04-S02, P04-S03, P04-S04, P04-S05 |

## P05 · Explain a slowdown from available evidence

**M2 entry.** P03 event model, independent of P04. Covers R6.

- Add provider incident history where supported, explicit provenance, bounded timeline queries, export and offline replay. Test missing clocks, duplicate records, cross-boot gaps and unrelated simultaneous activity.
- Build a synthetic incident with resource contention, a deferred wake, a restart and a later recovery. Provide a second trace where the events merely coincide.

**Exit.** CLI and TUI agree on event identity, ordering uncertainty and gaps. Replay with providers removed makes zero live calls. Verify bounded capture, redaction and a rejected incompatible export. A control that merges distinct boots or asserts causation from timestamps fails.

P03 session events support offline incident work while M0 external qualification remains open under P01-S04 and P03-S07.

| Workslice | Outcome | Requires |
| --- | --- | --- |
| [P05-S01](https://github.com/ndx-au/ops-man/issues/31) | Correlate bounded provider history and session evidence | P03-S01 |
| [P05-S02](https://github.com/ndx-au/ops-man/issues/32) | Reproduce a deferred wake and an unrelated coincidence | P05-S01 |
| [P05-S03](https://github.com/ndx-au/ops-man/issues/33) | Export a bounded redacted incident and replay it offline | P05-S01 |
| [P05-S04](https://github.com/ndx-au/ops-man/issues/34) | Inspect matching incident timelines through JSON and the terminal | P03-S02, P05-S02, P05-S03 |
| [P05-S05](https://github.com/ndx-au/ops-man/issues/35) | Independently verify incident replay and evidence integrity | P05-S01, P05-S02, P05-S03, P05-S04 |

## P06 · Qualify and distribute the local release

**M2 entry.** P04 and P05 for release sign-off. Packaging work can begin after P03. Covers R1–R7.

- Produce an optimized Linux artifact with checksums, documented prerequisites, upgrade and removal instructions, supported versions and a troubleshooting guide. Verify a clean host without development tools or sibling checkouts.
- Repeat R7 against the packaged artifact with both fixture and pinned provider results labeled. Compare process counts, descriptor counts and host overhead before and after. Include a stalled provider and a deliberately slow renderer.

**Exit.** Independent review reproduces every numerical budget and the slow-renderer failure. Verify upgrade preserves preferences and removal leaves provider files and service state unchanged. Record remaining compatibility limits and the release decision.

The installed P03 console supports candidate packaging. Measure fixtures separately from pinned providers. M0 SSH, M1 controls and M2 replay gates remain prerequisites for release.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P06-S01](https://github.com/ndx-au/ops-man/issues/36) | Package the optimized Linux executable and checksums | P03-S05 |
| [P06-S02](https://github.com/ndx-au/ops-man/issues/37) | Verify fresh install, upgrade and removal without development tools | P06-S01 |
| [P06-S03](https://github.com/ndx-au/ops-man/issues/38) | Measure R7 on the packaged binary with two fixture providers | P06-S01, P03-S04 |
| [P06-S04](https://github.com/ndx-au/ops-man/issues/39) | Qualify packaged passive operation with pinned providers | P06-S01, P01-S04, P01-S05 |
| [P06-S05](https://github.com/ndx-au/ops-man/issues/40) | Publish supported versions and operator troubleshooting | P06-S01, P03-S05 |
| [P06-S06](https://github.com/ndx-au/ops-man/issues/41) | Independently verify the M2 package and release decision | P06-S01, P06-S02, P06-S03, P06-S04, P06-S05, P03-S08, P04-S06, P05-S05 |

## P07 · Add optional read-only SSH targets

**M3 entry.** P06 versioned local binary and R8. Qualify separately from M2.

- Use explicit aliases and the remote JSON interface. Keep target identity in every selection, filter, event and error. Handle version skew, a slow host and loss of access independently. Reject all remote actions.
- Run two isolated targets with identical service IDs and different states. Exercise a disconnect and recovery while navigating the other target. Label clock uncertainty and prevent cross-host joins.

**Exit.** A remote outage leaves local inspection responsive. Invocations show zero remote writes or discovery attempts. A deliberately unscoped identity collision must fail. Require two-host evidence for M3 only.

The v1 executable permits isolated development while M2 qualification remains pending. Simulated transports cannot clear the two-target gate.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P07-S01](https://github.com/ndx-au/ops-man/issues/42) | Collect versioned reports from explicit SSH aliases | P00-S02 |
| [P07-S02](https://github.com/ndx-au/ops-man/issues/43) | Keep target identities and failure states independent | P07-S01, P03-S01 |
| [P07-S03](https://github.com/ndx-au/ops-man/issues/44) | Navigate local and remote targets through the terminal | P07-S02, P03-S02 |
| [P07-S04](https://github.com/ndx-au/ops-man/issues/45) | Qualify two isolated read-only SSH targets | P07-S03, P06-S01 |
| [P07-S05](https://github.com/ndx-au/ops-man/issues/46) | Independently verify M3 target isolation | P07-S01, P07-S02, P07-S03, P07-S04 |


## M4 · NDU integration and public beta

P08–P10 · [Product requirements](PRD.md). Start at P08. At phase entry, search live issues and compose the phase’s Pnn-Snn mappings with dependencies, observable acceptance and independent verification. Keep earlier external gates open. Continue independent work when a trial or sibling blocks integration. Use pinned fixtures first, then record live versions, negative controls, platform limits and operator evidence separately. No visibility changes, production deployment, trial restarts or live workload actions during development.

NDU owns release assembly, shared assets and meshd. Start with ndx-au/ndu revision 09d0941, protocol/README.md and protocol/examples/summary.json, or equivalent local fixtures. Follow the versioned NDU P02 contract once published. Standalone builds and tests must work without private dependencies. Mesh summaries are untrusted and read-only. Support approved LAN and tailnet interfaces only, no app login, no wildcard exposure, no raw provider data and no remote control. Gate public beta on the PRD review and all applicable acceptance evidence.

## P08 · Provider contract convergence

**M4 entry.** Start with simulated providers. Live verification depends on Resource Cop P13 and Sleepi P13.

**Outcome.** Consume passive snapshots and structured cancellation eligibility. Retain unavailable states for older providers. Recheck identity and generation before delegating confirmed local actions. Record journal truncation separately from full fixture coverage.

**Exit gates.** Run each provider alone, both, neither and incompatible versions. Prove passive reads cause no mutation and stale waits never receive actions. Revisit P01, P03, P04 and P06 ledgers with real pinned binaries before closing any gap.

Synthetic snapshots, eligibility, unavailable states, generation checks and truncation markers can proceed from fixtures. Live proof stays blocked on Resource Cop P13, which is not mapped to issues yet, and on Sleepi P13 ([status](https://github.com/ndx-au/sleepi/issues/68), [revalidation](https://github.com/ndx-au/sleepi/issues/71), [examples](https://github.com/ndx-au/sleepi/issues/72), [review](https://github.com/ndx-au/sleepi/issues/73)). Leave #14, #16, #23, #24, #29, #30, #39 and #41 unchanged. Pin ndx-au/ndu `09d0941` for the suite boundary only. Its mesh summary is not a provider snapshot.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P08-S01](https://github.com/ndx-au/ops-man/issues/48) | Consume passive Resource Cop snapshots | P00-S02, P01-S01 |
| [P08-S02](https://github.com/ndx-au/ops-man/issues/49) | Consume structured Sleepi cancellation eligibility | P01-S02, P04-S01 |
| [P08-S03](https://github.com/ndx-au/ops-man/issues/50) | Retain unavailable states for older and incompatible providers | P08-S01, P08-S02 |
| [P08-S04](https://github.com/ndx-au/ops-man/issues/51) | Recheck identity and generation before confirmed local actions | P08-S02, P04-S02 |
| [P08-S05](https://github.com/ndx-au/ops-man/issues/52) | Record journal truncation separately from full fixture coverage | P08-S01 |
| [P08-S06](https://github.com/ndx-au/ops-man/issues/53) | Prove passive fixture reads do not mutate across provider combinations | P08-S03, P08-S04, P08-S05 |
| [P08-S07](https://github.com/ndx-au/ops-man/issues/54) | Revisit P01, P03, P04 and P06 ledgers with pinned provider binaries | P08-S06, Resource Cop P13, Sleepi P13 |
| [P08-S08](https://github.com/ndx-au/ops-man/issues/55) | Independently verify P08 provider contract convergence | P08-S01, P08-S02, P08-S03, P08-S04, P08-S05, P08-S06, P08-S07 |

## P09 · Read-only mesh floor view

**M4 entry.** Independent of P08 for fixture work. Pin NDU P02 and use P03 for real streams.

**Outcome.** Add ops-man --mesh, CLI JSON parity and a fleet overview for pressure, availability and telemetry freshness. Acquire local meshd subscriptions. Keep SSH, replay, local and mesh identities distinct.

**Exit gates.** Test duplicate labels, outages, malformed or stale summaries and changing focus. No selected mesh target can route to a local action, provider command, SSH or replay mutation. Keep confirmed controls for eligible local targets only.

Fixture work can proceed from `ndx-au/ndu` `09d0941` (`protocol/README.md`, `protocol/examples/summary.json`) without a sibling checkout. P14 verifies live local Unix IPC with the pinned NDU daemon. P09-S05 still requires an approved LAN or tailnet trial against live peers.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P09-S01](https://github.com/ndx-au/ops-man/issues/56) | Parse and validate versioned NDU mesh summaries | P00-S02, P00-S03 |
| [P09-S02](https://github.com/ndx-au/ops-man/issues/57) | Acquire bounded read-only local meshd subscriptions | P09-S01, P01-S03 |
| [P09-S03](https://github.com/ndx-au/ops-man/issues/58) | Expose ops-man --mesh CLI JSON parity and fleet overview | P09-S02, P03-S02, P03-S03 |
| [P09-S04](https://github.com/ndx-au/ops-man/issues/59) | Enforce mesh identity isolation and negative controls | P09-S03, P04-S02, P07-S02 |
| [P09-S05](https://github.com/ndx-au/ndu/issues/91) | Qualify read-only mesh view against live NDU meshd streams | P09-S04, NDU P02, NDU P03 |
| [P09-S06](https://github.com/ndx-au/ndu/issues/92) | Independently verify P09 read-only mesh floor view | P09-S01, P09-S02, P09-S03, P09-S04, P09-S05 |

## P10 · Consistent console and public beta

**M4 entry.** Help can start now. Exit requires P08–P09 and existing live qualification.

**Outcome.** Update usage, offline demo, wiki pointers, branding and provider matrix. Direct installer work to NDU. Keep standalone installation and existing release artifacts available.

**Exit gates.** Test machine contracts, supported terminal sizes, legacy provider fallbacks and real fleet inspection. Repeat pinned load tests and independent review. Require public-history and license approval before visibility changes.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P10-S01](https://github.com/ndx-au/ops-man/issues/62) | Align CLI usage, bare defaults, wiki pointers and JSON stderr isolation | None |
| [P10-S02](https://github.com/ndx-au/ops-man/issues/63) | Update offline demo, wiki pointers, NDU branding, installer docs and provider matrix | P10-S01 |
| [P10-S03](https://github.com/ndx-au/ops-man/issues/64) | Verify machine contracts, terminal sizes, branding fallbacks and legacy provider fallbacks | P10-S01, P10-S02, P08-S06, P09-S04 |
| [P10-S04](https://github.com/ndx-au/ndu/issues/94) | Qualify real fleet inspection, repeated pinned load tests and public-beta sign-off | P10-S03, P08-S08, P09-S06, P03-S08, P04-S06, P06-S06 |
| [P10-S05](https://github.com/ndx-au/ndu/issues/95) | Independently verify P10 console consistency and public-beta readiness | P10-S01, P10-S02, P10-S03, P10-S04 |

## M5 · Reliable telemetry on constrained links

Use the [NDU contract](https://github.com/ndx-au/ndu/tree/main/protocol) and [P07–P08 fleet tests](https://github.com/ndx-au/ndu/blob/main/ROADMAP.md). Pin a revision for reproducible checks. Keep mesh off by default. At phase entry, reconcile existing issues before mapping new slices. Run independent fixture checks while live dependencies are pending. Record sanitized evidence and exact revisions separately for simulations and real hosts. Preserve existing trial, release and human visibility gates.

## P11 · Pinned provider qualification

**M5 entry.** Resume [#54](https://github.com/ndx-au/ops-man/issues/54) and #55 using Resource Cop P13 and Sleepi P13. Reuse existing gates for all overlapping work.

**Outcome.** Build a repeatable provider matrix using pinned releases or signed source revisions. Record capability support, absent providers, version mismatches and permission failures. Revisit earlier live checks individually.

**Exit gates.** Compare before and after lease, journal and service state during passive reads. Require no mutations. Demonstrate cancellation remains unavailable without explicit eligibility. Preserve separate approvals for action tests. Record which earlier issues have sufficient evidence.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P11-S01](https://github.com/ndx-au/ops-man/issues/67) | Build repeatable pinned-provider qualification matrix | P08-S06, Resource Cop P13, Sleepi P13 |
| [P11-S02](https://github.com/ndx-au/ops-man/issues/68) | Prove passive reads cause zero mutations across provider state | P11-S01, P08-S04 |
| [P11-S03](https://github.com/ndx-au/ops-man/issues/69) | Revisit P08-S07 and earlier live ledgers against pinned binaries | P11-S01, P11-S02, P08-S07 |
| [P11-S04](https://github.com/ndx-au/ops-man/issues/70) | Independently verify P11 pinned provider qualification gates | P11-S01, P11-S02, P11-S03, P08-S08 |

## P12 · Connection health on the factory floor

**M5 entry.** Extend P09 with NDU vectors (pinned `ndx-au/ndu` `1a5dc004`). Use #60 and #61 for live daemon evidence and P11 for provider integration.

**Outcome.** Expose transport, last valid age, retries, rate and degraded reason in JSON and compact terminal detail. Keep network health independent of resource pressure. Preserve keyboard navigation and local inspection during disconnects.

**Exit gates.** Inject high pressure on a healthy link and normal pressure on a failing link. Verify distinct states, unknown values after expiry, no remote controls and no stale recovery on replay. Run both viewers together on Linux and macOS with one sampler per host. For real transport evidence, pin dashboard and provider versions, record the transport, sample age, retries and traffic, and distinguish unsupported providers from an isolated observer on a nondefault socket. Existing SSH-only evidence cannot qualify mesh. Retain #65 and #66 for release review.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P12-S01](https://github.com/ndx-au/ops-man/issues/71) | Expose connection health fields in mesh JSON and compact terminal detail | P09-S01, P09-S03 |
| [P12-S02](https://github.com/ndx-au/ops-man/issues/72) | Preserve navigation during disconnects and enforce expiry, read-only, and replay isolation | P12-S01, P09-S04 |
| [P12-S03](https://github.com/ndx-au/ops-man/issues/73) | Automate P12 connection health verification and known-bad controls | P12-S01, P12-S02 |
| [P12-S04](https://github.com/ndx-au/ndu/issues/96) | Qualify cross-platform dual viewers and live NDU meshd streams on Linux and macOS | P12-S01, P12-S02, P12-S03, P09-S05, P09-S06, P11-S04, NDU P02, NDU P03, macOS hardware |
| [P12-S05](https://github.com/ndx-au/ndu/issues/97) | Independently verify P12 connection health gates | P12-S01, P12-S02, P12-S03, P12-S04 |


## M6 · Dashboard lifecycle reliability

## P13 · Terminal disconnect and bounded shutdown

**M6 entry.** The existing P03-S03 fixture and terminal checks. Independent of live mesh, provider qualification and physical device access.

**Outcome.** Prevent the dashboard from spinning after terminal input disappears. Shut down after PTY owner loss or termination signals and release owned resources. Preserve the normal terminal controls and read-only contract.

**Exit gates.** After terminal hangup, PTY owner exit or SIGTERM, the dashboard exits within two seconds with no owned collectors left. Ordinary quit still restores the terminal and navigation retains its responsiveness budget. An independent reviewer reruns the bounded regression and checks that a known-bad loop or child leak fails.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P13-S01](https://github.com/ndx-au/ops-man/issues/76) | Exit the dashboard on terminal hangup and reap owned workers | P03-S03 |
| [P13-S02](https://github.com/ndx-au/ops-man/issues/77) | Regress abrupt terminal loss, signal delivery and parent teardown | P13-S01 |
| [P13-S03](https://github.com/ndx-au/ops-man/issues/78) | Independently verify terminal lifecycle and cleanup | P13-S01, P13-S02 |

## M7 · Live NDU mesh subscriptions

## P14 · Real meshd viewer integration

**Entry.** P13-S03 and the [NDU observer contract at 27dadee](https://github.com/ndx-au/ndu/blob/27dadee8e108584b5aeca22ed86eb32eb634fcae/src/bin/meshd/local.rs) are available. Live provider and cross-host evidence remains tracked by its owning issues.

**Outcome.** An explicitly enabled Ops Man viewer subscribes to NDU's real observer socket with the read-only `ops-man.inspect` capability. Keep standalone and fixture behavior intact.

**Exit gates.** Run the installed opt-in entry points with a pinned running daemon. Verify handshake and freshness, bounded reconnect, two independent viewers sharing one daemon sampler, viewer cleanup and existing terminal shutdown deadlines. Exercise omitted-handshake and leaked-viewer controls. Record controlled publishers, live providers, local IPC and physical transport evidence separately. Preserve prior external qualification and release gates.

The real Resource Cop producer and Ops Man viewer handoff remains [NDU #82](https://github.com/ndx-au/ndu/issues/82). Continue the approved LAN and mixed-platform work in #60 and #74.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P14-S01](https://github.com/ndx-au/ops-man/issues/80) | Subscribe to the real NDU viewer socket as Ops Man | P13-S03 |
| [P14-S02](https://github.com/ndx-au/ops-man/issues/81) | Qualify Ops Man against a pinned running NDU meshd | P14-S01 |
| [P14-S03](https://github.com/ndx-au/ops-man/issues/82) | Independently verify Ops Man live mesh subscription | P14-S01 P14-S02 |

## M8 · Sleepi native action safety

## P15 · Bind confirmed Sleepi actions to the daemon and wait

**Entry.** P04-S06 has verified the existing local action flow. Use the advertised local schema-1 capability from [Sleepi P24-S01](https://github.com/ndx-au/sleepi/issues/128). Adapter work can start against the documented contract before the native executable is ready. Installed qualification requires a signed Sleepi build with that capability.

**Outcome.** A confirmed local native wake carries the selected daemon instance to Sleepi. A confirmed native cancellation carries that instance and the exact wait identity and generation. Sleepi checks those values with action eligibility under its state lock. Preserve the previously supported frozen Python flow for rows without an advertised binding capability, and make its separate final-check and dispatch limitation explicit.

**Exit gates.** Exercise installed local CLI and TUI action confirmation. Confirm successful native wake and cancellation, frozen Python compatibility, refusal for stale targets and invalid capabilities, and at most one dispatch with no unbound retry on refusal or timeout. Replace the daemon or wait after Ops Man's final preview read but before dispatch, and verify the replacement receives no wake, timer extension, cancellation or ticket mutation. The old unbound dispatch must fail the same check in a disposable fixture. Record pinned versions and independent review. Platform, release and runtime cutover decisions remain governed by their existing gates.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P15-S01](https://github.com/ndx-au/ops-man/issues/83) | Pass the confirmed targets to the native Sleepi daemon | P04-S06 |
| [P15-S02](https://github.com/ndx-au/ndu/issues/98) | Qualify installed native binding against post-check replacement | P15-S01, Sleepi P24-S01 |
| [P15-S03](https://github.com/ndx-au/ndu/issues/99) | Independently verify native binding and frozen Python compatibility | P15-S01, P15-S02 |

## M9 · First-use investigation and automatic fleet console

This milestone implements the product scope of [NDU suite M7](../ROADMAP.md) and follows the [first-use suite trial](../docs/ux/suite-trial.md) and [mesh trial](../docs/ux/mesh-trial.md).

## P16 · Provider readiness and incident investigation

**Entry.** Use the current CLI, TUI diagnostics and replay, plus the first-use suite trial. Coordinate live provider evidence with Resource Cop P20 and Sleepi P25.

**Outcome.** The console explains absent providers and shows the path from a clean local install to a demo and an incident investigation.

**Exit gates.** At 80×24, an installed fresh console explains each unavailable provider, preserves configured unreachable services, and gives runnable next commands. Export and read back the demo using event ID and entity filters. Replay identifies its events-only scope and keeps uncertain ordering visible. Independent verification uses the mapped controls.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P16-S01](https://github.com/ndx-au/ndu/issues/161) | Explain provider readiness in the local console | [map:ops-man P14-S03](https://github.com/ndx-au/ops-man/issues/82) |
| [P16-S02](https://github.com/ndx-au/ndu/issues/162) | Make event filtering and replay scope explicit | None |
| [P16-S03](https://github.com/ndx-au/ndu/issues/163) | Independently qualify first-use readiness and investigation | [map:ops-man P16-S01](https://github.com/ndx-au/ndu/issues/161), [map:ops-man P16-S02](https://github.com/ndx-au/ndu/issues/162) |

## P17 · Common terminal contract and automatic fleet view

**Entry.** Implement against NDU P28 and Ops Mon P12 design. Coordinate live session verification with NDU P29/P30. P15 remains the local action safety gate.

**Outcome.** Normal interactive entry opens the same fleet model as Ops Mon, including a useful local view during missing peers, startup and disconnect. `--standalone` gives an explicit offline local route.

**Exit gates.** At 80×24, common navigation and status vocabulary distinguish discovery, reporting, staleness and absent providers. Verify broker lifecycle and action isolation. Retain offline, demo, replay and configured SSH behavior. Independent verification uses the mapped controls.

| Slice | Outcome | Requires |
| --- | --- | --- |
| [P17-S01](https://github.com/ndx-au/ndu/issues/164) | Adopt the common fleet terminal interaction contract | [map:ops-man P16-S01](https://github.com/ndx-au/ndu/issues/161), [map:ops-man P14-S03](https://github.com/ndx-au/ops-man/issues/82) |
| [P17-S02](https://github.com/ndx-au/ndu/issues/165) | Default to automatic read-only fleet sessions with standalone isolation | [map:ops-man P17-S01](https://github.com/ndx-au/ndu/issues/164), [map:ops-man P15-S03](https://github.com/ndx-au/ndu/issues/99) |
| [P17-S03](https://github.com/ndx-au/ndu/issues/166) | Independently qualify terminal parity and automatic fleet isolation | [map:ops-man P17-S01](https://github.com/ndx-au/ndu/issues/164), [map:ops-man P17-S02](https://github.com/ndx-au/ndu/issues/165), [map:ops-man P16-S03](https://github.com/ndx-au/ndu/issues/163) |
