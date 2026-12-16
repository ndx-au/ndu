# Terminal layout and accessibility

We adopted the [Stitch design system](../../.stitch/DESIGN.md) for the [R4 keyboard tasks](../../PRD.md). See [export provenance](../../.stitch/metadata.json), the [overview](../../.stitch/designs/overview.png) and [service detail](../../.stitch/designs/service.png). The original HTML is a design reference only. The executable has no browser, remote font, JavaScript or network dependency for rendering.

Use a cell grid with one-row session, health and view selectors, a fixed shortcut bar, square panels, amber focus, cyan context and explicit severity words. The terminal owner chooses the monospace font. Keep separate panels for pressure and admission, then service counts, waiting work, workloads and recent evidence. At 120×40 place the focused entity beside its inspection pane. At 80×24 use the whole content area for the inspector. Under 80×24 keep the resize message and quit command.

Prefix selection with a pointer and mark the active view with brackets. Keep provider health visible even on failure and preserve the last good observation in Diagnostics. Use plain line characters in ASCII mode. With color disabled the same pointer, labels and brackets remain. Clip and pad by display width and replace terminal controls before drawing.

The references use fictional times, targets and resource values. The application displays only reported quantities. A slot count supplies no estimate of when the queue will clear. Missing measurements stay unknown. Exclude the example node drain command, and keep wake and cancel disabled for the read-only release. Use literal substring filtering rather than a query language.
