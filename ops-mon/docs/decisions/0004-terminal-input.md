# Bounded terminal input on Unix

Ops Mon's terminal event source uses Crossterm. Its Mio source in 0.28.1
retries zero-length reads and permanent read failures indefinitely. Closing a
PTY master can leave the dashboard in that loop, consuming a core and
preventing the dashboard from honoring its signal flags. The same loop is
present in 0.29.0.

Use the pinned vendored 0.28.1 with a targeted Mio fix. Keep standard input
nonblocking only during event polling and restore its original file status
flags before updating the screen. Terminal failures unwind through the
collector pool, terminal restoration and mesh lease cleanup. Reporting a
terminal failure remains best-effort if the terminal also owned stderr.

Run `python3 tests/terminal_lifecycle.py target/debug/ops-mon` after a build.
It checks a normal quit, an explicit hangup signal, TERM during incomplete
input and loss of the PTY master while a synthetic SSH collector runs. On
Linux it also tests death of the PTY owner, checks process CPU ticks and
verifies that a child in the collector process group is reaped. The
same test with the pre-fix binary and `--case terminal-loss` reproduces the
timeout. The test watchdog reaps the dashboard and its adopted collector
even when the assertion fails.

The fixture uses a local SSH stand-in and covers the dashboard's cleanup
path. Live connection and device qualification remain separate.
