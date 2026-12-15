#!/usr/bin/env python3
"""Python stdlib reference decoder for Mesh v1 summaries, subscriptions, and streams."""

from __future__ import annotations

import json
import math
import re
import sys
from pathlib import Path
from typing import Any

PROTOCOL_DIR = Path(__file__).resolve().parent
LIMITS = json.loads((PROTOCOL_DIR / "schema" / "limits.json").read_text(encoding="utf-8"))

MAX_FRAME_BYTES = LIMITS["max_frame_bytes"]
MAX_DECODED_BYTES = LIMITS["max_decoded_bytes"]
MAX_DECODED_DEPTH = LIMITS["max_decoded_depth"]
STALE_AFTER_MS = LIMITS["stale_after_ms"]
EXPIRY_AFTER_MS = LIMITS["expiry_after_ms"]
MAX_AGE_MS = LIMITS["max_age_ms"]
MAX_SEQ = LIMITS["max_seq"]
MAX_SLEEPI_COUNT = 1000000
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

COMMAND_KEYS = frozenset({"cmd", "command", "op"})


class DecodeError(Exception):
    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


def _check_parse_depth(text: str) -> None:
    """Bound nesting before the JSON parser allocates nested objects."""
    depth = 0
    in_string = False
    escaped = False
    for char in text:
        if in_string:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == '"':
                in_string = False
        elif char in "]}":
            depth = max(0, depth - 1)
        elif char not in " \t\r\n,:":
            if depth > MAX_DECODED_DEPTH:
                raise DecodeError("oversized")
            if char in "[{":
                depth += 1
            elif char == '"':
                in_string = True


