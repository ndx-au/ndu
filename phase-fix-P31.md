# Phase Fix Ledger — P31

- **Phase:** P31 · Installer handoff and diagnostics
- **Pass:** 1
- **Reviewed UTC:** 2026-12-16T14:45:49Z
- **Reviewed revision:** `7fe1ca58990a96569b7b562327cee3711b35d4c5` (local `main`)
- **Verdict:** `NEEDS_FIXES`
- **Summary:** 3 open · 0 verified fixed · 0 regressed

| Slice | Issue | GitHub state | Status | Evidence |
| --- | --- | --- | --- | --- |
| P31-S01 | [#182](https://github.com/ndx-au/ndu/issues/182#issuecomment-7774630645) | Open | Partial | Signed Linux fixture with simulated manager and PTY refusal, binaries-only and standalone controls |
| P31-S02 | [#183](https://github.com/ndx-au/ndu/issues/183#issuecomment-7774630618) | Open | Partial | Linux PTY and observer fixtures for provider readiness and independent observation of a surviving manual broker |
| P31-S03 | [#184](https://github.com/ndx-au/ndu/issues/184#issuecomment-7774630754) | Open | Blocked | Both slices and native integrated gate remain open |

## Pass 2 targeted verification

[Installer and LAN refusal retest](docs/ux/handoff-retest.md) passed both code corrections at `3b3b706`. F01 and F02 remain open for the broader acceptance checks. The original pass below records the reproduction steps.

## Pass 1 findings

- [ ] **F01** (Major) · **P31-S01** · Pass 1. In the reviewed `src/updater.rs`, a normal nonquiet install bypassed the branch that printed doctor, demo and service setup. Retest the change at `3b3b706` with a normal clean PTY install and a binaries-only install, then execute each printed route from both. Finish the noninteractive undecided LAN and signed upgrade and rollback sequences with saved choices and an edited unit.
- [ ] **F02** (Major) · **P31-S02** · Pass 1. In the reviewed `src/cli/mesh_setup.rs::report`, a saved current LAN refusal with no peers fell through to generic no-peer guidance while tailnet was unavailable. Retest the change at `3b3b706` by denying an identified LAN under an automatic broker and checking that `ndu mesh status --json` explains the reason and relevant control. Finish the human and JSON matrix spanning doctor, mesh status, mesh peers and both viewers, cross-checking against observed process, socket, scope and sample age and counts.
- [ ] **F03** (Blocker) · **P31-S03** · Pass 1. Finish native Linux and macOS installed checks with pinned package hashes and independent process, scope and provider observations. Run the same assertions against a missing handoff binary, healthy install with a missing provider, wrong scope or readiness and stale-as-live. Follow [installer retest](docs/ux/installer-retest.md) and [viewer acceptance](docs/ux/viewer-acceptance.md) for starting fixtures.

## Exit gate and controls

| Gate | Passing evidence | Control | Remaining |
| --- | --- | --- | --- |
| Handoff and transitions | Piped bootstrap at signed `8b1b97c` read refusal from the controlling terminal. Earlier fixture covered binary-only, standalone and rollback with simulated managers. | Binaries-only made no manager changes. | Every route, native homes, transitions and missing command control |
| Diagnostic agreement | Real Linux observed sockets and test namespace TCP connectivity corroborated automatic opt-out and manual process survival. Synthetic provider stubs exercised unavailable and stale states. | Viewer controls rejected stale data presented as fresh. | Cross-entry-point matrix and integrated mismatch controls |

`sh -n install.sh`, `shellcheck install.sh` and `python3 -B scripts/test_dev_utils.py` passed in private scratch. The Python suite ran 25 tests.

## Pass 3 package verification

The [package route trial](docs/ux/package-routes.md) exercised the three printed commands in both installation modes. Doctor and demo passed. Update reported offline DNS failure. An edited Resource Cop unit caused an update to switch releases before returning an error on `296d959`. The second fix pass added a preflight at `0cbebef`. The [workspace regression](https://github.com/ndx-au/ndu/actions/runs/49831354530) and independent signed fixture retest both passed. The active release and edited unit remained unchanged. Restoring the unit permitted update and rollback.

Keep F01–F03 open for native managers, changed executable versions, online update, retained choices and the diagnostic matrix. This exhausts the two fix passes for P31.
