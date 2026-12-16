# Opt-in mesh lease and fixtures-first peers

Ops Mon requests a user-scoped meshd listener lease only when `--mesh` is set
or a profile sets `"mesh": true`. Ordinary bare and `--config` launches start
no listeners, announcements or discovery. `--check` records profile opt-in but
never acquires a lease. `--sample` remains a passive local producer and cannot
combine with `--mesh`.

NDU owns meshd. When a live peer is unavailable, Ops Mon loads synthetic
scenario fixtures under `fixtures/mesh/` (frame shape pinned to ndx-au/ndu
revision `09d0941`). Lease markers live under `OPS_MON_MESH_STATE_DIR` (or the
user runtime directory). Dropping the last viewer removes the marker; headless
persistence remains an NDU `meshd enable` concern.

Mesh peers append after static profile hosts for grid and slideshow ordering.
They are labeled with transport, conflict and untrusted/spoof markers. Peer
identities are never SSH aliases and never receive remote writes. Pool
collection stays limited to configured local and SSH targets.

Live LAN/tailnet IPC waits on the published NDU P02 contract. Presence of a
`meshd.sock` without that adapter is reported as unavailable rather than
inventing peers.
