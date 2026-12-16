# Terminal loss and provider cleanup

Ops Man uses Crossterm 0.28.1 through Ratatui. Its Unix Mio input loop can
retry EOF or a permanent read error indefinitely after a PTY closes.
The dashboard checks SIGTERM and SIGHUP between polls, so that loop can
leave the dashboard consuming CPU even after its terminal owner exits.

Use the same pinned Crossterm EOF patch as Ops Mon. Only the event poll
and read run with nonblocking input. This lets a partial escape sequence
yield while retaining normal blocking writes to the terminal. Shutdown
restores the terminal where it is still reachable. If stderr has closed,
reporting the input failure remains best effort.

Give dashboard provider workers a session stop flag. Closing the session
wakes idle workers through the existing channels and stops active reads
before waiting for the worker threads. The existing process-group
ownership rule still applies. Terminate the group before reaping the
group leader. Cancel queued tasks. An already dispatched Sleepi action
can have taken effect even when the caller shuts down before it receives
an acknowledgement. The dashboard issues no rollback or retry.

Owned SSH clients disable multiplexing and reuse. Closing the client
does not affect a separately owned transport. A mesh subscription only
closes its stream. The external daemon and listener continue running.
The subscriber also checks cancellation between reads of a partial
frame and uses a nonblocking Unix socket connect.

See the bounded Linux and macOS PTY checks in `scripts/check_p13.py`.
Linux's watchdog uses a subreaper to check actual parent death and reap
orphaned fixture grandchildren. macOS runs the terminal-close and signal
cases with direct fixture children.
