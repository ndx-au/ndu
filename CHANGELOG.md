# Changes

## v0.1.0-alpha.7 (unreleased)

Passive dashboards can read a permitted running broker. Standalone mode remains local. Agent inspection reports pressure and gaps without launching viewers or submitting work. Linux Resource Cop samples process-group RSS when a user scope is unavailable. Sampling can miss brief allocations and count shared pages more than once. See [qualification](docs/alpha-7.md) for limits.

On Linux, `rcop incidents --history --json` now returns exit 0 with `status=no_recorded_data` and an empty record list for a missing journal. Alpha.6 returned exit 1. Check the status before interpreting the result. Agent inspection returns partial coverage (3), and corrupt history still fails (1). See the [compatibility replay](docs/ux/alpha-7-trials.md).

## v0.1.0-alpha.6

The bootstrap and native installer report progress during long steps, show service locations and offer agent skills and persistent local meshd from a piped terminal session. Unattended updates retain quiet mode. Sleepi initializes its missing default configuration on first use and continues startup.

## v0.1.0-alpha.5

The public distribution brings the four products together under one release. It adds anonymous installation, signed release metadata, the ndu lifecycle commands, seven optional agent skills and one-shot fleet sampling.

## v0.1.0-alpha.4

The native installer and Rust Sleepi replaced the earlier Python distribution. Use the current bootstrap to migrate from this historical release.