def _parse_json_strict(raw: bytes, *, bound_depth: bool = False) -> Any:
    if len(raw.removesuffix(b"\n")) > MAX_FRAME_BYTES:
        raise DecodeError("oversized")
    if raw.startswith(b"\xef\xbb\xbf") or b"\x00" in raw:
        raise DecodeError("malformed")
    try:
        text = raw.decode("utf-8", errors="strict")
    except UnicodeDecodeError as exc:
        raise DecodeError("malformed") from exc

    if not text.strip():
        raise DecodeError("malformed")

    if bound_depth:
        _check_parse_depth(text)

    def no_dups(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        d: dict[str, Any] = {}
        for k, v in pairs:
            if k in d:
                raise DecodeError("duplicate-id")
            d[k] = v
        return d

    def parse_const(tok: str) -> float:
        if tok in ("NaN", "Infinity", "-Infinity"):
            return float(tok)
        raise DecodeError("malformed")

    def parse_int(token: str) -> int:
        # Valid fields fit signed 64-bit. Keep the sign of longer integers so
        # field validation can still classify the version and range correctly.
        if len(token) > 20:
            return -(1 << 64) if token.startswith("-") else 1 << 64
        return int(token)

    try:
        return json.loads(
            text, object_pairs_hook=no_dups, parse_constant=parse_const, parse_int=parse_int
        )
    except DecodeError:
        raise
    except json.JSONDecodeError as exc:
        raise DecodeError("malformed") from exc
    except RecursionError as exc:
        raise DecodeError("oversized") from exc



def _parse_versioned_frame(raw: bytes) -> dict[str, Any]:
    obj = _parse_json_strict(raw, bound_depth=True)
    if not isinstance(obj, dict):
        raise DecodeError("malformed")
    _check_decoded_size(obj)
    ver = obj.get("version")
    if not _is_int(ver) or ver != 1:
        raise DecodeError("unknown-version")
    return obj


def _check_decoded_size(root: dict[str, Any]) -> None:
    pending: list[Any] = [root]
    charge = 0
    while pending:
        value = pending.pop()
        charge += 8
        if isinstance(value, dict):
            pending.extend(value)
            pending.extend(value.values())
        elif isinstance(value, list):
            pending.extend(value)
        elif isinstance(value, str):
            try:
                charge += len(value.encode("utf-8"))
            except UnicodeEncodeError as exc:
                raise DecodeError("malformed") from exc
        if charge > MAX_DECODED_BYTES:
            raise DecodeError("oversized")


def _is_int(v: Any) -> bool:
    return type(v) is int


def _is_num(v: Any) -> bool:
    return type(v) in (int, float)


def _classify_age(age_ms: int) -> str:
    if age_ms <= STALE_AFTER_MS:
        return "fresh"
    if age_ms <= EXPIRY_AFTER_MS:
        return "stale"
    return "expired"


def decode_summary_frame(raw: bytes) -> tuple[dict[str, Any], dict[str, Any]]:
    """Decode one summary frame. Returns (normalized_result, frame_metadata)."""
    obj = _parse_versioned_frame(raw)

    for ck in COMMAND_KEYS:
        if ck in obj:
            raise DecodeError("command")

    allowed_top = {"version", "peer", "session", "seq", "providers"}
    extra_top = set(obj.keys()) - allowed_top
    if extra_top:
        raise DecodeError("private-field")

    for req in allowed_top:
        if req not in obj:
            raise DecodeError("malformed")

    peer = obj["peer"]
    session = obj["session"]
    seq = obj["seq"]
    providers = obj["providers"]

    if not isinstance(peer, str) or not UUID_RE.fullmatch(peer):
        raise DecodeError("malformed")
    if not isinstance(session, str) or not UUID_RE.fullmatch(session):
        raise DecodeError("malformed")
    if not _is_int(seq):
        raise DecodeError("malformed")
    if seq < 0 or seq > MAX_SEQ:
        raise DecodeError("unbounded")
    if not isinstance(providers, dict):
        raise DecodeError("malformed")

    allowed_providers = {"ops-mon", "resource-cop", "sleepi"}
    for pk in providers:
        if pk in COMMAND_KEYS:
            raise DecodeError("command")
        if pk not in allowed_providers:
            raise DecodeError("private-field")

    freshness: dict[str, str] = {}
    values: dict[str, dict[str, Any]] = {}

    for pname, pdata in providers.items():
        if not isinstance(pdata, dict):
            raise DecodeError("malformed")
        for ck in COMMAND_KEYS:
            if ck in pdata:
                raise DecodeError("command")

        if pname == "ops-mon":
            allowed_p = {"age_ms", "cpu_percent", "memory_available_bytes"}
        elif pname == "resource-cop":
            allowed_p = {"age_ms", "pressure"}
        else:
            allowed_p = {"age_ms", "awake", "asleep"}

        if set(pdata.keys()) - allowed_p:
            raise DecodeError("private-field")
        if "age_ms" not in pdata:
            raise DecodeError("malformed")

        age_ms = pdata["age_ms"]
        if not _is_int(age_ms) or age_ms < 0:
            raise DecodeError("bad-unit")
        if age_ms > MAX_AGE_MS:
            raise DecodeError("unbounded")

        if pname == "ops-mon":
            if "cpu_percent" in pdata:
                cpu = pdata["cpu_percent"]
                if not _is_num(cpu) or cpu < 0 or cpu > 100 or not math.isfinite(cpu):
                    raise DecodeError("bad-unit")
            if "memory_available_bytes" in pdata:
                mem = pdata["memory_available_bytes"]
                if not _is_int(mem) or mem < 0:
                    raise DecodeError("bad-unit")
                if mem > MAX_SEQ:
                    raise DecodeError("unbounded")
        elif pname == "resource-cop":
            if "pressure" in pdata:
                if pdata["pressure"] != "normal":
                    raise DecodeError("bad-unit")
        else:
            for cnt_key in ("awake", "asleep"):
                if cnt_key in pdata:
                    cnt = pdata[cnt_key]
                    if not _is_int(cnt) or cnt < 0:
                        raise DecodeError("bad-unit")
                    if cnt > MAX_SLEEPI_COUNT:
                        raise DecodeError("unbounded")

        fr = _classify_age(age_ms)
        freshness[pname] = fr
        if fr == "expired":
            values[pname] = {}
        else:
            values[pname] = {k: v for k, v in pdata.items() if k != "age_ms"}

    norm = {
        "decision": "accept",
        "reason": None,
        "freshness": freshness,
        "values": values,
    }
    meta = {
        "peer": peer,
        "session": session,
        "seq": seq,
        "freshness": freshness,
        "values": values,
    }
    return norm, meta


def decode_subscription(raw: bytes) -> dict[str, Any]:
    obj = _parse_versioned_frame(raw)

    op = obj.get("op")
    if isinstance(op, str) and op in COMMAND_OPS:
        raise DecodeError("command")
    if not isinstance(op, str) or op not in OP_MAP:
        raise DecodeError("malformed")

    if set(obj.keys()) != {"version", "op", "client", "capabilities"}:
        raise DecodeError("malformed")

    client = obj["client"]
    if not isinstance(client, str) or not UUID_RE.fullmatch(client):
        raise DecodeError("malformed")

    caps = obj["capabilities"]
    if not isinstance(caps, list) or len(caps) == 0:
        raise DecodeError("malformed")
    if len(caps) > MAX_CAPABILITIES:
        raise DecodeError("unbounded")

    for cap in caps:
        if not isinstance(cap, str):
            raise DecodeError("malformed")
        if len(cap) > MAX_CAP_LENGTH:
            raise DecodeError("unbounded")
        if len(cap) == 0 or not CAP_RE.fullmatch(cap):
            raise DecodeError("malformed")

    if len(set(caps)) != len(caps):
        raise DecodeError("duplicate-id")

    results: dict[str, str] = {}
    for cap in caps:
        if cap not in CAPABILITY_VOCAB:
            raise DecodeError("malformed")
        results[cap] = CAPABILITY_VOCAB[cap]

    return {
        "decision": "accept",
        "reason": None,
        "op": OP_MAP[op],
        "client": client,
        "results": results,
    }


def decode_stream(raw: bytes) -> dict[str, Any]:
    if raw.startswith(b"\xef\xbb\xbf") or b"\x00" in raw:
        raise DecodeError("malformed")
    lines = raw.removesuffix(b"\n").split(b"\n")

    # Offline stream verifier. A retired session may not take over again.
    state: dict[str, tuple[str, int, bytes]] = {}
    retired: dict[str, set[str]] = {}
    delivered: list[dict[str, Any]] = []
    discarded = 0

    for line in lines:
        if not line.strip():
            raise DecodeError("malformed")
        _, meta = decode_summary_frame(line)
        peer = meta["peer"]
        session = meta["session"]
        seq = meta["seq"]

        if peer not in state:
            state[peer] = (session, seq, line)
            delivered.append(meta)
        else:
            prev_sess, prev_seq, prev_payload = state[peer]
            if session in retired.get(peer, ()):
                discarded += 1
            elif session != prev_sess:
                retired.setdefault(peer, set()).add(prev_sess)
                state[peer] = (session, seq, line)
                delivered.append(meta)
            elif seq > prev_seq:
                state[peer] = (session, seq, line)
                delivered.append(meta)
            elif seq == prev_seq:
                if line == prev_payload:
                    discarded += 1
                else:
                    raise DecodeError("duplicate-id")
            else:
                discarded += 1

    return {
        "decision": "accept",
        "reason": None,
        "delivered": delivered,
        "discarded": discarded,
    }


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 2 or args[0] not in ("summary", "subscription", "stream"):
        sys.stderr.write("reason=malformed\n")
        return 2

    kind, path_str = args
    try:
        raw = Path(path_str).read_bytes()
    except OSError:
        sys.stderr.write("reason=malformed\n")
        return 2

    try:
        if kind == "summary":
            out, _ = decode_summary_frame(raw)
        elif kind == "subscription":
            out = decode_subscription(raw)
        else:
            out = decode_stream(raw)
    except DecodeError as exc:
        sys.stderr.write(f"reason={exc.reason}\n")
        return 2

    sys.stdout.write(json.dumps(out, sort_keys=True, separators=(",", ":")) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
