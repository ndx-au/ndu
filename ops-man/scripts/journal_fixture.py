"""One synthetic v1 history record for pinned offline Resource Cop checks."""
import json


def slot():
    record = dict(sequence=7, onset=True, action="observe", outcome="observed", dropped=0,
                  frame=dict(timestamp_unix_ms=1700000000300, boot_id="test", monotonic_ms=34,
                             stale=False, sample_age_ms=100, available_bytes=2048, truncated=False,
                             workloads=[dict(id="stage", memory_bytes=1024)]))
    block = (b"RCOP-1\n" + json.dumps(record).encode()).ljust(4088)
    checksum = 0xcbf29ce484222325
    for byte in block:
        checksum = ((checksum ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    return block + checksum.to_bytes(8, "little")
