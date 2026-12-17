# First-use trial of NDU alpha.6

I tried to answer three questions as a developer opening NDU for the first time. What is using my workstation? What happened earlier? Why is a service awake, asleep, or waiting?

I used the public Linux x86-64 installer in an isolated home and tested the released binaries before consulting source. The install used `--binaries-only`. I started no daemons and made no remote changes. The process view read local Linux process data. The Ops Man demo and its exported archive provide the example workload, service, and incident data below. Ops Mon was outside this trial.

## Install and orient

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh -s -- --binaries-only
export PATH="$HOME/.local/bin:$PATH"
ndu version
ndu doctor
```

The installer selected `v0.1.0-alpha.6`, verified the signed manifest and file checksums, linked the commands, printed the PATH instruction, and reported `Service setup skipped`. The command version was `ndu 0.2.0`, while the suite release was `0.1.0-alpha.6`. The explicit suite release line made that distinction clear.

`ndu doctor` exited 0 with `NDU installation checks passed`, followed by a missing Sleepi configuration and absent Sleepi and Resource Cop sockets. Installation had succeeded. Provider-dependent tasks still needed setup. `ndu --help` listed maintenance commands and a wiki, so I opened each component's help to find the usable read-only commands. Setting an isolated, mode-0700 `XDG_RUNTIME_DIR` made the Resource Cop failure more specific, changing the message from an unset runtime directory to a missing daemon socket.

## Find what's busy

`rcop status` exited 1 because the daemon was offline. `rcop processes` still exited 0 and ranked groups by memory impact, with instance counts and an RSS + swap breakdown. I could identify the largest memory groups immediately. The long list included a multiline command and had no top-N option in help. Its sampling option describes CPU sampling for idle detection, and its JSON group fields include memory totals and idle PIDs. I had a memory answer and still lacked a current CPU ranking from that command.

`ops-man resources` returned JSON and exited 4 with no resources observation. In an interactive PTY, `ops-man tui --fixture demo --no-color` opened a read-only overview with elevated pressure, 3.0 GiB free of 16.0 GiB, and zero free build slots. `4` opens Workloads, and the overview already put the demo's 4.0 GiB compile row beside the recent events. In the regular local TUI, pressure and workload panels showed unavailable data. `6` opened Diagnostics, which told me to check the installation or endpoint and press `r` to retry. A command to distinguish a missing provider from missing data, plus the known working demo command, would have given me a next step.

## Investigate what happened earlier

`rcop incidents` needed the daemon. `rcop incidents --history` and `rcop incidents --history --previous-boot` both exited 1 with `cannot read incident history: No such file or directory (os error 2)`. The message omitted the searched path and whether a fresh install is expected to have history. Live `ops-man events` also had no available events.

```sh
ops-man events --fixture demo --export --json > incident.json
ops-man events --replay incident.json --entity indexer
ops-man tui --replay incident.json --no-color
```

The archive restored both demo events in the TUI at 80×24 and opened Events directly. On the demo's Events view, `Enter` on `r1` showed the reason, entity, source, raw timestamp, and `Order UNCERTAIN` with `unknown_boot`. That gave me a plausible line of investigation while keeping the link between build pressure and service waiting unconfirmed. `?` opened contextual help and `q` exited cleanly. On replay, `--id indexer` silently returned zero results, `--entity indexer` and `--id s1` each returned the expected event. Top-level help calls out an “exact ID” without saying that Events uses an event ID. The archive preserves the events, and its Overview and Services tabs showed unavailable provider data. An explicit events-only label would explain that boundary.

## Understand service states

`sleepi status` gave a concrete next step when config was missing. `sleepi init --guide` explained the sequence, and `sleepi init` created the starter config and demo service files. With the daemon still stopped, these reads produced three different answers:

| Command | Result |
| --- | --- |
| `sleepi --check` | Offline observation with `decision: defer` and `Service is active now.` |
| `sleepi status` | The demo service was `unreachable`, with reason `daemon unreachable`. |
| `sleepi summary` | `{"providers":{},"version":1}`. |

The first result initially sounded like live service health. The `observation_source: offline` field was the clue that the idle probe and runtime state were different checks. Ops Man's live Services output retained the configured service row as `unreachable`, a useful distinction from asleep. In the read-only demo, `3` showed `cache` awake due to active requests, `indexer` waiting for build capacity, and `preview` asleep after its idle interval. From the overview, `Enter` drilled into `indexer` and showed waiting, readiness false, and the reason. `ops-man tui --help` exited 2 with generic invocation guidance. The running TUI's key hints made up for that once I reached it.

## Ratings

| Journey | Rating | Why |
| --- | --- | --- |
| Install and orient | 3/5 | Verified install and a clear PATH step. The handoff did not tell me which tasks would work immediately. |
| Find what's busy | 3/5 | Resource Cop gives a useful daemon-free memory ranking. Finding it took a detour, and current CPU attribution stayed open. |
| Investigate earlier incidents | 3/5 | Export, replay, and uncertainty evidence worked on the demo. Missing local history and a filter using the wrong kind of ID were hard to diagnose. |
| Understand service states | 3/5 | Sleepi guided me to setup, and the TUI made the states legible. The offline check and runtime views needed interpretation. |

## Priorities and acceptance checks

| Priority | Change | Proposed acceptance check |
| --- | --- | --- |
| P1 | Give a binaries-only install three runnable next steps for inspection, demo, and provider setup. Distinguish installation health from provider readiness in `ndu doctor` and Ops Man diagnostics. | In a clean Linux home, install binaries only and follow the printed commands. Identify the version, open a labeled read-only demo, obtain the local memory ranking, and see a specific reason and next command for every unavailable provider. |
| P1 | Explain missing incident history and make event versus entity filtering explicit. Show the archive's events-only scope on replay. | In a clean home, offline history reports the effective path and explains no recorded data. Export the demo and verify `--id s1` and `--entity indexer` match the same row. At 80×24, replay opens Events with both rows and preserves uncertain ordering in detail. |
| P1 | Label Sleepi check results as offline idle decisions and show operator reachability consistently. | Run `sleepi init` without starting a daemon. Check output identifies its offline basis, and status and summary clearly report the unavailable operator endpoint. The Ops Man Services view keeps a configured service visibly unreachable. |
| P2 | Provide a concise memory view and make the route to CPU attribution clear. | With no Resource Cop daemon, the first-use command returns at most the requested number of memory groups, safely fits multiline command text to a row, and labels RSS + swap. Help explains where to get current CPU attribution and any prerequisites. |
