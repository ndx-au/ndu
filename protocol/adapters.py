#!/usr/bin/env python3
"""Read-only Mesh v1 fixture adapters for ops-mon, resource-cop, sleepi, and ops-man."""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import Any

PROTOCOL_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(PROTOCOL_DIR))
import decode  # noqa: E402

UNSUPPORTED_BY_TOOLKIT: dict[str, list[str]] = {
    "ops-mon": sorted(["ops-mon.process", "ops-mon.network", "ops-mon.io"]),
    "resource-cop": sorted([
        "resource-cop.journal",
        "resource-cop.admission",
        "resource-cop.governor",
        "resource-cop.capacity",
    ]),
    "sleepi": sorted(["sleepi.wait", "sleepi.action"]),
    "ops-man": sorted(["ops-man.command", "command"]),
}

PROVIDER_ALLOWED_FIELDS: dict[str, set[str]] = {
    "ops-mon": {"age_ms", "cpu_percent", "memory_available_bytes"},
    "resource-cop": {"age_ms", "pressure"},
    "sleepi": {"age_ms", "awake", "asleep"},
}

COMMAND_KEYS = frozenset({"cmd", "command", "op"})


def adapt_bytes(toolkit: str, raw: bytes) -> dict[str, Any]:
    """Adapt a local fixture for the given toolkit without invoking any external binary."""
    if toolkit not in UNSUPPORTED_BY_TOOLKIT:
        raise decode.DecodeError("malformed")

    if toolkit == "ops-man":
        obj = decode._parse_json_strict(raw)
        if not isinstance(obj, dict):
            raise decode.DecodeError("malformed")
        if any(k in obj for k in COMMAND_KEYS):
            raise decode.DecodeError("command")
        # Validate as a v1 summary frame
        decode.decode_summary_frame(raw)
        return {
            "decision": "accept",
            "reason": None,
            "toolkit": "ops-man",
            "unsupported": UNSUPPORTED_BY_TOOLKIT["ops-man"],
            "view": obj,
        }

    # Provider toolkits: ops-mon, resource-cop, sleepi
    obj = decode._parse_json_strict(raw)
    if not isinstance(obj, dict):
        raise decode.DecodeError("malformed")
    if len(raw.rstrip(b"\n")) > decode.MAX_FRAME_BYTES:
        raise decode.DecodeError("unbounded")

    for k in obj:
        if k in COMMAND_KEYS:
            raise decode.DecodeError("command")

    allowed = PROVIDER_ALLOWED_FIELDS[toolkit]
    if set(obj.keys()) - allowed:
        raise decode.DecodeError("private-field")

    if not obj:
        return {
            "decision": "accept",
            "reason": None,
            "toolkit": toolkit,
            "provider": None,
            "unsupported": UNSUPPORTED_BY_TOOLKIT[toolkit],
        }

    if "age_ms" not in obj:
        raise decode.DecodeError("malformed")

    age_ms = obj["age_ms"]
    if type(age_ms) is not int or age_ms < 0:
        raise decode.DecodeError("bad-unit")
    if age_ms > decode.MAX_AGE_MS:
        raise decode.DecodeError("unbounded")

    if toolkit == "ops-mon":
        if "cpu_percent" in obj:
            cpu = obj["cpu_percent"]
            if type(cpu) not in (int, float) or not math.isfinite(cpu) or cpu < 0 or cpu > 100:
                raise decode.DecodeError("bad-unit")
        if "memory_available_bytes" in obj:
            mem = obj["memory_available_bytes"]
            if type(mem) is not int or mem < 0:
                raise decode.DecodeError("bad-unit")
            if mem > decode.MAX_SEQ:
                raise decode.DecodeError("unbounded")
    elif toolkit == "resource-cop":
        if "pressure" in obj and obj["pressure"] != "normal":
            raise decode.DecodeError("bad-unit")
    elif toolkit == "sleepi":
        for cnt_key in ("awake", "asleep"):
            if cnt_key in obj:
                cnt = obj[cnt_key]
                if type(cnt) is not int or cnt < 0:
                    raise decode.DecodeError("bad-unit")
                if cnt > decode.MAX_SLEEPI_COUNT:
                    raise decode.DecodeError("unbounded")

    return {
        "decision": "accept",
        "reason": None,
        "toolkit": toolkit,
        "provider": obj,
        "unsupported": UNSUPPORTED_BY_TOOLKIT[toolkit],
    }


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 2:
        sys.stderr.write("reason=malformed\n")
        return 2

    toolkit, path_str = args
    try:
        raw = Path(path_str).read_bytes()
    except OSError:
        sys.stderr.write("reason=malformed\n")
        return 2

    try:
        out = adapt_bytes(toolkit, raw)
    except decode.DecodeError as exc:
        sys.stderr.write(f"reason={exc.reason}\n")
        return 2

    sys.stdout.write(json.dumps(out, sort_keys=True, separators=(",", ":")) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
