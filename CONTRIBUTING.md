# Contributing

Start with the [development guide](README.md#developing-the-workspace). Use the pinned Rust toolchain and committed lockfile. Run the affected package tests, formatting checks and Clippy. Include a regression test and describe platform coverage in your pull request. Use fictional hosts and redact local paths and service identifiers from examples. Never include credentials or private diagnostic captures.

[Contributor build and publication policy](docs/private-builds.md)

## Usability trials

Use the project-only [ndu-ux-trial skill](.agents/skills/ndu-ux-trial/SKILL.md) to evaluate a shipped build. Example request for an independent evaluator:

> Run $ndu-ux-trial on Ops Mon. I have one terminal pane while a build is running. Can I tell whether pressure is getting worse? Compare with a monitor already on the system. Document the first point where the display leaves the decision unclear.

Read [previous trials](docs/ux/README.md) after the first pass to avoid priming the evaluator.
