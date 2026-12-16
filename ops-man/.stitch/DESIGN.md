---
name: Ops Man
colors:
  surface: '#111417'
  surface-dim: '#111417'
  surface-bright: '#37393d'
  surface-container-lowest: '#0b0e11'
  surface-container-low: '#191c1f'
  surface-container: '#1d2023'
  surface-container-high: '#272a2e'
  surface-container-highest: '#323538'
  on-surface: '#e1e2e7'
  on-surface-variant: '#d8c3ad'
  inverse-surface: '#e1e2e7'
  inverse-on-surface: '#2e3134'
  outline: '#a08e7a'
  outline-variant: '#534434'
  surface-tint: '#ffb95f'
  primary: '#ffc174'
  on-primary: '#472a00'
  primary-container: '#f59e0b'
  on-primary-container: '#613b00'
  inverse-primary: '#855300'
  secondary: '#4cd7f6'
  on-secondary: '#003640'
  secondary-container: '#03b5d3'
  on-secondary-container: '#00424e'
  tertiary: '#56e5a9'
  on-tertiary: '#003824'
  tertiary-container: '#30c88f'
  on-tertiary-container: '#004e34'
  error: '#ffb4ab'
  on-error: '#690005'
  error-container: '#93000a'
  on-error-container: '#ffdad6'
  primary-fixed: '#ffddb8'
  primary-fixed-dim: '#ffb95f'
  on-primary-fixed: '#2a1700'
  on-primary-fixed-variant: '#653e00'
  secondary-fixed: '#acedff'
  secondary-fixed-dim: '#4cd7f6'
  on-secondary-fixed: '#001f26'
  on-secondary-fixed-variant: '#004e5c'
  tertiary-fixed: '#6ffbbe'
  tertiary-fixed-dim: '#4edea3'
  on-tertiary-fixed: '#002113'
  on-tertiary-fixed-variant: '#005236'
  background: '#111417'
  on-background: '#e1e2e7'
  surface-variant: '#323538'
typography:
  headline-lg:
    fontFamily: JetBrains Mono
    fontSize: 18px
    fontWeight: '700'
    lineHeight: 24px
    letterSpacing: 0.02em
  headline-md:
    fontFamily: JetBrains Mono
    fontSize: 16px
    fontWeight: '700'
    lineHeight: 22px
    letterSpacing: 0.02em
  headline-sm:
    fontFamily: JetBrains Mono
    fontSize: 14px
    fontWeight: '700'
    lineHeight: 20px
    letterSpacing: 0.04em
  body-lg:
    fontFamily: JetBrains Mono
    fontSize: 14px
    fontWeight: '400'
    lineHeight: 20px
  body-md:
    fontFamily: JetBrains Mono
    fontSize: 13px
    fontWeight: '400'
    lineHeight: 18px
  body-sm:
    fontFamily: JetBrains Mono
    fontSize: 12px
    fontWeight: '400'
    lineHeight: 16px
  label-lg:
    fontFamily: JetBrains Mono
    fontSize: 13px
    fontWeight: '700'
    lineHeight: 18px
    letterSpacing: 0.05em
  label-md:
    fontFamily: JetBrains Mono
    fontSize: 12px
    fontWeight: '600'
    lineHeight: 16px
    letterSpacing: 0.05em
  label-sm:
    fontFamily: JetBrains Mono
    fontSize: 11px
    fontWeight: '500'
    lineHeight: 14px
    letterSpacing: 0.06em
spacing:
  gutter: 1ch
  margin: 1ch
  space-xs: 0.25rem
  space-sm: 0.5rem
  space-md: 1rem
  space-lg: 1.5rem
  space-xl: 2rem
---

## Brand & Style

This design system defines an industrial, keyboard-driven text-mode terminal interface (TUI) for **Ops Man**, a software factory operator console accessed over SSH. The target audience consists of site reliability engineers, build/release operators, and systems engineers working in high-stakes, low-latency environments where precision, speed, and zero-distraction clarity are paramount.

The interface evokes the tactile authority of classic industrial control panels and Unix terminal multiplexers. It combines **Brutalism** (raw structural honesty, zero decorative chrome, strict monospace grid, explicit ASCII/Unicode box-drawing borders) with **High-Contrast / Bold** functional signaling. There is no browser or desktop chrome, no mouse-dependent widgets, no photography, and no persistent sidebar. Every pixel is governed by a strict character-cell discipline, ensuring 100% legibility even in degraded, monochrome, or no-color SSH sessions.

## Colors

The palette is engineered for prolonged dark-room and SSH terminal viewing, anchored by a deep obsidian/charcoal canvas (`#0B0E11`) and crisp phosphor off-white text (`#E2E8F0`) to prevent halation while maintaining high contrast.

- **Primary (`#F59E0B` - Industrial Amber):** Reserved for active keyboard focus, `[WARN]` / `[WAIT]` states, and critical operator prompts.
- **Secondary (`#06B6D4` - Cyan):** Indicates active streams, live telemetry, and `[REPLAY]` / active session indicators.
- **Tertiary (`#10B981` - Emerald):** Signals `[OK]` and healthy pipeline/node states.
- **Neutral (`#0B0E11` - Obsidian):** The universal terminal background. Muted slate (`#475569` / `#64748B`) is used for box-drawing borders, inactive dividers, and `[STALE]` / `[N/A]` metadata.
- **Semantic Critical (`#EF4444` - Crimson):** Strictly reserved for `[CRIT]` alerts, backpressure, and failed build/deploy gates.

