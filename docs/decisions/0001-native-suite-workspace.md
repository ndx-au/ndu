# 0001 · Consolidate the native suite in NDU

Accepted on 15 December 2026. The migration follows the [Sleepi Rust decision](https://github.com/ndx-au/sleepi/blob/main/docs/decisions/0015-rust-runtime.md). The existing repositories remain authoritative until their cutover.

## Why

The installer, providers and consoles repeatedly reconcile independently evolving protocol snapshots, platform checks and release artifacts. One workspace lets a single reviewed change update a contract, its consumers and its compatibility tests together. A shared dependency graph also increases build contention and the impact of an accidental cross-product change.

## Decision

Use ndx-au/ndu as the canonical Cargo workspace after validating the integrated Rust Sleepi release. Keep the suite roadmap at the root. Give each product a literal top-level directory (sleepi, resource-cop, ops-man, ops-mon) with its own roadmap, PRD, progress, decisions, tests and package manifests. Use `map:sleepi` or an exact nested path via ndx-dev-template. Keep independently installable binaries, independent daemon lifetimes, local operation and opt-in mesh. Do not require a resident suite process.

All first-party code entering the workspace must be MIT, without exceptions. Use a root MIT license and inherited MIT package metadata. Inventory provenance and retain contributor permissions and notices before import. The owner approved MIT for Resource Cop on 16 December 2026 and signed commit `63156fb` applies that decision. Preserve historical attribution and required third-party notices. Audit dependencies and bundled assets separately.

Unify on a single exact stable Rust release, edition 2024 and Cargo resolver 3. Use 1.97.1 as the initial candidate, validate all supported targets before adoption, then commit one rust-toolchain.toml including rustfmt and Clippy, one Cargo.lock and workspace.package settings. CI, release builds and workers must use the same pin and locked resolution. Test any lower claimed minimum separately. Upgrade the pin across the suite in one reviewed change.

## Migration sequence and acceptance

1. Record signed source tips, release checksums, licenses and a rollback point. Record the Rust Sleepi alpha cutover and rollback evidence. Keep field qualification scoped to its actual platforms and environments.
2. Rehearse imports under product prefixes with recoverable Git history. Preserve original signed history and tags in source archives. Map source issues, comments, wiki links and evidence by full repository URL. Never reinterpret old issue numbers against NDU.
3. Flatten nested workspaces and reconcile feature flags and platform targets. Prove individual package builds, isolated installs and uninstall, fixture compatibility, then the full workspace and mixed-version fleet. Keep the existing installer paths and user state intact.
4. Extract shared crates only where two consumers demonstrate matching behavior. Start with protocol vectors, telemetry, IPC, CLI conventions, terminal components and test fixtures. Keep service policies and lifecycle effects product-owned.
5. Run product checks for isolated edits and affected dependents for shared changes. Require the full matrix before release. Use one worktree and branch per concurrent writer, with a designated integration writer for shared manifests, lockfile and root state.
6. Verify issue migration, signed releases and cold install, upgrade and rollback. Switch the canonical development location only after operator acceptance. Preserve read-only archives and redirects. Visibility changes and archival require separate approval.

## Build placement

Use the designated Debian VM as the initial build proxy for heavy Rust builds, tests and linking. Queue one job per host with bounded internal Cargo parallelism, memory and scratch. Isolate output by job and revision. When unavailable, queue or defer heavy work and report the blocker. Never silently move it onto the developer host. Native platform qualification still requires appropriate target runners.

The proxy can operate independently of the [parked br-rust proposal](../future/br-rust.md). Provisioning and deployment follow the infrastructure pipeline separately.
