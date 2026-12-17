# P29 installed provider controls

The harness installs an offline Linux x86-64 release into two private homes. It signs the manifest with a disposable Ed25519 key, pins the public key on install and checks each installed asset against its SHA-256 digest. A network namespace provides loopback for the installed brokers and their private test directory. Resource Cop runs with the governor disabled. The Sleepi daemon controls a disposable HTTP service.

## Reproduce

Run from the repository root with Linux x86-64, the offline Cargo dependencies available, and permission to create a user and network namespace. Set `NDU_TRIAL_SCRATCH` to an absolute scratch directory. Verify the signed revision before building.

```sh
git verify-commit HEAD
job=$(mktemp -d "${NDU_TRIAL_SCRATCH:?}/job.XXXXXXXX")
export TMPDIR="$job" TMP="$job" TEMP="$job" CARGO_TARGET_DIR="$job/target"
cargo build --offline --locked -j1 \
  -p ndx-dev-utils -p ops-mon -p ops-man -p sleepi -p rcop -p resource-copd --bins
cc -Wall -Wextra -Werror -fPIC -shared scripts/m7-provider-cpu.c -o "$job/cpu-probe.so"
unshare -Urn sh -ec '
  ip link set lo up
  umask 077
  python3 -B scripts/m7-provider-package.py "$TMPDIR" "$CARGO_TARGET_DIR/debug"
  python3 -B scripts/m7-provider-controls.py "$TMPDIR"
'
```

The harness records source ages and sanitized provider values in standard output. The job directory contains the counter trace, installer logs, broker logs and PTY transcripts. Use `--viewer-only` for the installed viewer pause and resume check, `--cancel-only` for the pending sampler check by itself, or `--expect-retained` on an installed candidate from before `28ad062` to verify the same decision rejects the old behavior.

## Measurement and controls

The CPU probe takes an independent first-line Linux counter reading immediately before the real producer's `/proc/stat` read. It records the monotonic timestamp and the producer PID. The comparison uses the last two of the three polls in the producer's 200 ms sampling stream and matches the trace group to the receiving broker's observation time minus source age. The last traced counter read must precede that estimate by at most 350 ms. CPU windows that overlap a workload transition are discarded. The allocation stage waits for the worker to report at least 256 MiB of resident memory. The busy percentage excludes idle and I/O wait. The check allows 3 percentage points of variation and a 170–500 ms measurement window. Available memory is compared to `MemAvailable` read at the receiver with a 192 MiB bound. Both metrics are system-wide. The allocation touches 256 MiB, and the CPU worker occupies one logical CPU while scheduled. The load stages serve as time labels for the comparison because other host work can change the system-wide totals.

The pending-child control installs a test sampler that records its PID and holds the broker's read open. The persistent broker must reap the child within 300 ms of closing the final subscription, then remain available. The known-bad signed revision `364e56c` took 1,975 ms. The signed `421b87e` package, containing the cancellation fix `28ad062`, took 30 ms in the same check.

At signed `421b87e`, all three real providers reached the second installed broker. The Ops Mon PTY rendered the remote CPU and available memory. The Ops Man PTY rendered live CPU and memory, Resource Cop normal pressure and Sleepi's asleep count. The receiver initially saw source ages of 26 ms for Ops Mon, 306 ms for Resource Cop and 455 ms for Sleepi.

| Workload | Received CPU | Independent CPU | Memory difference | Source age |
| --- | ---: | ---: | ---: | ---: |
| Idle | 9.76% | 9.76% | 1.5 MiB | 26 ms |
| One busy worker | 47.34% | 47.34% | 0.04 MiB | 11 ms |
| Busy worker with 256 MiB held | 39.05% | 39.05% | 7.9 MiB | 10 ms |
| Worker and allocation released | 13.37% | 13.37% | 0.5 MiB | 20 ms |

The CPU windows were 205–206 ms. The slow reader first received sequence 0 and then sequence 5, matching the healthy reference. The same assertion rejected a sequential intermediate delivery. An empty advertised peer validated without metrics. A replayed measured zero aged from 14,022 to 15,306 ms without changing sequence. The receiver rejected both a private network field and an unsupported envelope version.

The viewer backpressure control sends `SIGSTOP` to the installed Ops Man process and confirms it stopped. It waits for the independent receiver subscription to reach at least four sequences beyond the viewer's displayed sequence, then sends `SIGCONT`. The check reconstructs each completed terminal draw for three seconds after resume. Any newly displayed sequence below the receiver's last confirmed sequence fails. A new draw must show fresh CPU with an age of at most five seconds. A synthetic intermediate render is also fed to the same assertion. On signed `421b87e`, the viewer stopped at sequence 3 while the receiver advanced to 7. The resumed viewer displayed stale sequence 4 with CPU age 15,125 ms and failed the check. After reinstalling signed `6fd2987`, the targeted run stopped at sequence 1 while the receiver advanced to 5. The first and only new draw showed fresh sequence 5 with CPU age 573 ms. The combined run stopped at sequence 3 and resumed on the receiver's sequence 7, fresh with CPU age 613 ms. The same assertion rejected a deliberately queued intermediate draw in both runs.

Resource Cop remained available to its local snapshot command in standalone mode and returned to the receiver on automatic restart at 471 ms source age. A sample injected at 51,000 ms source age was read at 55,698 ms, and replay, unsupported version and private fields failed to refresh it. Holding a partial ingress frame closed the connection in 2,062 ms. The aggregate expired 9.95 seconds after injection with Ops Mon and Sleepi still reporting.

The installed Sleepi wake reached the receiver at 429 ms source age with one awake and zero asleep. Unsupported, expired and private responses omitted only the Sleepi aggregate while Ops Mon continued. A partial passive response timed out in 507 ms. Shutting the broker down while another partial response was pending closed the connection in 16 ms.

Removing the installed Ops Mon sampler removed its provider while Resource Cop and Sleepi continued. A controlled warmup response preserved available memory and omitted CPU. The installed `ops-mon --sample` succeeded with the broker absent, and the same check rejected a substitute local sampler that required the broker socket. The combined invocation exited successfully. [Ops Mon](https://github.com/ndx-au/ndu/issues/170) [Resource Cop](https://github.com/ndx-au/ndu/issues/171) [Sleepi](https://github.com/ndx-au/ndu/issues/172) [Integrated gate](https://github.com/ndx-au/ndu/issues/173)
