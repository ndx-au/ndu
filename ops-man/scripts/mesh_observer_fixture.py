"""NDU observer handshake for socket-based Ops Man test fixtures."""

import json
import uuid


def subscribe(conn, payload=b"", *, mode="accept"):
    conn.settimeout(2)
    with conn.makefile("rb") as reader:
        request = json.loads(reader.readline(512))
    client = request["client"]
    assert str(uuid.UUID(client)) == client
    assert request == {
        "version": 1, "op": "subscribe", "client": client,
        "capabilities": ["ops-man.inspect"],
    }, request
    ack = json.dumps({
        "op": "subscribed",
        "client": "00000000-0000-4000-8000-000000000000" if mode == "mismatch" else client,
        "decision": "deny" if mode == "deny" else "accept",
        "reason": "unsupported" if mode == "deny" else None,
        "results": {"ops-man.inspect": "unsupported" if mode == "deny" else "supported"},
    }).encode() + b"\n"
    if mode == "fragmented":
        import time

        conn.sendall(ack[:40])
        time.sleep(0.12)
        conn.sendall(ack[40:] + payload)
    else:
        conn.sendall(ack + payload)
