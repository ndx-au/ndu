# Terminal qualification

Linux release build (M3 · P07), tested 2026-12-15 UTC. Dimensions are columns × rows.

## Herdr 0.8.2 passed

The M3 release trial drove a live isolated `herdr` 0.8.2 server and client (`xterm-256color`, outer terminal `106×13`, split vertically into two `40×12` panes `w1:p1` and `w1:p2`), reading pane layout and buffer state via `herdr pane layout` and `herdr pane read`.

The dashboard used ASCII, monochrome, a one-second refresh and four local entries (`desk`, `build-a`, `build-b`, `tests`).

| Action | Dashboard pane (`w1:p1`) | Observed |
| --- | --- | --- |
| Launch grid in left split | 40×12 | `NDU - OPS MON`, `GRID 1/4`, host `desk` selected |
| Focus right split (`w1:p2`), run `l; echo RIGHT_OK` | 40×12 | Right pane echoed `RIGHT_OK`; left pane retained `GRID 1/4` |
| Return to `w1:p1`, press `l`, `Enter`, `Esc` | 40×12 | `GRID 2/4`, then `FOCUS 2/4`, then `GRID 2/4` |
| Switch to `w1:p2` and return to `w1:p1` | 40×12 | Preserved `GRID 2/4` with `build-a OK` readable |
| Press `q` | 40×12 | Clean exit to shell `$`, outer `termios` restored |

## Moshi requires a physical client

[The phone trial](https://github.com/ndx-au/ops-mon/issues/19) remains open. This environment has only a Moshi hook. The following rehearsal used OpenSSH 10.0p2 on Linux loopback and tmux 3.5a, with no mobile client.

A three-host synthetic slideshow used one-second polling and two-second slides. The test displayed each simulated collector's sequence number as the load value. It selected host 2, paused at 32×16, resized to 80×24, detached for 3.4 seconds and reattached at 32×16. The same process was paused on host 2. Its displayed counter advanced from 2 to 5. Each host logged three calls while detached. Intervals across all three traces ranged from 0.92 to 1.09 seconds, rounded outwards. Resuming advanced to host 3 and quitting restored the terminal. The trace checks rejected a frozen value, deleted polls during detachment and a simulated burst.

### Remaining phone trial

1. Record the release revision, Moshi version, device and OS, transport, persistent session software and measured terminal sizes in each orientation. Use synthetic host names. Keep the dashboard in the same session across disconnection.
2. Use three healthy simulated aliases and log each alias, monotonic start time and sequence number outside the dashboard. The [test collector](../tests/collection.py) records this data in `calls`. For the rehearsal a private test copy returned `str(n)` in place of the constant load value. Restrict its executable search path to the test dashboard process.
3. Launch in portrait with slideshow mode, one-second refresh and two-second slides. Use `h` and `l` to move, select host 2 and pause with Space. Record position, age and counter. Rotate to landscape and check legibility, selection and changing readings.
4. Disconnect for at least four polling intervals. Reconnect in portrait. Confirm the same dashboard process, selection and pause state. Record ages and counters again. Compare the per-host trace with the disconnect window. Require advancing counters during disconnection and regular intervals on both sides of reconnect. For this one-second fixture, flag gaps or bursts outside 0.8–1.2 seconds for investigation.
5. Resume with Space, check rotation and wrap, then quit with `q`. Compare `stty -g` before and after. Attach sanitized evidence to the phone issue and repeat independent review before closing the [qualification gate](https://github.com/ndx-au/ops-mon/issues/20).
