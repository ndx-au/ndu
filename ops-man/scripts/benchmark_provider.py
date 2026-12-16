"""Executable synthetic providers installed only in the benchmark's private PATH."""

import json
import os
from pathlib import Path
import resource
import sys
import time


def history():
    now = time.time_ns() // 1_000_000
    records = [
        dict(sequence=1000-i, onset=False, dropped=0, action="sample", outcome="ok",
             frame=dict(boot_id="sample", monotonic_ms=10000-i, timestamp_unix_ms=now-i,
                        sample_age_ms=i, stale=False, truncated=False,
                        available_bytes=4 << 30))
        for i in range(1000)
    ]
    records[0]["frame"]["workloads"] = [
        dict(id=f"build-{i:03}", memory_bytes=(i + 1) << 20) for i in range(100)
    ]
    return dict(schema_version=1, records=records)


def services():
    now = time.monotonic_ns()
    return [
        dict(id=f"svc-{i:03}", state="waiting" if i == 0 else "ready",
             reason="Capacity" if i == 0 else "Active", min_awake_seconds=60,
             observed_ns=now, freshness="live", can_wake=False)
        for i in range(100)
    ]


if __name__ == "__main__":
    name = Path(sys.argv[0]).name
    args = dict(rcop=["incidents", "--history", "--last", "1000", "--json"],
                sleepi=["status"])
    if sys.argv[1:] != args[name]:
        raise SystemExit(2)
    if os.environ.get("STALL") in (name, "both"):
        time.sleep(10)
    print(json.dumps(history() if name == "rcop" else services()), flush=True)
    # Capture short-lived clients even if an external /proc sampler misses them.
    # ru_maxrss may include the fork parent's pre-exec RSS on Linux.
    peak = next(int(line.split()[1]) for line in Path("/proc/self/status")
                .read_text().splitlines() if line.startswith("VmHWM:"))
    usage = resource.getrusage(resource.RUSAGE_SELF)
    sample = dict(time=time.monotonic(), cpu_s=usage.ru_utime+usage.ru_stime,
                  rss_kib=peak, fds=len(os.listdir("/proc/self/fd"))-1,
                  children=len(Path("/proc/thread-self/children").read_text().split()))
    with open(name + ".jsonl", "a") as output:
        print(json.dumps(sample), file=output)
