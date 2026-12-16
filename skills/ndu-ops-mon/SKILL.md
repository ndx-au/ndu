---
name: ndu-ops-mon
description: Collect or compare local and configured SSH host metrics, validate NDU host profiles, or operate the Ops Mon terminal dashboard.
---

# Ops Mon

Use `ops-mon --help` to confirm supported flags. Use `ops-mon --sample-all` for structured local plus configured host monitoring. The default is `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/hosts.json`, with a local-only result if it is absent. Pass `--config FILE` for a specific profile, including a named file under the operator's profiles directory. Use `ops-mon --sample` for local-only JSON when supported. These commands can work without the NDU installer or meshd.

Use the [v1 profile and result notes](references/profiles-and-results.md) when configuring hosts, comparing snapshots or rendering a fleet result. Validate changes with `ops-mon --check --config FILE` before use. Keep an unrecognized CLI flag, invalid config and a timed-out endpoint distinct. If both sample flags are unsupported, report the installed limitation and use other explicitly scoped read-only observations if useful. Do not launch an interactive dashboard to scrape JSON.

The terminal dashboard is `ops-mon` for the built-in local display, or `ops-mon --config FILE` for a profile. For intentional mesh viewing use `ops-mon --mesh` with an established mesh configuration. Fleet sampling uses configured SSH, with mesh confined to its explicit dashboard mode. Keep default observations passive and use only approved aliases.
