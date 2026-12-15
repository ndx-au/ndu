#!/usr/bin/env python3
"""Stateless Mesh v1 local subscription API capability negotiator."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

MAX_FRAME_BYTES = 16384
MAX_CAPABILITIES = 16
MAX_CAP_LENGTH = 64

UUID_RE = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
CAP_RE = re.compile(r"^[a-z0-9.-]+$")

OP_MAP = {
    "subscribe": "subscribed",
    "unsubscribe": "unsubscribed",
    "status": "status",
}

COMMAND_OPS = frozenset({"command", "shell", "forward", "wake", "stop", "cancel", "rpc"})

CAPABILITY_VOCAB: dict[str, str] = {
    "ops-mon.sample": "supported",
    "ops-mon.process": "unsupported",
    "ops-mon.network": "unsupported",
    "ops-mon.io": "unsupported",
    "resource-cop.pressure": "supported",
    "resource-cop.journal": "unsupported",
    "resource-cop.admission": "unsupported",
    "resource-cop.governor": "unsupported",
    "resource-cop.capacity": "unsupported",
    "sleepi.aggregate": "supported",
    "sleepi.wait": "unsupported",
    "sleepi.action": "unsupported",
    "ops-man.inspect": "supported",
    "ops-man.command": "unsupported",
    "command": "unsupported",
}


class RejectError(Exception):
    """Raised when a subscription request fails closed."""

    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


def _no_duplicate_pairs(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    obj: dict[str, Any] = {}
    for key, value in pairs:
        if key in obj:
            raise RejectError("duplicate-id")
        obj[key] = value
    return obj


def _reject_constant(token: str) -> Any:
    raise RejectError("malformed")


def negotiate_bytes(raw: bytes) -> dict[str, Any]:
    """Validate and negotiate a Mesh v1 subscription request from raw UTF-8 bytes."""
    if raw.startswith(b"\xef\xbb\xbf") or b"\x00" in raw:
        raise RejectError("malformed")
    try:
        text = raw.decode("utf-8", errors="strict")
    except UnicodeDecodeError as exc:
        raise RejectError("malformed") from exc

    stripped = text.strip()
    if not stripped:
        raise RejectError("malformed")

    try:
        obj = json.loads(
            text,
            object_pairs_hook=_no_duplicate_pairs,
            parse_constant=_reject_constant,
        )
    except RejectError:
        raise
    except json.JSONDecodeError as exc:
        raise RejectError("malformed") from exc

    if not isinstance(obj, dict):
        raise RejectError("malformed")

    version = obj.get("version")
    if type(version) is not int or version != 1:
        raise RejectError("unknown-version")

    if len(raw) > MAX_FRAME_BYTES:
        raise RejectError("unbounded")

    op = obj.get("op")
    if isinstance(op, str) and op in COMMAND_OPS:
        raise RejectError("command")
    if not isinstance(op, str) or op not in OP_MAP:
        raise RejectError("malformed")

    if set(obj.keys()) != {"version", "op", "client", "capabilities"}:
        raise RejectError("malformed")

    client = obj.get("client")
    if not isinstance(client, str) or not UUID_RE.match(client):
        raise RejectError("malformed")

    caps = obj.get("capabilities")
    if not isinstance(caps, list):
        raise RejectError("malformed")
    if len(caps) == 0:
        raise RejectError("malformed")
    if len(caps) > MAX_CAPABILITIES:
        raise RejectError("unbounded")

    for cap in caps:
        if not isinstance(cap, str):
            raise RejectError("malformed")
        if len(cap) > MAX_CAP_LENGTH:
            raise RejectError("unbounded")
        if len(cap) == 0 or not CAP_RE.match(cap):
            raise RejectError("malformed")

    if len(set(caps)) != len(caps):
        raise RejectError("duplicate-id")

    results: dict[str, str] = {}
    for cap in caps:
        if cap not in CAPABILITY_VOCAB:
            raise RejectError("malformed")
        results[cap] = CAPABILITY_VOCAB[cap]

    return {
        "decision": "accept",
        "reason": None,
        "op": OP_MAP[op],
        "client": client,
        "results": results,
    }


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) > 1:
        sys.stderr.write("reason=malformed\n")
        return 2

    if len(args) == 1 and args[0] != "-":
        try:
            raw = Path(args[0]).read_bytes()
        except OSError:
            sys.stderr.write("reason=malformed\n")
            return 2
    else:
        raw = sys.stdin.buffer.read()

    try:
        result = negotiate_bytes(raw)
    except RejectError as exc:
        sys.stderr.write(f"reason={exc.reason}\n")
        return 2

    sys.stdout.write(json.dumps(result, sort_keys=True, separators=(",", ":")) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
