# NDX developer utilities manuals

Use the [installer manual](ndx-dev-utils.md) and [NDU wiki](https://github.com/ndx-au/ndu/wiki). All new binaries come from [NDU releases](https://github.com/ndx-au/ndu/releases). No GitHub account is needed.

## Historical alpha.3 references

These original component manuals and releases are retained for migration research only.

| Component | Manual | Published version |
| --- | --- | --- |
| Resource Cop | [Wiki](https://github.com/ndx-au/resource-cop/wiki) | [v0.1.0-alpha.3](https://github.com/ndx-au/resource-cop/releases/tag/v0.1.0-alpha.3) |
| Sleepi | [Wiki](https://github.com/ndx-au/sleepi/wiki) | [v0.1.0-alpha.3](https://github.com/ndx-au/sleepi/releases/tag/v0.1.0-alpha.3) |
| Ops Man | [Wiki](https://github.com/ndx-au/ops-man/wiki) | [v0.1.0-alpha.3](https://github.com/ndx-au/ops-man/releases/tag/v0.1.0-alpha.3) |
| Ops Mon | [Wiki](https://github.com/ndx-au/ops-mon/wiki) | [v0.1.0-alpha.3](https://github.com/ndx-au/ops-mon/releases/tag/v0.1.0-alpha.3) |

Use the documented access for each repository. An authenticated GitHub development checkout may have features that the published release lacks. [Project requirements](../PRD.md) and the [roadmap](../ROADMAP.md) describe upcoming changes.

## CLI conventions

- For NDU, use `--help` to see accepted options. Usage errors go to stderr, return exit code 2, and point to documentation. Component manuals describe their own supported options and exit codes.
- For commands that emit machine output, keep JSON and protocol frames free of graphics and control sequences. Send action failures to stderr. The NDU installer's `--quiet` suppresses successful install and refresh output.
- In the development installers, `--plain` suppresses the terminal mark. `NO_COLOR` selects the ASCII mark and output redirection suppresses the mark. [Terminal assets and behavior](../branding/README.md)
- Review replacement details before consenting. If installation is noninteractive, use the documented explicit replacement flag only when overwriting the listed commands is intended. [Installer recovery and removal](ndx-dev-utils.md#refresh-and-remove)

## Verify navigation

Run `python3 -B scripts/check_manual_links.py` from the repository root for local paths and release pins. For an authenticated read-only check, run `python3 -B scripts/check_manual_links.py --published` with GitHub CLI and Git access to all five repositories. Cloned wiki snapshots use the configured temporary directory. The checker records the release tags and wiki revisions it resolves. Send corrections to the [wiki maintainer](neon.md).
