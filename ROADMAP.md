# NDU roadmap

**Resume M7.** Recheck [provider handoff](docs/ux/rcop-handoff.md) and the [P29 gates](phase-fix-P29.md) for #155, #171 and #173. Continue [physical discovery](docs/ux/physical-lan.md) and [installation](phase-fix-P31.md) independently. Resolve LAN identification and asymmetric delivery. Verify firewall guidance and transport isolation. For P32, require ten consecutive four-participant cycles covering all twelve directions, separate LAN and tailnet evidence, service recovery and verified restoration of temporary settings. Record unsupported paths explicitly. Keep release and website promotion gated by the [run report](full-auto-exit.md).

Plan 1.1 · [Requirements](PRD.md) · [Delivery](AGENTS.md) · [Mesh draft](protocol/README.md)


## M0 · Suite delivery

P00–P06 · [Product requirements](PRD.md). For a fresh installation start at P00. At phase entry, search live issues and compose the phase’s Pnn-Snn mappings with dependencies, observable acceptance and independent verification. Keep earlier external gates open. Continue independent work when a trial or sibling blocks integration. Use pinned fixtures first, then record live versions, negative controls, platform limits and operator evidence separately. No visibility changes, production deployment, trial restarts or live workload actions during development.

## P00 · Installer ownership and release continuity

**M0 entry.** Start from the imported alpha.3 files and signed release assets.

**Outcome.** Verify historical pins and document the four publishers. Separate installer version from tool versions with a manifest reader and rollback to a previously verified manifest. Add the NDU wiki to missing or invalid human invocation diagnostics.

**Exit gates.** Prove a clean install, managed no-op, upgrade, denied member, inaccessible repo, checksum failure, piped consent, interrupted activation, edited units, offline removal and exact file and symlink restoration. No live services touched.

### Workslice mappings

Composed at P00 entry. No earlier P00 issue existed. Pull request #1 is Renovate configuration and is not a slice.

