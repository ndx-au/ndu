# Preserve uncertainty at the event boundary

A provider sequence can restart after a reboot. Collapse identical evidence only when the host, source, boot, event ID and retained payload match. Keep conflicts and records with unknown boot distinct. Do not impose global chronological order on incomplete clocks. Compute flags and relationships before filtering so a smaller query cannot erase known uncertainty.

Use the same bounded projection for export and import. Only an explicit command produces portable incident evidence. Output goes to stdout and the operator chooses storage. Import reads one regular file into memory before entering the terminal. Refresh and inspection reuse that frozen sample. Untrusted additional fields cannot enable a provider or action. See [incident review](../incidents.md).
