# Ops Mon first-use trial

**Operator question.** Why is my Linux machine busy, what is doing it, and is it getting worse?

**Tested release.** The public NDU alpha installer selected `v0.1.0-alpha.6` for Linux x86-64 and verified the release manifest and binaries. `ops-mon --version` reported `ops-mon 0.1.0`. I installed with an isolated home and `--binaries-only` and exercised the local dashboard in xterm-compatible PTYs at 80×24 and 132×42. The trial used the host's existing activity. This covers one local host and keyboard navigation.

## First-use journey

1. The installer identified the bin directory and suggested adding it to PATH. I used the full path immediately. `ndu --help` showed suite-management commands. `ops-mon --help` identified bare `ops-mon` as the local monitor. [Public NDU installer](https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh)
2. The dashboard opened directly on the local host, with CPU, memory, swap, root filesystem usage, 10-second I/O stall and one-minute load. The first captured screen showed `cpu ?` beside an `OK` host and a sample age. CPU became numeric on a later refresh. The bars helped scan current readings. I had to wait to see what the question mark meant in practice.
3. I followed `Enter focus` looking for more detail. The heading changed from `GRID 1/1 p1/1` to `FOCUS 1/1` on both terminals. The same six rows filled a single host card, with unused vertical space at both sizes. `Tab` showed a temporary `? help` notice, Right showed `1 host`, and Down and `j` showed `All fit`. The help described host selection and scrolling. The one-host dashboard has no additional diagnostic pane to visit.
4. I used `?` for help and Esc to close it. Esc or Enter returned from focus. `s` and `g` switched between slideshow and grid. `b` toggled bars, `f` toggled the footer, and `q` exited normally. The footer advertised `Space pause` in each view. Space gave transient feedback such as `Focus` or `Grid`, while the local samples kept updating. A post-trial code check confirmed that Space is designed to pause rotation in a slideshow with multiple hosts.
5. I captured three consecutive focused CPU readings about five seconds apart, from 24.91% to 13.78% to 19.37%. Each screen displayed only that moment's value. The documented `--sample` command gave one JSON object with aggregate metrics, including network-rate and memory-pressure fields. Both paths left the source of the activity unidentified.

### Screen evidence

Cropped PTY text from 80×24. Ellipses mark omitted columns or rows. Host capacity figures are omitted.

```text
NDU · OPS MON                       … GRID 1/1 p1/1
│>1 local                           …         OK 2s│
│  cpu               ?              …
│  mem                              …
│  swap                             …
│  /                                …
│  io stall10s                      …
│  load 1m                          …
h/l host  j/k scroll  g grid  s slides  Space pause  Enter focus  ? help  q quit
```

Cropped text from 132×42 after Enter, before the next CPU sample. The rows and footer were the same as in grid.

```text
NDU · OPS MON                       …     FOCUS 1/1
│>1 local                           …         OK 2s│
│  cpu               ?              …
```

### Ratings

| Task | Rating | Reason |
| --- | --- | --- |
| Install and open the local view | 5/5 | The verified binaries-only install named both the command and PATH location. The executable's help gave a direct local entry point. |
| Identify which resource is busy now | 3/5 | The initial view surfaced several useful aggregates. The CPU placeholder and compact I/O label required interpretation, and the dashboard showed only six default metrics. |
| Identify what is doing it | 1/5 | Focus offered no workload or process attribution. |
| Tell whether it is getting worse | 1/5 | The operator had to compare live readings from memory. The sample age helped judge freshness. |
| Navigate and recover | 3/5 | Help, mode switching and quit worked. Focus did not add detail for a single host, and the pause hint promised an action unavailable in the tested modes. |

## Priorities and acceptance checks

Reproduce from a disposable local home with the public release.

```sh
curl -fsSL https://raw.githubusercontent.com/ndx-au/ndu/main/install.sh | sh -s -- --binaries-only
"$HOME/.local/bin/ops-mon" --help
"$HOME/.local/bin/ops-mon"
```

| Priority | Observed problem and reproduction | Acceptance check |
| --- | --- | --- |
| 1 | **Activity has no attribution.** Launch bare `ops-mon`, press Enter and compare the rows to grid. Both views show host aggregates only. This is a gap for the operator's task. | With a bounded, recognizable local CPU workload in a disposable test environment, a supported read-only diagnostic path identifies the workload and metric. If Ops Mon stays a host summary, the UI explains the scope and gives the operator a concrete next diagnostic step. |
| 2 | **Changing readings lack history.** Observe CPU or I/O across three refreshes in focused view. The values update in place. | Replay a controlled rise, hold and fall. At 80×24 and 132×42, an operator can identify the direction and the observation window from visible recent readings or a trend. Until an initial CPU rate is ready, the UI gives a clear reason for the placeholder. |
| 3 | **Keys promise more than the one-host view offers.** In grid, focus and one-host slideshow, read the footer and press Space. Press Enter in grid and compare the card before and after. | Show mode-aware help and footer text. Describe Enter as host focus and show the return shortcut in focus. Describe Space as pausing slide rotation and expose it when that action is available. With a simulated two-host profile, verify that Space stops rotation while samples continue, and that a second press resumes rotation. |
