# Unix terminal read fix for Crossterm 0.28.1

This directory contains the library source, manifest, readme and MIT license
from the Crossterm 0.28.1 crates.io package. The local patch in
`src/event/source/unix/mio.rs` stops retrying on terminal EOF or a permanent
read error and checks the poll deadline while parsing incomplete input.
The selected 0.28.1 release and 0.29.0 both contain the original retry loop.
Ratatui and the dashboard resolve to the same patched Crossterm version.

Remove the patch when the upstream dependency handles terminal loss and
passes `scripts/check_p13.py`.

The unified workspace uses this same patch for all compatible packages.

# Unix terminal read fix for Crossterm 0.28.1

This directory contains the library source, manifest, readme and MIT license
from the Crossterm 0.28.1 crates.io package. The local patch in
`src/event/source/unix/mio.rs` stops retrying on terminal EOF or a permanent
read error and checks the poll deadline while parsing incomplete input.
The selected 0.28.1 release and 0.29.0 both contain the original retry loop.
Ratatui and the dashboard resolve to the same patched Crossterm version.

Remove the patch when the upstream dependency handles terminal loss and
passes `tests/terminal_lifecycle.py`.
