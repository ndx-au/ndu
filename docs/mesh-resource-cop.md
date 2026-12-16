# Resource Cop producer socket

Enable this optional local input when launching the daemon. Select an absolute
socket path in an existing directory owned by the daemon user with mode
`0700`. The runtime directory must also satisfy the ordinary meshd rules.

```sh
meshd run --persistent --resource-cop-ingress "$XDG_RUNTIME_DIR/resource-cop-in.sock"
resource-copd --mesh --mesh-socket "$XDG_RUNTIME_DIR/resource-cop-in.sock"
```

The producer must run as the same effective user as meshd. Resource Cop's
default mesh target is the viewer socket and cannot publish observations there.
Leave ordinary viewer configuration on the existing `ndu/meshd.sock`. This
option alone does not open a network listener or enable discovery.

The producer socket is mode `0600` and accepts a single active connection.
The daemon refuses occupied producer paths and removes the socket it owns
during normal shutdown. After an abrupt exit, confirm ownership and the absence
of a live process before removing an abandoned producer socket. Do not provide
a Resource Cop fixture file when live ingress is enabled. Other fixture sources
can still be used independently.

Frames use the Resource Cop v1 exporter contract pinned at `0358205`. The
receiver accepts complete newline-delimited frames up to 16 KiB excluding the
delimiter. It closes an oversized stream, a partial frame stalled for two
seconds, a connection idle for 30 seconds or one open for two minutes. It keeps
one latest accepted sample. Duplicate or regressing sequence numbers within the
active source session do not update the sample or its receipt time. A new
producer session may start from zero.

NDU publishes its own peer ID, session and sequence through the existing Mesh
v1 schema. It increases source age using local monotonic time and omits Resource
Cop once age exceeds 60 seconds or the producer sends null age. Only
`below_advisory` maps to public pressure `normal`. Other pressure bands omit
the field. Producer identity, governor mode and capacity never enter public
frames.
