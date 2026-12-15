# NDX terminal marks

[Version 1](v1/) contains terminal marks for independent consumers. Pin an asset by repository revision, version directory, width and encoding. The compact and standard marks retain the NDX letters and oval outline. The hero mark adapts the imported [78-cell source](ndx-ascii-78.txt) with a wider rim. The [other imported design](ndx-ascii-80.txt) remains available. The source artwork adapts the [NDX logo](https://ndx.au/NDX-logo-white.svg).

| Terminal columns | Tier | ASCII | Unicode |
| --- | --- | --- | --- |
| 24–47 | Compact | [24 cells](v1/24-ascii.txt) | [24 cells](v1/24-unicode.txt) |
| 48–79 | Standard | [48 cells](v1/48-ascii.txt) | [48 cells](v1/48-unicode.txt) |
| 80 or more | Hero | [80 cells](v1/80-ascii.txt) | [80 cells](v1/80-unicode.txt) |

Widths are the maximum displayed cells on any line. Leading spaces are part of the shape. The versioned ASCII marks contain only spaces, number signs and line feeds. Unicode replaces the number sign with the full block U+2588, which requires a terminal that displays ambiguous-width characters in one cell. Cell counting uses Unicode East Asian Width with `W` and `F` as two cells and `A` as one. In ambiguous-width locales such as Chinese, Japanese or Korean, select the ASCII mark.

## Output rules

- Measure the destination PTY at render time. Suppress the mark if width is unknown or below 24, or if `TERM=dumb`.
- Format no colors or terminal controls. Select ASCII for non-UTF-8 or ambiguous-width locales and when `NO_COLOR` is nonempty. Use `LC_ALL`, then `LC_CTYPE`, then `LANG` to select encoding.
- On a normal installation, use the interactive stdout terminal. If an unmanaged command requires consent, use the controlling terminal for both the mark and the prompt. Print the mark before the prompt and at most once. Shell or redirected input cannot choose an answer.
- Omit marks from redirected streams, quiet runs, `--plain` runs, and machine output such as JSON or mesh frames. Keep human diagnostics and the documentation URL available. Existing operating errors keep their own messages.
