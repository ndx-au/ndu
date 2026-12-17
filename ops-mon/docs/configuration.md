# Ops Mon profiles

A profile is one UTF-8 JSON object. Save this example as `desk.json` to monitor the local machine with a custom metric order and a memory threshold.

```json
{
  "version": 1,
  "metrics": ["memory", "cpu", "disk", "networkRx", "networkTx"],
  "thresholds": {"memory": {"warn": 80, "critical": 95}},
  "hosts": [{"id": "desk", "local": true}]
}
```

```sh
ops-mon --check --config desk.json
ops-mon --config desk.json
```

A successful check prints the view, host count and refresh interval and returns 0. Invalid input returns 2. Look for a filename and a path like `$.hosts[1].id` (the second host). There is no fallback after a file error. Validation never starts the display or polls hosts, so it cannot confirm SSH access or that a mount exists.

The [v1 schema](../schema/profile-v1.json) remains unchanged. Use it in your editor, then run `--check` for the additional rules below. Keys and choices are case-sensitive. Omit optional keys to use defaults. Unknown keys, duplicate keys, comments, trailing commas and `null` values are invalid.

## Profile fields

Only `version` and `hosts` are required. All time settings use whole seconds. Ranges include both endpoints.

| Field | Default | Meaning |
| --- | --- | --- |
| `version` | Required | Number `1` |
| `hosts` | Required | Array of 1–64 [host entries](#host-entries) in display order |
| `$schema` | Omitted | Optional editor reference string. Ops Mon ignores it and never fetches a schema |
| `title` | `OPS MON` | Title in the top row, subject to the label rules below |
| `metrics` | `["cpu","memory","swap","disk","ioPressure","load"]` | Nonempty ordered array of unique [metric names](#metrics) |
| `thresholds` | `{}` | Percentage limits applied to all hosts showing that metric |
| `refreshSeconds` | `5` | 1–300 between poll starts for each host when capacity permits |
| `timeoutSeconds` | `3` | 1–30 per SSH query or local filesystem probe |
| `staleSeconds` | `20` | 2–3600, strictly greater than **both** refresh and timeout |
| `parallelism` | `4` | 1–16 concurrent polls across local and SSH hosts |
| `mode` | `grid` | `grid` compares hosts, `slideshow` rotates through one full-screen host at a time |
| `columns` | `0` | Automatic at 0, otherwise an integer upper limit of 1–8 grid columns |
| `slideSeconds` | `10` | 2–3600 per slide, including offline hosts |
| `theme` | `auto` | `auto` uses the dark alert palette. Choose `dark`, `light` or `mono` explicitly. Setting `NO_COLOR` suppresses color in any theme |
| `glyphs` | `auto` | `auto` selects Unicode for a UTF locale. Force `ascii` or `unicode` as needed. ASCII substitutes `?` for non-ASCII title and label characters |
| `bars` | `true` | Boolean. Show bars for percentages where space permits |
| `borders` | `true` | Boolean. Draw pane borders when readings fit |
| `footer` | `true` | Boolean. Show key hints. Host status remains visible when hidden |
| `mesh` | Automatic for interactive monitoring | Boolean. Use `false` to suppress mesh observation for this profile. Use `true` to request it explicitly. |

All hosts refresh even when hidden or paused. Workers visit due hosts in turn, allow one active poll per entry and skip missed polls. A poll that runs past its interval gets another interval after completion. If several slow hosts share few workers, allow for queue time when choosing the stale limit.

## Host entries

Use exactly one source per entry. For example, this profile compares a local pane with an existing SSH alias. Replace the fictional alias, mount and interface before use.

```json
{
  "version": 1,
  "hosts": [
    {"id": "desk", "local": true},
    {
      "id": "build-a",
      "label": "Builder",
      "ssh": "builder-a",
      "mount": "/work",
      "interface": "eth0",
      "metrics": ["disk", "networkRx", "networkTx"]
    }
  ]
}
```

| Field | Rule |
| --- | --- |
| `id` | Required unique identifier. Array position determines display order |
| `local` | Use `true` for this Linux machine. Omit for SSH |
| `ssh` | Existing SSH alias, using the identifier rules. Omit for local |
| `label` | Defaults to `id`. Labels may repeat. Position numbers distinguish them and `~` marks truncation |
| `metrics` | Replaces the entire profile list for this host. Same nonempty, unique rules |
| `mount` | Defaults to `/`. Exact absolute mount point using ASCII letters, digits, `/`, `.`, `_` and `-`. No `..` components |
| `interface` | Exact network interface identifier. Omit to sum all interfaces except `lo` |

Identifiers are 1–63 ASCII characters. Start with a letter or digit and continue with letters, digits, `.`, `_` or `-`. Labels and titles must contain 1–64 printable characters with visible content. Blank or invisible-only strings, controls, line separators and bidirectional overrides or isolates are rejected.

## Metrics

| JSON name | Reading |
| --- | --- |
| `cpu` | Busy percentage between samples, excluding idle and I/O wait. Guest time counts once |
| `memory` | Used percentage from total minus Linux MemAvailable |
| `swap` | Used percentage from total minus free swap. `off` means no swap configured |
| `disk` | Used blocks divided by total blocks on the exact mount. Reserved space can make this differ from the percentage printed by df |
| `ioPressure` | I/O stall percentage, Linux PSI `some avg10` over ten seconds |
| `memoryPressure` | Memory stall percentage, Linux PSI `some avg10` over ten seconds |
| `load` | One-minute load average |
| `uptime` | Elapsed days, hours and minutes since boot |
| `networkRx` / `networkTx` | Received / transmitted bytes per second between samples |

Memory, swap and disk include used/total sizes when space allows. Sizes and rates use IEC units such as KiB and MiB. A numeric zero is a measured zero. A dash pair (`--`) means unavailable. A question mark (`?`) means the rate or percentage needs a baseline. This can happen on the first poll, after reboot or after a counter reset. A changed interface set also resets network rates.

Thresholds are optional for the first six metrics in the table. Each configured metric needs both numbers, with `0 ≤ warn < critical ≤ 100`. At or above `warn`, the row shows `!`. At or above `critical`, it shows `!!`. Ops Mon compares the underlying reading before display rounding. Only current readings with configured cutoffs receive these marks.

## Status and troubleshooting

The age in seconds measures time since the last good sample. `OK` indicates freshness, regardless of metric thresholds.

| Status | Meaning |
| --- | --- |
| `WAIT` | No result yet |
| `OFFLINE` | A poll failed before any successful sample |
| `OK` | Current sample |
| `FAILED` | Poll failed. The pane retains the last readings and their age |
| `STALE` | Age reached the stale limit. Treat retained readings as historical |
| `BACK` | First successful sample after failure |

- **SSH host stays offline.** Check the alias, existing host trust and noninteractive authentication for the user running Ops Mon. Keep credentials and commands out of JSON. Ops Mon invokes OpenSSH once per remote poll with strict host verification, no prompts, forwarding or host-key updates. It runs a [fixed read-only query](decisions/0001-ssh.md) requiring Linux procfs, a POSIX shell, `head`, `cat` and `df -aPk`. Slow filesystems can cause a timeout. Malformed replies and replies over 256 KiB fail the poll.
- **A single metric shows `--`.** Check the exact mount point and interface name. A subdirectory does not select its parent volume. Missing PSI support leaves stall readings unavailable. Local disk checks run a short-lived copy of the same executable through `/proc/self/exe`. A timed-out local probe leaves other local readings available.
- **The screen is crowded.** Put important metrics first, hide the footer with `f`, or press Enter to inspect the selected host. Use the [keyboard reference](../README.md#keyboard) to navigate.

`--standalone` accepts a local-only profile. An explicit `"mesh": true` conflicts with `--standalone`, and `"mesh": false` conflicts with `--mesh`. The environment and user marker opt-outs also apply to `--mesh`. A profile keeps its configured mode and host order by default. Live mesh cards follow the configured hosts.
