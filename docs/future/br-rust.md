# br-rust · Rust build runner

Remote orchestration remains parked. The standalone [ndu-build](https://github.com/ndx-au/ndu-build) CLI provides the local worker primitive. Follow the [busy-host observation procedure](../build-observation.md) after dedicated trials finish. No deployment or suite migration dependency.

## First experiment

Use one Debian VM as a remote Cargo worker. Submit an immutable source revision plus explicit changes, toolchain pin, target, features, lockfile digest and a bounded build or test request. Return status, diagnostics, timing, revision and artifact hashes through a CLI with JSON output. Keep source credentials and release signing off workers.

Maintain a FIFO queue per eligible host. Admit one job at a time on each host and run different hosts concurrently. Limit Cargo jobs and linker memory inside each job. Check available disk, memory and I/O pressure before accepting new work. Support cancellation, timeouts, abandoned-job cleanup, visible queue position and bounded retries. A lost host must not silently cause a second execution or a local fallback.

Start with Rust only and direct workers. Exclude Kubernetes, other languages and a general-purpose remote shell. Reserve br-go, br-cpp and br-zed as possible future names only.

## Build versus reuse

Compare remote whole-job execution with [sccache distributed compilation](https://github.com/mozilla/sccache/blob/main/docs/DistributedQuickstart.md). A compiler cache may complement queueing. Measure end-to-end elapsed time including source transfer, linking, tests and artifact return. Track peak developer-host RSS, I/O stalls, worker utilization, bytes transferred and cold versus warm caches.

Before proposing implementation, demonstrate two simultaneous submissions serialized on one worker, parallel execution on two workers, reproducible outputs, isolation across projects and clean recovery after cancellation. Require a separate product decision to promote this idea.
