# Alpha.7 qualification

**[Published prerelease](https://github.com/ndx-au/ndu/releases/tag/v0.1.0-alpha.7)** for Linux x86-64 and macOS on Apple Silicon and Intel from `4ee5b2f`. The release label applies to the suite. Workspace versions remain 0.2.0 for ndx-dev-utils and 0.1.0 for the viewers, Sleepi, Resource Cop and observation library. The maintainer accepted the [incident history change](https://github.com/ndx-au/ndu/issues/153) for this alpha. Absent journals now report `no_recorded_data` with exit 0. Physical trials and Linux ARM64 are follow-ups.

## Historical replacement trial candidate

The [reviewed source](https://github.com/ndx-au/ndu/commit/ec3bce9ec9c0fd1a81567bc8b4b39f524f9bbdb3) includes the macOS reader and Linux memory fixes. The [offline kit](https://github.com/ndx-au/ndu/issues/214) contains nine unsigned executables for each of Linux x86-64 and Darwin ARM64. Its private inventory SHA-256 is `0bafeb762c0761b4093d6c3adafdfe15b43656bc2776bb19b8e54b6b23f95621`. Use the [trial protocol](ux/alpha-7-trials.md) with the independently trusted pin. The second Linux x86-64 build on WSL2 supplied a separate test result.

At trial time the [four-target gate](https://github.com/ndx-au/ndu/issues/218) still needed Linux ARM64 and Darwin x86-64. [Physical qualification](https://github.com/ndx-au/ndu/issues/203) has zero verified cycles. Earlier results below apply only to their recorded revisions.

## Original candidate

The candidate includes the 55 commits on the M7 candidate line above origin/main at 1b2145d, four pressure-console commits through ef10dcd and the fallback integration at 7a24da4. The M7 line includes installer and provider lifecycle, network discovery, terminal and platform changes. Its hosted checks do not qualify this revision. The distribution manifest already changed after tagging alpha.6 to pin that release. Compare new work with d6e7612.

Retain standalone operation, legacy machine streams and older installs. Verify upgrades from alpha.4 and alpha.6, rollback and removal. Open qualifications include mixed versions, physical LAN and tailnet observations and native platform behavior. See [viewer policy](decisions/0006-passive-viewers.md).

## Resource Cop fallback

On Linux the guard samples leader RSS roughly every 5 ms and group RSS every fifth tick, plus scan time. It waits for surviving group members before releasing the lease. A sustained aggregate above the ceiling triggers group termination and exit 137. A high event counts an upward crossing. The compatibility field `oom_killed` includes a guard termination. Check `memory_guard` for `sampled_group_rss`, `cgroup`, `job_object` or `unobserved` before attributing the event. Unobserved peak zero supplies no memory evidence.

Brief spikes, unreadable processes and children leaving the group can escape sampling. RSS can double-count shared pages. Group scans cost more with larger process tables. A background member remaining in the group can delay completion. Native user scopes and other operating systems require separate qualification.

## Linux replay

Rust 1.97.1 on x86-64, isolated homes, private runtime and Cargo paths. Product revision 7d019fc and terminal harness 29c54a0. Tests use disposable services. The release channel remains unchanged.

| Check | Before | Replay |
| --- | --- | --- |
| Launcher with two workers, 56 MiB cap | Exited successfully in 39 ms before workers allocated | Exit 137 whether the launcher waits or exits first. Each worker requested 32 MiB after 150 ms. |
| High crossings | A leader-only sample reset group pressure | One continuous high event. Five runs of the four CLI cases plus the stress harness passed. |
| Fresh admission | A missing age could raise a denial | Online 120 ms denial retained. Null and 10,000 ms excluded. |
| Human guidance | Custom config failure could suggest the default config. Invalid multi-host read suggested another invalid read. | Explicit file validation and one-shot help respectively. Independent short PTY checks improved from 56/60 to 60/60 after draining queued output. |
| Tray fixture and adapter lifetime | Concurrent test saw a busy executable. Process-wide descriptors grew from 6 to 8. | Use an existing executable and a fresh test process. An intentional leaked file in a disposable source copy failed at 4 to 5 descriptors. |

Seven runs each of bare `sleep .25` and `rcop run --profile test --ram 64M --report-json -- sleep .25` during concurrent compilation gave median wall times of 255.8 and 319.5 ms and child CPU times of 1.4 and 85.5 ms. Python monotonic timing and RUSAGE_CHILDREN include CLI startup and scope probing, excluding the separately running daemon. This cost warrants follow-up on hosts with many processes.

In tmux 3.5a with NO_COLOR, one local and eight synthetic SSH readings, all four displays (120×36, 80×24, 40×12, 24×8) pinned 31% memory PSI on linker. Hiding guidance kept the alert and restoring guidance then pressing p removed the pin. Standalone showed only the local host. One `ndu --agent` response took 1,792 o200k_base tokens versus 2,063 for combined stdout and stderr of six legacy calls on that fixture. The calls used Ops Mon sample-all, Ops Man status, Resource Cop snapshot, Sleepi status, meshd status and NDU doctor with JSON where supported. Six synthetic remotes measured zero and one was unavailable. No remote worker or live network was exercised by the fixture.

The coordinator paired with digest-checked alpha.6 Linux siblings returned 3 with a local sample and an unsupported group probe. Pairing only the alpha.4 broker with this coordinator correctly marked absent tools. These are mixed binary checks, separate from full upgrades. Comparing alpha.6 and this candidate revealed an inherited [history change](https://github.com/ndx-au/ndu/issues/153). A missing journal now yields `no_recorded_data` and exit 0 where alpha.6 returned an error and exit 1. Consumers must inspect status. This difference requires explicit release review.

## Verification commands

Use independent temporary homes, runtime directories, build outputs and stub service managers. Finish each Cargo invocation before rebuilding the same targets. The workspace, ingress and package tests compare binary digests. Set BIN to a fixed copy of the workspace debug binaries, WORKER to the ndu-build checkout at 8ba04caf8a3bc743480568ddb2bb5565469e65d4 and WORKER_BIN to its separately built debug executable.

```sh
cargo build --workspace --bins --locked
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked
cargo test --workspace --locked --no-fail-fast
RUST_TEST_THREADS=1 cargo test --workspace --locked --no-fail-fast
for p in ndx-dev-utils ops-man ops-mon rcop resource-copd sleepi
do
    cargo build --locked -p "$p"
done
NDU_TEST_RUST_BIN="$BIN/ndx-dev-utils" python3 -B scripts/test_dev_utils.py
python3 -B scripts/test_skills.py
python3 -B scripts/test_pressure_console.py "$BIN"
python3 -B scripts/test_build_ssh.py "$BIN/ndx-dev-utils" "$WORKER" "$WORKER_BIN"
python3 -B scripts/test_rcop_ingress.py "$BIN/meshd" "$BIN/resource-copd" "$BIN/rcop"
python3 -B scripts/check_manual_links.py
python3 -B scripts/test_beta_evidence.py
sh -n install.sh
shellcheck install.sh
```

Both final Cargo suites passed 373 tests, failed zero and ignored three. Two require disposable network namespaces and one exports a fixture. Earlier parallel results were 371/2/3. An intermediate serialized run passed 372 with one failure after a simultaneous single-package rebuild changed the installer digest. The installer rejected staging. Replaying after all individual builds finished passed. The build, format, check, lint and shell commands succeeded with six existing vendored crossterm warnings. Installer tests passed 25/25, skill catalog 4/4 and pressure console 13/13 including seven extracted skill commands. SSH loopback, ingress, manual link and local installer evidence scripts passed.

The fallback test exercises bounded allocations with an isolated daemon. The user-manager test can skip when the manager is absent. Do not infer native cgroup enforcement or real fleet resilience from these counts.

## Hosted review at dea566b

**Hold release.** [Draft PR 204](https://github.com/ndx-au/ndu/pull/204) has 44 passing checks at dea566bc997cd7e8756dadaeba5e23b674bcea74. The first hosted run at 921f1b0 exposed an Ops Mon hang during shutdown with paused output, obsolete compact-view and broker-startup expectations, non-Unix dispatch compilation errors and a debug RSS breach. See [corrections and controls](https://github.com/ndx-au/ndu/issues/201). Repeating both full Cargo suites after the corrections gave 373/0/3 each.

The [artifact run](https://github.com/ndx-au/ndu/actions/runs/49923531434) succeeded across all five products and four targets. The [archive](https://github.com/ndx-au/ndu/actions/runs/49923531434/artifacts/17058885533) SHA-256 was `fc293c649b85b67bd6daac55c686954b9863d71dc2fe6ec8ceabe2cd9478a189`. All 42 digests and 36 native executables verified. An edited macOS ARM64 executable failed verification. Both Linux targets require glibc 2.39.

All nine assembled Linux x86-64 binaries matched those used in [lifecycle tests](https://github.com/ndx-au/ndu/issues/202). Clean installation, alpha.4 and alpha.6 upgrades, both rollbacks, damaged input rejection and removal passed with isolated homes and disposable fixture trust. The hosted installer passed 25 checks and the console passed 13. These runs used no custodian key.

[Physical qualification](https://github.com/ndx-au/ndu/issues/203) still requires approved four-participant LAN and tailnet trials, ten cycles over twelve directed pairs on each network, native evidence and a decision on the incident-history compatibility change. Keep P33 follow-ups open. There is no release, promotion or deployment authorization.
