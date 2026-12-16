# Ops Mon — DESIGN.md

## 1. Overview
**Ops Mon** is an exceptionally simple, text-only terminal dashboard for monitoring Linux/Unix hosts. It is designed to be **cell-aligned monospace**, **ASCII-capable**, and **monochrome-capable**, requiring no graphical icons, mouse UI, or interactive controls beyond viewing and keyboard navigation.

---

## 2. Core Principles
- **Text-Only & Cell-Aligned**: Every element aligns to a strict monospace character grid.
- **ASCII & Monochrome Capable**: Box drawing (`+`, `-`, `|`) and status symbols (`!`, `!!`, `~`, `--`) convey all hierarchy and state without relying on color or Unicode/graphical icons.
- **Same Pane Everywhere**: The host pane layout is identical whether rendered inside an `80x24` 4-host grid or a narrow `32x16` single-host slideshow.
- **Read-Only Viewing**: No shell commands, no mouse UI, no buttons—only compact keyboard hints.

---

## 3. Color & Monochrome Tokens
| Token | Hex | Monochrome Fallback | Usage |
|---|---|---|---|
| `--bg-terminal` | `#0b0d10` | Terminal default | Canvas & pane background |
| `--fg-primary` | `#e6edf3` | Normal text | Primary metrics, hostnames |
| `--fg-muted` | `#7d8590` | Dim / normal | Labels, separators, hints |
| `--fg-selected` | `#0b0d10` on `#e6edf3` | Reverse video | Selected host header |
| `--fg-warn` | `#d29922` | `!` symbol + bold | Warning state (`!`) |
| `--fg-crit` | `#f85149` | `!!` symbol + bold | Critical state (`!!`) |
| `--fg-stale` | `#d29922` | `~` age prefix | Stale data (`>15s` old) |
| `--fg-offline` | `#6e7681` | `--` values | Unreachable / offline host |

---

## 4. Typography & Grid
- **Font**: Monospace (`JetBrains Mono`, `IBM Plex Mono`, `Fira Code`, `monospace`), `tabular-nums`, `line-height: 1.25`.
- **80x24 Grid**:
  - Header bar: 1 row (`OPS MON  [GRID]  4 hosts  p1/1`)
  - 2x2 Host Panes: 20 rows total (each pane ~39 cols x 10 rows)
  - Footer hint bar: 1–2 rows (`h/l host  j/k scroll  g grid  s slides  Space pause  Enter focus  ? help  q quit`)
- **32x16 Narrow Slideshow**:
  - Header bar: 1 row (`OPS MON [SLIDE] 1/4 [PAUSED]`)
  - Single Host Pane: 12 rows (32 cols x 12 rows)
  - Footer hint bar: 2–3 wrapped rows of compact keyboard hints

---

## 5. Host Pane Specification (Shared Component)
Every host pane prioritizes numeric metrics first, with optional compact ASCII bars:
1. **Header**: `[hostname]` (or inverse if selected), status symbol (`OK`, `!`, `!!`, `STALE`, `OFFLINE`), and data `age` (`2s`, `45s`, `--`).
2. **CPU**: `cpu  42%  [||||......]`
3. **Memory**: `mem  6.4/16G 40%`
4. **Swap**: `swp  0.2/4.0G  5%`
5. **Disk /**: `/    118/256G 46%`
6. **IO Stall 10s**: `io10 1.4%` (or `!! 18.2%` when critical)
7. **Load**: `load 1.24 1.10 0.98`

---

## 6. Unambiguous Status Symbols
- **Healthy**: `OK`
- **Warning**: `!` (e.g. `! mem 84%`)
- **Critical**: `!!` (e.g. `!! io10 24.5%`)
- **Stale**: `~` next to age (e.g. `~45s`)
- **Offline**: `OFFLINE` in header, `--` for all numeric fields

---

## 7. Keyboard Hints
Compact, single-line or wrapped footer:
`h/l host  j/k scroll  g grid  s slides  Space pause  Enter focus  ? help  q quit`
