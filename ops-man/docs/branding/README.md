# NDU branding assets

These assets align with `ndx-au/ndu/branding/` and provide the NDX mark with ASCII and narrow-terminal fallbacks.

| Asset | Columns | Rows | Character set | Fallback |
| --- | --- | --- | --- | --- |
| `ndx-ascii-78.txt` | 78 | 36 | Unicode block (`█`) | Compact `[NDX] OPS MAN` under `--ascii` or `< 42` rows |
| `ndx-ascii-80.txt` | 81 | 37 | Unicode block (`█`) | `ndx-ascii-78.txt` at `80–83` cols; compact header at `80×24` / `120×40` |

In the Ops Man TUI:
- `80×24` and `120×40` terminals use the single-line `NDX // OPS MAN` header badge (`[NDX] OPS MAN` with `--ascii`) so operational views never clip or wrap.
- Terminals with height `< 24` or width `< 80` switch to the minimal `q quit | Resize to 80x24` fallback.
- Tall Unicode terminals (`>= 80×42`) can display the embedded `ndx-ascii-78.txt` / `ndx-ascii-80.txt` mark in Diagnostics.
