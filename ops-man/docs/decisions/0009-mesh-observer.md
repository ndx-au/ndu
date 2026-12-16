# Accept the NDU observer subscription before reading live mesh summaries

## Decision

Live mesh mode connects to the same-user Unix observer socket and requests only
`ops-man.inspect`. Ops Man creates an opaque client identifier for each
connection. It requires a matching, accepted acknowledgement before it decodes
telemetry, and uses one bounded reader for both lines. Keeping the reader
preserves a summary that arrives with the acknowledgement. A reconnect
negotiates a new subscription, and the daemon releases it when the stream
closes.

The one-shot CLI shares a deadline across acknowledgement and frame reads. The
TUI polls its cancellation flag during socket reads and backoff. A frame split
across a read timeout stays in the bounded buffer until a complete line arrives.