Earliest eligible implementation slice: [P00-S01](https://github.com/ndx-au/ndu/issues/2). [P00-S02](https://github.com/ndx-au/ndu/issues/3) has no dependencies and may proceed under a separate writer. [P00-S09](https://github.com/ndx-au/ndu/issues/10) is the independent phase-exit review. Implementers leave it open.

External qualification, not a required slice and not closable by CI: Neon owns publication and accuracy of the NDU wiki (`docs/neon.md`). P00-S02 only adds the wiki URL to invalid human-invocation diagnostics. Live macOS, WSL 2, production service managers, and website pin promotion are outside this phase.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P00-S01](https://github.com/ndx-au/ndu/issues/2) | Historical alpha.3 pins and the four publishers | None |
| [P00-S02](https://github.com/ndx-au/ndu/issues/3) | NDU wiki URL on missing or invalid human invocations | None |
| [P00-S03](https://github.com/ndx-au/ndu/issues/4) | Manifest reader with installer version separate from tool versions | [P00-S01](https://github.com/ndx-au/ndu/issues/2) |
| [P00-S04](https://github.com/ndx-au/ndu/issues/5) | Clean install, managed no-op, and upgrade. No live services | [P00-S03](https://github.com/ndx-au/ndu/issues/4) |
| [P00-S05](https://github.com/ndx-au/ndu/issues/6) | Denied member, inaccessible repo, and checksum failure | [P00-S03](https://github.com/ndx-au/ndu/issues/4), [P00-S04](https://github.com/ndx-au/ndu/issues/5) |
| [P00-S06](https://github.com/ndx-au/ndu/issues/7) | Rollback to the previously verified manifest | [P00-S03](https://github.com/ndx-au/ndu/issues/4), [P00-S04](https://github.com/ndx-au/ndu/issues/5) |
| [P00-S07](https://github.com/ndx-au/ndu/issues/8) | Piped consent and interrupted activation | [P00-S04](https://github.com/ndx-au/ndu/issues/5), [P00-S06](https://github.com/ndx-au/ndu/issues/7) |
| [P00-S08](https://github.com/ndx-au/ndu/issues/9) | Edited units, offline removal, and exact file and symlink restoration | [P00-S04](https://github.com/ndx-au/ndu/issues/5), [P00-S06](https://github.com/ndx-au/ndu/issues/7) |
| [P00-S09](https://github.com/ndx-au/ndu/issues/10) | Independent phase-exit verification of every P00 gate. Leave open for a reviewer who did not implement the phase | [P00-S01](https://github.com/ndx-au/ndu/issues/2) through [P00-S08](https://github.com/ndx-au/ndu/issues/9) |

## P01 · Development channel and portable packaging

**M0 entry.** P00. Use synthetic release metadata before publication.

**Outcome.** Run development source from authenticated GitHub while private and raw GitHub when public. Make NDU the installer publisher. Package a Rust updater for Linux, macOS and WSL 2 with a small POSIX bootstrap. Preserve Python fallback until parity. Separate the new updater from any Python dependency in Sleepi.

**Exit gates.** Validate signed and pinned manifests, mixed compatible versions, partial uploads, malicious paths, downgrade refusal, missing configuration, silent updates and recovery on each platform. Only an approved release can refresh the website pin through its reviewed pipeline.

### Workslice mappings

Composed at P01 entry. No earlier P01 issue existed.

Earliest eligible implementation slice: [P01-S01](https://github.com/ndx-au/ndu/issues/15). [P01-S05](https://github.com/ndx-au/ndu/issues/20) is the independent phase-exit review. Implementers leave it open.

External qualifications, not required slices and not closable by CI/Linux: live native macOS (Intel and Apple Silicon) runtime and LaunchAgent trials, live WSL 2 runtime and systemd-user trials, and reviewed `ndx.au` website pin promotion through the approved release pipeline. Local Linux + cross-platform packaging/unit/integration slices (P01-S01 through P01-S04) remain independently verifiable.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P01-S01](https://github.com/ndx-au/ndu/issues/15) | Dev channel (authenticated private / raw public), NDU installer publisher, and synthetic release metadata | None |
| [P01-S02](https://github.com/ndx-au/ndu/issues/16) | Rust updater core, signed/pinned manifest validation, mixed compatible versions, downgrade refusal, malicious paths, and Sleepi Python separation | [P01-S01](https://github.com/ndx-au/ndu/issues/15) |
| [P01-S03](https://github.com/ndx-au/ndu/issues/18) | Small POSIX bootstrap, Linux/macOS/WSL 2 packaging, and preserved Python fallback | [P01-S01](https://github.com/ndx-au/ndu/issues/15), [P01-S02](https://github.com/ndx-au/ndu/issues/16) |
| [P01-S04](https://github.com/ndx-au/ndu/issues/19) | Rust-Python parity and partial upload, missing configuration, silent update, and recovery gates | [P01-S02](https://github.com/ndx-au/ndu/issues/16), [P01-S03](https://github.com/ndx-au/ndu/issues/18) |
| [P01-S05](https://github.com/ndx-au/ndu/issues/20) | Independent phase-exit verification of every P01 gate. Leave open for a reviewer who did not implement the phase | [P01-S01](https://github.com/ndx-au/ndu/issues/15) through [P01-S04](https://github.com/ndx-au/ndu/issues/19) |

## P02 · Mesh v1 contracts and fixtures

**M0 entry.** Independent of P01. Start from protocol/README.md and the sample frame.

**Outcome.** Specify a local subscription API, capability negotiation, telemetry transport, freshness, identity and failure semantics. Publish JSON Schemas, valid and invalid golden vectors and a deterministic fake peer. Include read-only adapters for four toolkits with explicit unsupported states.

**Exit gates.** Two independent decoders agree on fixtures. Unknown versions, duplicate IDs, malformed values, unbounded strings, private fields, bad units and command requests fail closed. Publish compatibility notes and fixture hashes.

### Workslice mappings

Composed at P02 entry together with P07 constraints, reconciling existing issues [#11](https://github.com/ndx-au/ndu/issues/11)–[#14](https://github.com/ndx-au/ndu/issues/14).

Earliest eligible implementation slices: [P02-S01](https://github.com/ndx-au/ndu/issues/11) and [P02-S02](https://github.com/ndx-au/ndu/issues/12) (both have no dependencies and may proceed under separate writers). [P02-S08](https://github.com/ndx-au/ndu/issues/24) is the independent phase-exit review. Implementers leave it open.

External qualifications, not required slices and not closable from P02: live `meshd` socket/discovery (P03), live sibling snapshot compatibility (Resource Cop P13–P14, Sleepi P13–P14, Ops Mon P05–P06, Ops Man P08–P09), and updating non-UUID Ops Mon fixture session labels (`sess-fresh`, `sess-b`) when Ops Mon pins this schema.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P02-S01](https://github.com/ndx-au/ndu/issues/11) | Local subscription API, capability negotiation, JSON Schemas, and stateless negotiator | None |
| [P02-S02](https://github.com/ndx-au/ndu/issues/12) | Telemetry transport, freshness, identity, `limits.json`, summary schema, and backoff formula | None |
| [P02-S03](https://github.com/ndx-au/ndu/issues/13) | Valid and invalid golden mesh vectors (including P07 boundary, delayed-provider, message-loss, and restart vectors) | [P02-S01](https://github.com/ndx-au/ndu/issues/11), [P02-S02](https://github.com/ndx-au/ndu/issues/12) |
| [P02-S04](https://github.com/ndx-au/ndu/issues/21) | Deterministic fake peer, latest-only queue, seeded backoff, and 8-peer `<=512` B/s budget simulation | [P02-S01](https://github.com/ndx-au/ndu/issues/11), [P02-S02](https://github.com/ndx-au/ndu/issues/12), [P02-S03](https://github.com/ndx-au/ndu/issues/13) |
| [P02-S05](https://github.com/ndx-au/ndu/issues/22) | Two independent decoders (Python + Rust) agreeing on all golden fixtures and fail-closed codes | [P02-S01](https://github.com/ndx-au/ndu/issues/11), [P02-S02](https://github.com/ndx-au/ndu/issues/12), [P02-S03](https://github.com/ndx-au/ndu/issues/13) |
| [P02-S06](https://github.com/ndx-au/ndu/issues/14) | Read-only fixture adapters for four toolkits with explicit unsupported states and PATH trap proof | [P02-S01](https://github.com/ndx-au/ndu/issues/11), [P02-S02](https://github.com/ndx-au/ndu/issues/12) |
| [P02-S07](https://github.com/ndx-au/ndu/issues/23) | Compatibility notes (`COMPATIBILITY.md`), P07 encoding/budget rationale, `protocol/README.md` links, and `SHA256SUMS` | [P02-S01](https://github.com/ndx-au/ndu/issues/11)–[P02-S06](https://github.com/ndx-au/ndu/issues/14) |
| [P02-S08](https://github.com/ndx-au/ndu/issues/24) | Independent phase-exit verification of every P02 gate. Leave open for a reviewer who did not implement the phase | [P02-S01](https://github.com/ndx-au/ndu/issues/11) through [P02-S07](https://github.com/ndx-au/ndu/issues/23) |

## P03 · Rust meshd and opt-in discovery

**M0 entry.** P02. Use simulated providers before sibling implementation.

**Outcome.** Build user-scoped single-instance IPC, shared sampler ownership, LAN mDNS and participating tailnet discovery, subscription fan-out, ephemeral shutdown, persistent enable and disable, status, peers and stop. Keep provider controls unreachable.

**Exit gates.** Test two clients, one sampler, abrupt exits, interface removal, conflicting identities, overlapping networks, disabled defaults, hostile frames and a slow reader. Verify withdrawal, expiry and zero residual ephemeral workers. Measure per-peer overhead and document exposure.

### Workslice mappings

Composed at P03 entry. P02 is independently verified in [#24](https://github.com/ndx-au/ndu/issues/24).

Earliest eligible implementation slice: [P03-S01](https://github.com/ndx-au/ndu/issues/33). [P03-S08](https://github.com/ndx-au/ndu/issues/41) owns the independent phase-exit review and remains open for its reviewer.

Use the daemon entry points on isolated processes and controlled networks with fixture providers. Real sibling release compatibility, operator-approved LAN and tailnet sessions and native headless persistence remain P04/P08 qualifications.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P03-S01](https://github.com/ndx-au/ndu/issues/33) | User-scoped single-instance IPC, safe endpoint recovery and fail-closed local requests | Verified P02 |
| [P03-S02](https://github.com/ndx-au/ndu/issues/34) | Shared passive sampler, bounded latest-only fan-out, abrupt exits and ephemeral cleanup | [P03-S01](https://github.com/ndx-au/ndu/issues/33) |
| [P03-S03](https://github.com/ndx-au/ndu/issues/35) | Explicit enable, disable, stop, human/JSON status and peers, and stubbed user-service persistence | [P03-S01](https://github.com/ndx-au/ndu/issues/33), [P03-S02](https://github.com/ndx-au/ndu/issues/34) |
| [P03-S04](https://github.com/ndx-au/ndu/issues/36) | Scoped read-only publisher, peer overlap and conflicts, route withdrawal and expiry | [P03-S01](https://github.com/ndx-au/ndu/issues/33), [P03-S02](https://github.com/ndx-au/ndu/issues/34) |
| [P03-S05](https://github.com/ndx-au/ndu/issues/38) | LAN mDNS/DNS-SD opt-in, interface scope and removal | [P03-S04](https://github.com/ndx-au/ndu/issues/36) |
| [P03-S06](https://github.com/ndx-au/ndu/issues/39) | Tailnet participant directory opt-in, scope and unavailability | [P03-S04](https://github.com/ndx-au/ndu/issues/36) |
| [P03-S07](https://github.com/ndx-au/ndu/issues/40) | Daemon per-peer overhead measurements and exposure documentation | [P03-S02](https://github.com/ndx-au/ndu/issues/34), [P03-S03](https://github.com/ndx-au/ndu/issues/35), [P03-S04](https://github.com/ndx-au/ndu/issues/36), [P03-S05](https://github.com/ndx-au/ndu/issues/38), [P03-S06](https://github.com/ndx-au/ndu/issues/39) |
| [P03-S08](https://github.com/ndx-au/ndu/issues/41) | Independent phase-exit verification of every P03 gate | [P03-S01](https://github.com/ndx-au/ndu/issues/33), [P03-S02](https://github.com/ndx-au/ndu/issues/34), [P03-S03](https://github.com/ndx-au/ndu/issues/35), [P03-S04](https://github.com/ndx-au/ndu/issues/36), [P03-S05](https://github.com/ndx-au/ndu/issues/38), [P03-S06](https://github.com/ndx-au/ndu/issues/39), [P03-S07](https://github.com/ndx-au/ndu/issues/40) |

## P04 · Fleet integration and distribution

**M0 entry.** P03 and P01 for packaging. Use fixture consumers until versioned sibling releases exist.

**Outcome.** Bundle meshd disabled by default. Verify independent Ops Mon sampling and viewing, Ops Man inspection, Resource Cop and Sleepi summaries. Maintain a compatible version matrix and no hard sibling checkout requirement.

**Exit gates.** Run eight simulated peers, stalled and malformed sources and mixed revisions. Verify protected fields never cross the boundary. Separately qualify real approved LAN and tailnet sessions, headless persistence and uninstall preserving provider data.

### Workslice mappings

[P04-S01](https://github.com/ndx-au/ndu/issues/46) can start from P01 and the checked-in P02 contracts while P03 is in flight. [P04-S02](https://github.com/ndx-au/ndu/issues/47) follows using pinned synthetic provider and viewer inputs. Packaging activation and fleet process checks use the actual P03 interfaces once available. P03's independent gate remains required at P04 exit.

[P04-S05](https://github.com/ndx-au/ndu/issues/50) and [P04-S06](https://github.com/ndx-au/ndu/issues/51) own real network and native headless qualification. Both require operator-approved artifacts and environments. Keep these slices and [P04-S07](https://github.com/ndx-au/ndu/issues/52) open until the external evidence is independently verified. Fixture runs provide evidence for the local gates.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P04-S01](https://github.com/ndx-au/ndu/issues/46) | Pinned compatibility matrix, explicit unsupported combinations and standalone checker | Pinned P01 packaging and P02 contracts |
| [P04-S02](https://github.com/ndx-au/ndu/issues/47) | Passive provider and independent viewer fixture paths with strict field boundaries | [P04-S01](https://github.com/ndx-au/ndu/issues/46) |
| [P04-S03](https://github.com/ndx-au/ndu/issues/48) | Optional meshd bundle, default-off install, rollback and data-preserving fixture removal | P01 packaging, [P03-S01](https://github.com/ndx-au/ndu/issues/33), [P03-S03](https://github.com/ndx-au/ndu/issues/35) |
| [P04-S04](https://github.com/ndx-au/ndu/issues/49) | Eight-peer mixed-version fixture fleet through the packaged daemon and both viewers | [P04-S01](https://github.com/ndx-au/ndu/issues/46), [P04-S02](https://github.com/ndx-au/ndu/issues/47), [P04-S03](https://github.com/ndx-au/ndu/issues/48), [P03-S04](https://github.com/ndx-au/ndu/issues/36) |
| [P04-S05](https://github.com/ndx-au/ndu/issues/50) | Approved native sibling artifacts and separate real LAN and tailnet trials | [P04-S04](https://github.com/ndx-au/ndu/issues/49), [P03-S05](https://github.com/ndx-au/ndu/issues/38), [P03-S06](https://github.com/ndx-au/ndu/issues/39), approved native artifacts and scoped trials |
| [P04-S06](https://github.com/ndx-au/ndu/issues/51) | Approved native headless persistence and provider data preservation during removal | [P04-S03](https://github.com/ndx-au/ndu/issues/48), approved native platform accounts |
| [P04-S07](https://github.com/ndx-au/ndu/issues/52) | Independent verification of every P04 exit gate | [P04-S01](https://github.com/ndx-au/ndu/issues/46) through [P04-S06](https://github.com/ndx-au/ndu/issues/51), [P03 independent verification](https://github.com/ndx-au/ndu/issues/41) |

## P05 · Shared branding and documentation

**M0 entry.** Start immediately from branding/ and docs/neon.md.

**Outcome.** Publish versioned assets, fallback rules, CLI help conventions and wiki navigation. Use 24, 48 and 80 terminal cells. Preserve the logo before interactive replacement.

**Exit gates.** Snapshot narrow, wide, no-color, redirected and quiet output. Check all manual links against published versions. Reject control sequences or decorative bytes in machine output.

### Workslice mappings

P05 can proceed independently. Start with [P05-S01](https://github.com/ndx-au/ndu/issues/30) for the terminal assets and [P05-S03](https://github.com/ndx-au/ndu/issues/32) for suite documentation and versioned link qualification. Neon owns published wiki changes. Implementers leave the independent gate open.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P05-S01](https://github.com/ndx-au/ndu/issues/30) | Versioned 24-, 48- and 80-cell ASCII and Unicode terminal marks, width checks and provenance | None |
| [P05-S02](https://github.com/ndx-au/ndu/issues/31) | Rust and Python installer branding, terminal snapshots, consent ordering and clean machine output | [P05-S01](https://github.com/ndx-au/ndu/issues/30) |
| [P05-S03](https://github.com/ndx-au/ndu/issues/32) | Shared CLI conventions, suite manual navigation and verification against published versions | None |
| [P05-S04](https://github.com/ndx-au/ndu/issues/37) | Independent verification of all P05 exit gates | [P05-S01](https://github.com/ndx-au/ndu/issues/30) through [P05-S03](https://github.com/ndx-au/ndu/issues/32) |

## P06 · Coordinated public beta

**M0 entry.** P00–P05 plus independent sibling beta evidence.

**Outcome.** Audit installation from anonymous public sources with no private dependencies. Publish a release checklist and rollback rehearsal. Record licenses, provenance, redaction review and compatibility evidence for every product.

**Exit gates.** Require human release and visibility decisions, reproducible checksums, real platform evidence and cold install, upgrade and removal from clean accounts. Preserve closed alpha access rules until promotion.

### Workslice mappings

Start [P06-S01](https://github.com/ndx-au/ndu/issues/56) and [P06-S02](https://github.com/ndx-au/ndu/issues/57) independently. Offline digest and rollback rehearsals can run before candidate staging approval. Keep the approval, real public/native qualification and independent review slices open while required evidence is missing.

The latest published sibling versions observed at phase entry are alpha.3. NDU, Ops Mon and Ops Man remain private. Independent beta qualification is open for [Resource Cop](https://github.com/ndx-au/resource-cop/issues/85), [Sleepi](https://github.com/ndx-au/sleepi/issues/96), [Ops Mon](https://github.com/ndx-au/ops-mon/issues/35) and [Ops Man](https://github.com/ndx-au/ops-man/issues/66). Preserve alpha access rules. Public beta also depends on the applicable constrained-fleet evidence from P08.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P06-S01](https://github.com/ndx-au/ndu/issues/56) | Release checklist with evidence ownership, approval order and explicit stop conditions | None |
| [P06-S02](https://github.com/ndx-au/ndu/issues/57) | Pinned five-product audit inventory and release-blocking exceptions | None |
| [P06-S03](https://github.com/ndx-au/ndu/issues/58) | Local reproducible digests and credential-free dependency checker with failure controls | [P06-S01](https://github.com/ndx-au/ndu/issues/56) |
| [P06-S04](https://github.com/ndx-au/ndu/issues/59) | Isolated installation and rollback rehearsal using the supported entry point | [P06-S01](https://github.com/ndx-au/ndu/issues/56) |
| [P06-S05](https://github.com/ndx-au/ndu/issues/60) | Owner-reviewed candidate evidence, sibling qualification and permission to stage | [P06-S01](https://github.com/ndx-au/ndu/issues/56), [P06-S02](https://github.com/ndx-au/ndu/issues/57), P00–P05, applicable P08 and sibling beta evidence |
| [P06-S06](https://github.com/ndx-au/ndu/issues/61) | Actual anonymous public-source install, upgrade, removal and native evidence | [P06-S03](https://github.com/ndx-au/ndu/issues/58), [P06-S04](https://github.com/ndx-au/ndu/issues/59), [P06-S05](https://github.com/ndx-au/ndu/issues/60) |
| [P06-S07](https://github.com/ndx-au/ndu/issues/62) | Final human release and visibility decisions tied to qualifying evidence | [P06-S05](https://github.com/ndx-au/ndu/issues/60), [P06-S06](https://github.com/ndx-au/ndu/issues/61) |
| [P06-S08](https://github.com/ndx-au/ndu/issues/63) | Independent P06 gate review across all required preparations, native evidence and decisions | [P06-S01](https://github.com/ndx-au/ndu/issues/56), [P06-S02](https://github.com/ndx-au/ndu/issues/57), [P06-S03](https://github.com/ndx-au/ndu/issues/58), [P06-S04](https://github.com/ndx-au/ndu/issues/59), [P06-S05](https://github.com/ndx-au/ndu/issues/60), [P06-S06](https://github.com/ndx-au/ndu/issues/61), [P06-S07](https://github.com/ndx-au/ndu/issues/62), All integrated evidence current |

## M1 · Reliable telemetry on constrained links

Short SSH polls timed out on a constrained WAN while LAN polling succeeded. A compact persistent prototype delivered 12 of 12 updates. Use this as motivation for controlled comparisons. Live mesh qualification remains open. Keep mesh off by default. At phase entry, reconcile existing issues before mapping new slices. Run independent fixture checks while live dependencies are pending. Record sanitized evidence and exact revisions separately for simulations and real hosts. Preserve existing trial, release and human visibility gates.

## P07 · Transport budgets and compatibility vectors

**M1 entry.** Extend P02 using existing issues #11–#14. Resume P01 verification in [#20](https://github.com/ndx-au/ndu/issues/20) separately. Publish fixtures before requiring a daemon.

**Outcome.** Define the version, optional capabilities, reset and full snapshot rules, sequence handling and monotonic age across providers. Compare persistent compact frames with bounded compression and deltas. Keep the simplest encoding that meets the budget. Reject unsupported majors and oversized decoded data. Never replay a backlog.

**Exit gates.** Publish versioned vectors for 5 s sampling, three missed intervals, twelve missed intervals, exact boundaries, delayed provider data, message loss and restart. Test eight peers including one stalled and one malformed. Set a provisional target of ≤512 B/s per healthy peer in both directions combined over ten minutes at 5 s cadence. Count wire traffic including discovery, keepalives and retries. Report startup separately. Record any budget change with measured rationale.

### Workslice mappings

Composed at P07 entry, extending completed P02 deliverables (`#11`–`#14`, `#21`–`#24`).

Earliest eligible implementation slice: [P07-S01](https://github.com/ndx-au/ndu/issues/25). [P07-S05](https://github.com/ndx-au/ndu/issues/29) is the independent phase-exit review. Implementers leave it open.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P07-S01](https://github.com/ndx-au/ndu/issues/25) | Transport contract, encoding comparison, and budget rationale | None |
| [P07-S02](https://github.com/ndx-au/ndu/issues/26) | Versioned compatibility vectors for all 7 P07 scenarios and Python/Rust parity | [P07-S01](https://github.com/ndx-au/ndu/issues/25) |
| [P07-S03](https://github.com/ndx-au/ndu/issues/27) | Fail-closed rejection of unsupported majors, oversized decoded data, and backlog replay | [P07-S01](https://github.com/ndx-au/ndu/issues/25), [P07-S02](https://github.com/ndx-au/ndu/issues/26) |
| [P07-S04](https://github.com/ndx-au/ndu/issues/28) | 8-peer 10-minute wire accounting (discovery, keepalives, retries) and startup separation | [P07-S01](https://github.com/ndx-au/ndu/issues/25), [P07-S02](https://github.com/ndx-au/ndu/issues/26), [P07-S03](https://github.com/ndx-au/ndu/issues/27) |
| [P07-S05](https://github.com/ndx-au/ndu/issues/29) | Independent phase-exit verification of every P07 gate. Leave open for a reviewer who did not implement the phase | [P07-S01](https://github.com/ndx-au/ndu/issues/25) through [P07-S04](https://github.com/ndx-au/ndu/issues/28) |

## P08 · Constrained fleet acceptance

**M1 entry.** Use P03–P04 and P07 for live trials. Build a deterministic impairment harness as soon as P07 vectors exist. Feed results into P06 before promotion.

**Outcome.** Exercise persistent sessions, latest-only delivery, bounded exponential reconnect with jitter and explicit low-bandwidth profiles. Record versions, CPU, RSS, wire bytes, age percentiles, missed samples and recovery time. Keep LAN and tailnet opt-in, passive and scoped to selected interfaces.

**Exit gates.** Compare clean LAN with 256 kbit/s, 600 ms RTT, 2% loss and a 90 s outage. A healthy peer must continue updating while another stalls. After restoration recover within the documented backoff cap plus two sample periods. Prove zero traffic when disabled and no residual workers. Repeat with pinned Linux and macOS artifacts and both viewers. Keep simulation, SSH, LAN and tailnet results separate.

### Workslice mappings

The [deterministic harness](https://github.com/ndx-au/ndu/issues/64) can start from the existing P07 vectors while independent P07 review continues. The simulations precede package and native fleet qualification. P04 establishes basic fleet compatibility. P08 adds the matched impairment, recovery and measurement gates.

Real LAN, tailnet and native evidence requires operator-approved participants, artifacts and procedures. SSH observations remain separate. Keep the P08 gate open until both viewers have qualified pinned Linux and macOS results. Carry verified results into P06 without advancing a release during development.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P08-S01](https://github.com/ndx-au/ndu/issues/64) | Deterministic clean and constrained profiles, isolated impairment harness and seed controls | [P07-S02 vectors (artifact input)](https://github.com/ndx-au/ndu/issues/26) |
| [P08-S02](https://github.com/ndx-au/ndu/issues/65) | Simulated latest-only recovery, retry bounds, isolation, zero activity and measurements | [P08-S01](https://github.com/ndx-au/ndu/issues/64), [P07-S04 simulator contract](https://github.com/ndx-au/ndu/issues/28) |
| [P08-S03](https://github.com/ndx-au/ndu/issues/66) | Packaged daemon and viewer impairment checks on isolated local links with process metrics | [P08-S01](https://github.com/ndx-au/ndu/issues/64), [P08-S02](https://github.com/ndx-au/ndu/issues/65), [P03-S03 lifecycle](https://github.com/ndx-au/ndu/issues/35), [P03-S04 streams](https://github.com/ndx-au/ndu/issues/36), [P03-S05 LAN discovery](https://github.com/ndx-au/ndu/issues/38), [P03-S06 tailnet discovery](https://github.com/ndx-au/ndu/issues/39), [P04-S03 package](https://github.com/ndx-au/ndu/issues/48), [P04-S04 viewer fixtures](https://github.com/ndx-au/ndu/issues/49) |
| [P08-S04](https://github.com/ndx-au/ndu/issues/67) | Operator-approved pinned Linux and macOS LAN comparison, both viewers and separate SSH evidence | [P08-S03](https://github.com/ndx-au/ndu/issues/66), [P04-S05 approved fleet](https://github.com/ndx-au/ndu/issues/50), [P04-S06 native lifecycle](https://github.com/ndx-au/ndu/issues/51) |
| [P08-S05](https://github.com/ndx-au/ndu/issues/68) | Operator-approved tailnet comparison with pinned Linux and macOS artifacts and scoped cleanup | [P08-S03](https://github.com/ndx-au/ndu/issues/66), [P04-S05 approved fleet](https://github.com/ndx-au/ndu/issues/50), [P04-S06 native lifecycle](https://github.com/ndx-au/ndu/issues/51) |
| [P08-S06](https://github.com/ndx-au/ndu/issues/69) | Independent rerun and evidence cross-check, including handoff to P06 before promotion | [P08-S01](https://github.com/ndx-au/ndu/issues/64), [P08-S02](https://github.com/ndx-au/ndu/issues/65), [P08-S03](https://github.com/ndx-au/ndu/issues/66), [P08-S04](https://github.com/ndx-au/ndu/issues/67), [P08-S05](https://github.com/ndx-au/ndu/issues/68), [P07-S05 independent transport verification](https://github.com/ndx-au/ndu/issues/29), [P03-S08 independent daemon verification](https://github.com/ndx-au/ndu/issues/41), [P04-S07 independent fleet verification](https://github.com/ndx-au/ndu/issues/52) |

## M2 · Managed Rust build delegation and workspace preparation

## P09 · Operator-selected remote Rust builds

**M2 entry.** The independent [NDU Build SSH review](https://github.com/ndx-au/ndu-build/issues/5) cleared the client contract in signed revision [8ba04ca](https://github.com/ndx-au/ndu-build/commit/8ba04ca). P09 can proceed using desktop and isolated worker fixtures while the live worker deployment and earlier fleet qualifications remain open.

**Outcome.** Offer `ndu build check`, `ndu build test` and `ndu build release` against an explicitly selected trusted worker. Delegate snapshot handling, SSH and result/artifact transfer to the pinned `ndu-build-ssh submit` client. Keep existing installer invocations and component release selection compatible.

**Exit gates.** Through the packaged CLI, prove all three task mappings, explicit worker selection, remote diagnostics, structured results, exit status preservation, selected-file and artifact forwarding, and actionable missing-client/configuration errors. Confirm preflight failures cause no network work and no automatic local builds. Verify package ownership and docs on supported systems. Qualify the persistent worker separately in [ndu-build #7](https://github.com/ndx-au/ndu-build/issues/7).

### Workslice mappings

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P09-S01](https://github.com/ndx-au/ndu/issues/75) | CLI delegation, worker selection, outputs and isolated real SSH | [NDU Build P01 independent review](https://github.com/ndx-au/ndu-build/issues/5) |
| [P09-S02](https://github.com/ndx-au/ndu/issues/76) | Packaging lifecycle, operator setup and installer channel guidance | [P09-S01](https://github.com/ndx-au/ndu/issues/75) |
| [P09-S03](https://github.com/ndx-au/ndu/issues/77) | Independent verification of the packaged build path | [P09-S01](https://github.com/ndx-au/ndu/issues/75), [P09-S02](https://github.com/ndx-au/ndu/issues/76) |

## P10 · Prepare native workspace migration

**M2 entry.** [ADR 0001](docs/decisions/0001-native-suite-workspace.md) and the product repository identities establish the migration contract. Documentary and detached rehearsal work can proceed while Sleepi remains Python-first.

**Outcome.** Inventory provenance, migration anchors, package and platform checks, and dependencies before importing products. Provide an isolated rehearsal and repeatable compatibility and rollback checks.

**Exit gates.** Verify the source inventory and identify unresolved licensing or product qualification gates. A fixture rehearsal must detect provenance and rollback failures. Real imports and canonical cutover remain gated on Sleepi qualification, MIT provenance and operator acceptance under ADR 0001.


### Workslice mappings

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P10-S01](https://github.com/ndx-au/ndu/issues/78) | Provenance inventory and detached import and rollback rehearsal | [ADR 0001](docs/decisions/0001-native-suite-workspace.md) |
| [P10-S02](https://github.com/ndx-au/ndu/issues/79) | Independent verification of migration readiness evidence | [P10-S01](https://github.com/ndx-au/ndu/issues/78) |

## M3 · Live mesh provider integration

## P11 · Resource Cop producer ingress

**Outcome.** Accept the live Resource Cop mesh exporter through an explicitly enabled owner-only local socket. Feed a bounded latest sample into the existing NDU sampler and Mesh v1 projection. Keep viewer operations on the existing observation socket. Serve concurrent viewers from one sampler without exposing host identifiers, private data, or control actions.

**Prerequisites.** Use the verified [P03 daemon](https://github.com/ndx-au/ndu/issues/41), the Resource Cop exporter revision verified under [Resource Cop P17](https://github.com/ndx-au/resource-cop/issues/94), and a pinned Ops Man viewer. The packaged P08 link trial remains separate.

**Exit gates.** Verify default-off startup, owner-only local ingress, strict Resource Cop envelope validation, bounded connection and frame handling, replay protection, monotonic age, expiry and recovery. NDU retains its own wire identity and emits only current Mesh v1 fields. Prove real Resource Cop telemetry reaches two isolated Ops Man viewers from one sampler, while passive local reads, lease state and normal disable or cleanup remain intact. Record exact revisions, independent controls and separately attributed costs. Preserve live host and native fleet gates.

### Workslice mappings

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P11-S01](https://github.com/ndx-au/ndu/issues/81) | Opt-in producer socket, bounded input, freshness and projection | [P03-S08](https://github.com/ndx-au/ndu/issues/41), [Resource Cop P17-S04](https://github.com/ndx-au/resource-cop/issues/94) |
| [P11-S02](https://github.com/ndx-au/ndu/issues/82) | Isolated live three-product handoff, cost and recovery evidence | [P11-S01](https://github.com/ndx-au/ndu/issues/81) |
| [P11-S03](https://github.com/ndx-au/ndu/issues/83) | Independent verification of the producer and end-to-end evidence | [P11-S01](https://github.com/ndx-au/ndu/issues/81), [P11-S02](https://github.com/ndx-au/ndu/issues/82) |

## M4 · Native suite consolidation

## P12 · Move the native products into NDU

**Prerequisites.** Use the verified [workspace rehearsal](https://github.com/ndx-au/ndu/issues/79), the four published product pins in [the import record](docs/native-workspace-import.md), and the native Sleepi and NDU alpha.4 releases as compatibility references. Resource Cop's first-party MIT grant is reflected in the imported revision.

**Outcome.** Establish NDU as the development workspace for Sleepi, Resource Cop, Ops Man and Ops Mon under their own product prefixes. Retain distinct binaries, installer ownership and independent services. Keep NDU Build in its separate repository.

**Exit gates.** Verify signed source provenance, scoped maps, original issue ownership, one MIT workspace under Rust 1.97.1, and one shared lockfile and Crossterm patch. Run the product workflows from the root on supported native platforms. Test one complete artifact set, clean installation, upgrade from the published suite and rollback of package ownership and user state. Independently review the integrated candidate before treating it as canonical. Existing field qualification, releases, visibility and deployment approvals retain their separate gates.

### Workslice mappings

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P12-S01](https://github.com/ndx-au/ndu/issues/85) | Import signed product sources and resolve the locked workspace | [P10-S02](https://github.com/ndx-au/ndu/issues/79) |
| [P12-S02](https://github.com/ndx-au/ndu/issues/86) | Port product packages, installer lifecycle and fixture paths | [P12-S01](https://github.com/ndx-au/ndu/issues/85) |
| [P12-S03](https://github.com/ndx-au/ndu/issues/87) | Verify root native platform CI, shared workspace tests and assembled artifacts | [P12-S01](https://github.com/ndx-au/ndu/issues/85), [P12-S02](https://github.com/ndx-au/ndu/issues/86) |
| [P12-S04](https://github.com/ndx-au/ndu/issues/88) | Independently verify the integrated workspace and canonical development handoff | [P12-S01](https://github.com/ndx-au/ndu/issues/85), [P12-S02](https://github.com/ndx-au/ndu/issues/86), [P12-S03](https://github.com/ndx-au/ndu/issues/87) |

Product roadmaps retain historical issue URLs in their original repositories. New work owned by an imported product uses that product’s absolute repository-root selector such as `map:sleepi` and the corresponding map-qualified identifiers in NDU.

## M5 · Fleet-aware agent skills

Use the local machine and configured remote targets by default. Keep mesh opt-in. Require explicit authorisation for installation, service changes and remediation.

## P13 · Skill discovery and reporting contract

- [P13-S01](https://github.com/ndx-au/ndu/issues/133) · Resolve the four product CLIs independently, identify PATH and capability gaps, offer repair and continue with partial evidence. Provide a shared report template that omits unknown measurements, preserves zero and separates observations from advice. Requires P12.

## P14 · Fleet inventory and native sampling

- [P14-S01](https://github.com/ndx-au/ndu/issues/134) · Implement ops-mon --sample-all with optional profile selection, local inclusion, alias deduplication, bounded read-only collection, timestamps, partial failures and machine-readable output. Test malformed profiles, timeouts and unavailable hosts without mesh discovery. Requires P13.

## P15 · Diagnostic skills and specialist workflows

- [P15-S01](https://github.com/ndx-au/ndu/issues/135) · Provide seven project skills, standalone specialist workflows, fleet-aware reports, example commands grounded in host capabilities, guided setup and approval boundaries. Check old binaries and conflicting evidence. Requires P13, P14.

## P16 · Opt-in harness installation

- [P16-S01](https://github.com/ndx-au/ndu/issues/136) · Implement list, install, update and remove skills in the native installer, preserve unrelated edits and profiles, refresh opted-in harnesses on update. Verify discovery, idempotence, conflict and removal behaviour in disposable homes. Requires P15.

## P17 · Independent skill evaluation

- [P17-S01](https://github.com/ndx-au/ndu/issues/137) · Exercise user requests against the integrated candidate, including missing tools, measured zero, remote failure, resource pressure and a healthy host. Verify no unintended changes, actionable commands, and conditional advice. Requires P13–P16.

- [P17-S02](https://github.com/ndx-au/ndu/issues/138) · Record field results for Linux, macOS and WSL, mixed versions, constrained remote connectivity and exercised harness discovery. Preserve any outstanding conditions without treating fixtures as field results. Requires P17-S01.

## M6 · Public distribution

Start from M5 skills. Live field trials remain independently tracked. Release only after integrated checks pass.

## P18 · Public release contract

- [P18-S01](https://github.com/ndx-au/ndu/issues/139) · Publish the consolidated native toolset from ndx-au/ndu with versioned channel selection, pinned Ed25519 verification and checksums. Reject incomplete or unsigned public releases.

## P19 · Anonymous bootstrap

- [P19-S01](https://github.com/ndx-au/ndu/issues/140) · Use curl and sh without GitHub access credentials, membership, Python or Cargo. Test a clean directory and digest failure before execution.

## P20 · Unified command interface

- [P20-S01](https://github.com/ndx-au/ndu/issues/141) · Exercise ndu lifecycle commands and JSON diagnostics. Keep the established ndx-dev-utils flags and remote build interface operational.

## P21 · Update and recovery

- [P21-S01](https://github.com/ndx-au/ndu/issues/142) · Verify unchanged downloads, partial failures, legacy upgrades, data preservation, offline rollback and confirmed removal.

## P22 · Service setup

- [P22-S01](https://github.com/ndx-au/ndu/issues/143) · Keep mesh and enforcement opt-in. Diagnose absent managers, explain missing Sleepi config and test binaries-only installation.

## P23 · Harness coexistence

- [P23-S01](https://github.com/ndx-au/ndu/issues/144) · Offer skills interactively, honour noninteractive mode and preserve edited or federated skills through refresh and uninstall.

## P24 · Public guidance

- [P24-S01](https://github.com/ndx-au/ndu/issues/145) · Align project manuals, README, wiki and agent skills with anonymous distribution. Include security reporting, contribution and release guidance.

## P25 · Release qualification

- [P25-S01](https://github.com/ndx-au/ndu/issues/146) · Build all four targets from one verified source. Check signed manifests, failed downloads and missing assets before promotion.

## P26 · Public alpha.5

- [P26-S01](https://github.com/ndx-au/ndu/issues/147) · Publish a prerelease, verify staged downloads and update the public catalogue. Test actual anonymous install and update.

## P27 · Website and external trials

- [P27-S01](https://github.com/ndx-au/ndu/issues/148) · Qualify the website mirror through reviewed deployment and record real macOS, WSL and constrained-link outcomes separately.

## M7 · First-use usability and automatic mesh

Use the [alpha.6 first-use evidence](docs/ux/README.md) to make the suite useful on one machine immediately and make live aggregate observations visible across eligible hosts without hand-written profiles. The [participation decision](docs/decisions/0004-automatic-mesh-participation.md) defines the new defaults. Continue historical website and external qualification in [P27-S01](https://github.com/ndx-au/ndu/issues/148). Isolated M7 work can proceed independently.

## P28 · First-use baseline and shared contracts

**Entry.** Use the captured alpha.6 journeys, current mesh v1 protocol and existing provider boundaries. Use disposable accounts and fixture links.

**Outcome.** Establish a reproducible first-use baseline and one policy, projected data, status and lifecycle contract for suite and component work. Fixes to component experiences belong to the component maps. Installer and doctor changes belong to P31.

**Exit gates.** Reproduce representative clean-install, local operator, missing-provider and mesh failure paths. Establish versioned positive and negative examples for tailnet-only automatic sharing, per-network LAN decisions, disabled and standalone modes, service ownership, private-field omission, discovery versus reporting, and measured zero versus unavailable data. Obtain an independent cross-tool check of the baseline and contract before declaring P28 complete.

### Workslice mappings

[P28-S01](https://github.com/ndx-au/ndu/issues/149) and [P28-S02](https://github.com/ndx-au/ndu/issues/150) can proceed independently. Leave the independent gate open until both results are ready.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P28-S01](https://github.com/ndx-au/ndu/issues/149) | Reproduce and record the clean-install, local operator and mesh failure baselines with controls | None |
| [P28-S02](https://github.com/ndx-au/ndu/issues/150) | Shared mesh policy, allowlisted projection, status and process ownership specification and vectors | None |
| [P28-S03](https://github.com/ndx-au/ndu/issues/154) | Independently verify P28 across the clean-install baseline and shared contracts | [P28-S01](https://github.com/ndx-au/ndu/issues/149), [P28-S02](https://github.com/ndx-au/ndu/issues/150) |

## P29 · Live provider integration

**Entry.** Requires P28 and the existing [P11 producer ingress](https://github.com/ndx-au/ndu/issues/81). Use Ops Mon's sampler for live host metrics and reuse passive provider APIs.

**Outcome.** Route live Ops Mon host summaries through the broker to peers and the viewers. Integrate the passive aggregate projections from Resource Cop P20 and Sleepi P26. Keep provider sampling single-owner and observed freshness source-specific. Continue local observation and keep active operations outside mesh.

**Exit gates.** On an isolated link, two actual packaged processes deliver changing CPU and memory samples that match independent observations. A disabled producer, replayed sample and a discovered peer with an empty provider each fail a live-data check for distinct reasons. Projection strips private fields on the network path. Verify missing and mixed-version providers, bounded latest-only flow, clean cancellation, and unchanged local behavior.

### Workslice mappings

P29-S01 can enter on verified P28 and P11. The Resource Cop and Sleepi integration slices coordinate their producer handoffs with the component owners. The component maps own their provider qualification. The independent packaged gate requires all three live paths.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P29-S01](https://github.com/ndx-au/ndu/issues/170) | Installed Ops Mon CPU and memory flow, single-owner sampling, local behavior and cancellation | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P11-S01](https://github.com/ndx-au/ndu/issues/81) |
| [P29-S02](https://github.com/ndx-au/ndu/issues/171) | Passive Resource Cop projection, bounded ingress and source freshness | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P11-S01](https://github.com/ndx-au/ndu/issues/81), [P11-S02](https://github.com/ndx-au/ndu/issues/82). Coordinate handoff with [Resource Cop P20-S02](https://github.com/ndx-au/ndu/issues/155) |
| [P29-S03](https://github.com/ndx-au/ndu/issues/172) | Passive Sleepi projection, bounded sampling and source freshness | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P11-S01](https://github.com/ndx-au/ndu/issues/81). Coordinate handoff with [Sleepi P26-S01](https://github.com/ndx-au/ndu/issues/159) |
| [P29-S04](https://github.com/ndx-au/ndu/issues/173) | Independently verify the packaged isolated-link gate and failure controls | [P29-S01](https://github.com/ndx-au/ndu/issues/170), [P29-S02](https://github.com/ndx-au/ndu/issues/171), [P29-S03](https://github.com/ndx-au/ndu/issues/172) |

## P30 · Automatic discovery and broker lifecycle

**Entry.** Requires P28 policy and P29 live data contract. Keep manual advanced configuration compatible.

**Outcome.** Plain viewer commands display local data and autojoin validated tailnet routes. LAN activity follows a remembered network-specific choice. Start or reuse a managed user broker on native Linux and macOS, or share an ephemeral broker where managers are unavailable. Implement `--standalone` and `ndu mesh` controls.

**Exit gates.** Verify approved, denied, changed and unidentified LAN scopes, validated and unavailable tailnets, and noninteractive startup. Exercise two viewers, last-owner ephemeral cleanup, installed service reuse, explicit disable/re-enable, upgrade, edited unit preservation and fallback. Measure network and process activity in standalone and disabled paths, including after changing networks and withdrawing LAN consent.

### Workslice mappings

The effective contract is available from [P28](https://github.com/ndx-au/ndu/issues/154) and the verified [Ops Mon](https://github.com/ndx-au/ndu/issues/170) and [Sleepi](https://github.com/ndx-au/ndu/issues/172) integrations. [Resource Cop managed-launch qualification](https://github.com/ndx-au/ndu/issues/171) and the [combined P29 gate](https://github.com/ndx-au/ndu/issues/173) remain open. The [isolated Linux installer and broker retest](docs/ux/installer-retest.md) and [installed consent withdrawal and recovery trial](docs/ux/provider-consent.md) cover part of P30. The independent gate still requires native manager and validated tailnet evidence, lifecycle controls and traffic accounting.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P30-S01](https://github.com/ndx-au/ndu/issues/179) | Automatic discovery in plain viewers, validated tailnet routing, per-network LAN decisions and withdrawal, compatibility with manual profiles | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P29-S01](https://github.com/ndx-au/ndu/issues/170), [P29-S03](https://github.com/ndx-au/ndu/issues/172) |
| [P30-S02](https://github.com/ndx-au/ndu/issues/180) | Managed broker reuse, shared ephemeral ownership, standalone and suite opt-out, upgrade and edited-unit preservation | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P29-S01](https://github.com/ndx-au/ndu/issues/170) |
| [P30-S03](https://github.com/ndx-au/ndu/issues/181) | Independently qualify installed consent, discovery and lifecycle with known-bad controls and observed process, socket and wire activity | [P30-S01](https://github.com/ndx-au/ndu/issues/179), [P30-S02](https://github.com/ndx-au/ndu/issues/180) |

## P31 · Installer handoff and diagnostics

**Entry.** Requires P28 baseline and P30 effective policy and status contracts. Begin interface design against P28.

**Outcome.** Provide install-to-first-use routes for local inspection, a read-only demo and provider setup. Explain effective sharing, persistence and controls before or when they matter. Show installation health, provider readiness and broker/discovery/reporting state distinctly in `ndu doctor`, `ndu mesh` and viewer diagnostics.

**Exit gates.** In clean native homes, every printed next command works or produces a specific setup path. Verify binaries-only, noninteractive and standalone behavior, absent manager/daemon/config, denied LAN, no peers, stale data, verified upgrade and rollback, and stable structured output. Verify diagnostic guidance matches actual provider and scope results, including a deliberately mismatched fixture.

### Workslice mappings

The [isolated installer retest](docs/ux/installer-retest.md) and [viewer acceptance](docs/ux/viewer-acceptance.md) record partial evidence. Independently check every printed route and verify that suite and viewer diagnostics agree with the observed provider, broker and scope in clean native homes.

| Workslice | Outcome and gate coverage | Dependencies |
| --- | --- | --- |
| [P31-S01](https://github.com/ndx-au/ndu/issues/182) | Installer handoff to local inspection, read-only demo and provider setup, with consent, service behavior and version transitions | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P30-S01](https://github.com/ndx-au/ndu/issues/179), [P30-S02](https://github.com/ndx-au/ndu/issues/180) |
| [P31-S02](https://github.com/ndx-au/ndu/issues/183) | Installation, provider and mesh readiness across suite and viewer diagnostics, with specific guidance and stable structured output | [P28-S03](https://github.com/ndx-au/ndu/issues/154), [P29-S01](https://github.com/ndx-au/ndu/issues/170), [P29-S03](https://github.com/ndx-au/ndu/issues/172), [P30-S01](https://github.com/ndx-au/ndu/issues/179), [P30-S02](https://github.com/ndx-au/ndu/issues/180) |
| [P31-S03](https://github.com/ndx-au/ndu/issues/184) | Independently qualify clean native first-use commands, verified transitions and agreement between diagnostic output and actual behavior | [P31-S01](https://github.com/ndx-au/ndu/issues/182), [P31-S02](https://github.com/ndx-au/ndu/issues/183) |

## P32 · First-use and automatic mesh qualification

**Entry.** Requires P28–P31, [Ops Mon P15](ops-mon/ROADMAP.md#p15--qualify-the-first-use-diagnostic-and-fleet-journeys), [Ops Man P17](ops-man/ROADMAP.md#p17--common-terminal-contract-and-automatic-fleet-view), [Resource Cop P19–P20](resource-cop/ROADMAP.md#p19--local-cpu-and-memory-attribution) and [Sleepi P25–P26](sleepi/ROADMAP.md#p25--separate-live-runtime-state-from-idle-policy). Host trials and publishing require separate authorization and approved participants.

**Outcome.** Independently qualify a pinned release candidate through clean accounts and actual native Linux and macOS hosts, including standalone and no-manager fallback. Preserve outstanding WSL and historical P27 evidence explicitly.

**Exit gates.** On separate approved LAN and tailnet runs, two fresh installs with no fixture profiles show the second host's actual changing CPU and memory. Record time to first useful frame, choices, sample ages, payloads and wire bytes, loss and recovery, scope withdrawal, and zero activity for disabled and standalone paths. Compare against independent host observations and require known-bad controls. Rehearse upgrade, rollback and removal with service ownership and per-network consent preserved as specified. Keep release promotion subject to existing artifact, review and authorization gates.

## P33 · Compilation pressure and operator guidance

Entry uses the native workspace and passive provider contracts. P32 physical trials and release qualification remain separate. The viewer policy supersedes automatic startup under P30. Existing permitted brokers are read automatically without launching one.

| Slice | Outcome | Depends on |
| --- | --- | --- |
| [P33-S01](https://github.com/ndx-au/ndu/issues/185) | Bounded passive agent inspection, versioned results and mutation refusal | Workspace passive interfaces |
| [P33-S02](https://github.com/ndx-au/ndu/issues/186) | Correlate pressure and rank evidence-backed recovery actions | P33-S01 |
| [P33-S03](https://github.com/ndx-au/ndu/issues/187) | Contextual terminal guidance and passive viewers | P33-S01, P33-S02 |
| [P33-S04](https://github.com/ndx-au/ndu/issues/188) | Human guidance and clean machine streams | P33-S01 |
| [P33-S05](https://github.com/ndx-au/ndu/issues/189) | Seven skills and independent integrated qualification | P33-S01 through S04 |

Exit requires all five verified slices, no unrequested actions, zero fabricated attribution or lost measured zeroes, preserved machine streams, usable 24×8 terminals and independent replay of positive and negative controls.

## M8 · Alpha.7 qualification

P34 starts from the alpha.6 descendant containing the P33 implementation. Integration requires a reviewed branch, a locked fallback replay and unchanged release pins.

| Slice | Outcome | Depends on |
| --- | --- | --- |
| [P34-S01](https://github.com/ndx-au/ndu/issues/190) | Isolate and audit the candidate branch | alpha.6 and P33 integration head |
| [P34-S02](https://github.com/ndx-au/ndu/issues/191) | Integrate the Resource Cop fallback patch | P34-S01 |
| [P34-S03](https://github.com/ndx-au/ndu/issues/192) | Freeze alpha.7 inventory and compatibility boundaries | P34-S02 |

P35 follows integration and must qualify fallback enforcement and the open P33 operator contracts. P36 requires normal and serialized workspace checks, pressure and terminal replays and independent negative controls. P37 tracks private checks, platform coverage, install lifecycle and physical four-host trials. P38 requires explicit publication approval after those gates. See [candidate record](docs/alpha-7.md).

### P35 · Product qualification

Enter after P34. Retain P33 evidence and keep unresolved qualifications open.

| Slice | Outcome | Depends on |
| --- | --- | --- |
| [P35-S01](https://github.com/ndx-au/ndu/issues/193) | Qualify Linux fallback memory enforcement | P34-S03 #192 |
| [P35-S02](https://github.com/ndx-au/ndu/issues/194) | Qualify agent coverage and recovery | P34-S03 #192 and #185 #186 |
| [P35-S03](https://github.com/ndx-au/ndu/issues/195) | Replay operator guidance and terminal controls | P34-S03 #192 and #187 #188 |
| [P35-S04](https://github.com/ndx-au/ndu/issues/196) | Verify all seven operational skills | P35-S02 and #189 |
| [P35-S05](https://github.com/ndx-au/ndu/issues/197) | Isolate parallel tray execution and daemon descriptor tests after the first parallel run exposed cross-test interference | P34-S03 |

### P36 · Integrated Linux qualification

Enter after the five local P35 outcomes. The independent gate must distinguish local evidence from native hosted and physical trials. P33 remains separately tracked.

| Slice | Outcome | Depends on |
| --- | --- | --- |
| [P36-S01](https://github.com/ndx-au/ndu/issues/198) | Reconcile integrated Linux checks | P35-S01 through S05 |
| [P36-S02](https://github.com/ndx-au/ndu/issues/199) | Qualify pressure and mixed-version workflows | P35-S01 through S05 |
| [P36-S03](https://github.com/ndx-au/ndu/issues/200) | Independent decision on the local candidate | P36-S01 and P36-S02 |

### P37 · Private and physical qualification

Preserve P37-S01 and P37-S02 as evidence for their original revision. The two platform failures found during integration require repairs and a new trial kit. Use private workers for all new checks. Repeat the four-target build and installation gates for the replacement revision. The maintainer authorized alpha.7 for verified targets. P37-S03 and P37-S07 remain open follow-ups. Neither is a prerequisite for this alpha.

| Slice | Outcome | Depends on |
| --- | --- | --- |
| [P37-S01](https://github.com/ndx-au/ndu/issues/201) | Build the reviewed candidate for all four targets | P36-S03 #200 |
| [P37-S02](https://github.com/ndx-au/ndu/issues/202) | Rehearse candidate installation and recovery | P37-S01 |
| [P37-S03](https://github.com/ndx-au/ndu/issues/203) | Verify physical fleet and compatibility | P37-S01 and P37-S02 |
| [P37-S04](https://github.com/ndx-au/ndu/issues/212) | Skip intermediate samples after a macOS reader stalls | P36-S03 |
| [P37-S05](https://github.com/ndx-au/ndu/issues/213) | Keep the locked Linux daemon below 8 MiB RSS | P36-S03 |
| [P37-S06](https://github.com/ndx-au/ndu/issues/214) | Pin the replacement offline trial kit | P37-S04 and P37-S05 |
| [P37-S07](https://github.com/ndx-au/ndu/issues/218) | Complete private builds and repeat installation checks for all four targets | P37-S06 |

### P38 · Publish the scoped alpha

The maintainer authorized Linux x86-64 and passing macOS builds for alpha.7. Disclose the history change in the release notes and keep Linux ARM64 on alpha.6. Verify the pinned signature, draft digests and public downloads before promoting the catalogue.

| Slice | Outcome | Depends on |
| --- | --- | --- |
| [P38-S01](https://github.com/ndx-au/ndu/issues/219) | Publish and promote alpha.7 for verified targets | P37-S06 and explicit maintainer approval |
| [P38-S02](https://github.com/ndx-au/ndu/issues/224) | Publish the macOS bootstrap patch with the same 27 executables | P38-S01 and [#222](https://github.com/ndx-au/ndu/issues/222) |
