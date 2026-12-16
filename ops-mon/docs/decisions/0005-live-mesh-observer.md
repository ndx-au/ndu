# Subscribe through NDU's observer socket

Ops Mon's opt-in viewer uses the Mesh v1 observer contract from NDU
`fc3e21c`. Each dashboard owns one Unix stream to
`$XDG_RUNTIME_DIR/ndu/meshd.sock` and requests only `ops-mon.sample`.
The daemon owns the sampler. Closing the dashboard stream releases its
subscription. The dashboard does not invoke the management endpoint or
launch a daemon.

The worker keeps one latest frame per peer with a bounded peer table,
a capped input line and elapsed-time deadlines for reads and retries.
A new session can reset the sequence. Duplicate or older sequences in
the same session do not refresh the sample. The UI adds time since
receipt to the age supplied by the provider. Memory availability can
be displayed on its own because the protocol does not provide a total.

Run the isolated Linux IPC acceptance against two separately built
executables from a private temporary runtime:

```sh
python3 -B tests/live_mesh.py /path/to/ops-mon /path/to/meshd
```

The publisher supplies controlled Ops Mon summaries through meshd's
fixture directory. The two dashboards are live viewer clients. This
qualifies local IPC and viewer lifecycle. LAN, tailnet and native fleet
checks have separate roadmap gates.