**No-Color Accessibility Rule:** Color is never the sole carrier of meaning. Every status, severity, and focus state is paired with explicit textual tags (`[OK]`, `[WARN]`, `[CRIT]`, `[WAIT]`, `[STALE]`, `[N/A]`) or bracketed/inverted block indicators so the interface remains 100% operational in monochrome terminals.

## Typography

A single monospaced typeface—**JetBrains Mono**—governs the entire interface to guarantee strict character-cell alignment across every row and column.

- **Hierarchy without Scale Inflation:** Because TUI layouts rely on fixed-width character cells, hierarchy is established through weight (`700` bold for panel headers and status tags vs. `400` regular for log streams and telemetry), uppercase transformations for section titles and `[TAGS]`, and letter-spacing rather than oversized display fonts.
- **Tabular & Lining Figures:** All numeric readouts (latencies, queue depths, timestamps, exit codes) use fixed-width tabular figures so columns of numbers align vertically without jitter during live updates.

## Layout & Spacing

The layout operates on a **Fixed Grid** philosophy modeled after a strict **120-column by 40-row** monospace terminal cell grid, with graceful degradation to **80x24** for compact SSH viewports.

- **Cell-Aligned Rhythm:** Horizontal spacing is measured in character widths (`1ch` gutters between adjacent panes, `1ch` internal padding inside bordered panels). Vertical spacing is measured in line-height rows (`1` row for headers, dividers, and the bottom keybind hint bar).
- **Zero-Chrome Viewport:** The top row is reserved for the compact session/context bar (host, environment, active replay/live status). The bottom row is permanently anchored to the keybind hint bar. All remaining rows are dedicated to tiled operational panes.
- **Responsive Reflow (120x40 vs. 80x24):** At `120x40`, multi-column split panes (e.g., 60/60 or 40/80 splits) display pipeline stages alongside live log tails. When constrained to `80x24`, secondary panes collapse into tab-switched views accessible via number keys (`[1]`, `[2]`, `[3]`) while preserving the top status row and bottom keybind bar.

## Elevation & Depth

This design system is strictly flat and relies on **Structural Box-Drawing Borders** rather than shadows, blurs, or tonal surface tiers.

- **Box-Drawing Hierarchy:** Panes are separated using single-line (`┌─┐│└─┘├┤`) and double-line or heavy ASCII/Unicode characters in muted slate (`#475569`).
- **Focus Elevation:** The currently focused pane or interactive control is elevated visually by switching its border or bracketed label to **Industrial Amber (`#F59E0B`)** or by applying an **inverted block** (amber background `#F59E0B` with `#0B0E11` text), immediately signaling where keyboard input will land.
- **Modal Overlays:** Confirmation dialogs or command palettes render as centered, sharp-edged box-drawing frames over the underlying grid with a solid `#0B0E11` fill and an amber border.

## Shapes

All UI containers, panels, buttons, and inputs use **0px (`Sharp`)** corners. Roundedness is incompatible with character-cell terminal rendering; every boundary is defined by crisp 90-degree box-drawing corners (`┌`, `┐`, `└`, `┘`) and straight horizontal/vertical rules.

## Components

Every component is built from monospace text, bracketed tokens, and box-drawing characters, designed for 100% keyboard operation.

- **Buttons & Actions:** Rendered as bracketed text commands, e.g., `[ ENTER: TRIGGER ]` or `[ R: RETRY ]`. Focused buttons invert to `#F59E0B` background with `#0B0E11` bold text. Disabled actions render in muted slate (`#475569`) with a `[DISABLED]` or dimmed bracket state and are skipped by `Tab` navigation.
- **Status Tags & Chips:** Inline, uppercase bracketed tokens:
  - `[OK]` in Emerald (`#10B981`)
  - `[WARN]` and `[WAIT]` in Industrial Amber (`#F59E0B`)
  - `[CRIT]` in Crimson (`#EF4444`)
  - `[REPLAY]` / `[LIVE]` in Cyan (`#06B6D4`)
  - `[STALE]` / `[N/A]` in Muted Slate (`#64748B`)
- **Lists & Tables:** Monospace rows with fixed column widths and pipe (`│`) or space-padded separators. The active row uses a leading `>` cursor and either an inverted block highlight or an amber left-border indicator.
- **Checkboxes & Radio Buttons:** Rendered as `[x]` / `[ ]` for checkboxes and `(*)` / `( )` for radio groups, toggled via `Space`.
- **Input Fields & Command Prompts:** Single-line bordered or underlined text fields prefixed with `> ` and a solid block cursor (`█`) in `#F59E0B` when focused.
- **Cards (Operational Panes):** Box-drawn panels (`┌─ TITLE ───┐`) with embedded header metadata, `1ch` internal padding, and a crisp bottom border (`└───────────┘`).
- **Bottom Keybind Hint Bar:** A persistent 1-row footer displaying contextual shortcuts in inverse or bracketed keycaps: `^C Quit` `Tab Switch Pane` `Enter Inspect` `? Help`.