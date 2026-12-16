---
name: ndu-ops-mon
description: Collect or compare local and configured SSH host metrics, validate NDU host profiles, or operate the Ops Mon terminal dashboard.
---

# Ops Mon

Use `ops-mon --help` to confirm supported flags. Use `ops-mon --sample-all` for structured local plus configured host monitoring. The default is `${XDG_CONFIG_HOME:-$HOME/.config}/ndu/hosts.json`, with a local-only result if it is absent. Pass `--config FILE` for a specific profile, including a named file under the operator's profiles directory. Use `ops-mon --sample` for local-only JSON when supported. These commands can work without the NDU installer or meshd.

Use the [v1 profile and result notes](references/profiles-and-results.md) when configuring hosts, comparing snapshots or rendering a fleet result. Validate changes with `ops-mon --check --config FILE` before use. Keep an unrecognized CLI flag, invalid config and a timed-out endpoint distinct. If both sample flags are unsupported, report the installed limitation and use other explicitly scoped read-only observations if useful. Do not launch an interactive dashboard to scrape JSON.

For an interactive dashboard, check `ops-mon --help`. Versions offering `--standalone` participate in Mesh automatically. Run `ops-mon` to switch from local diagnostics to the fleet when live peers report. Use `ops-mon --standalone` for a local session. In a profile, explicit `"mesh": false` disables automatic participation. Use `ndu mesh peers --json` to distinguish discovery from reporting when supported. Older versions may require explicit `--mesh`. Keep routine one-shot samples passive.

For a missing remote card, compare mesh status and peer freshness on each approved endpoint. Check source sampling before blaming connectivity. LAN discovery uses UDP 5353 independently of TCP 43111 telemetry. WSL 2 NAT may limit either path. Report uncertainty when only the viewer is observable.
