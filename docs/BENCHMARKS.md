# Offline performance measurements

## Results

Windows x64 build 26300, 12 logical CPUs, AMD64 family 25 model 97, Rust
1.100.1 release builds, CPython 3.10.6, SDK 0.1.0-rc.1. The tested Core tree
was `776d3413746b4dbfbf5b5eaf00e767e552255c8e`. Each row shows the **median
of five run-level values**, with 300 warmups and 3,000 measured iterations
per run and per client. The p95 is the nearest-rank percentile of each run.
Throughput is the inverse of mean iteration time in that run.

| Client | p50 µs | p95 µs | Traversals/s | Peak working set MiB |
|---|---:|---:|---:|---:|
| Original Archive Rust | 161.70 | 293.3 | 5,408 | 5.867 |
| SDK Rust | 136.60 | 254.4 | 6,288 | 6.012 |
| Python native extension returning JSON | 137.90 | 244.4 | 6,338 | 15.762 |
| Python typed API | 203.70 | 366.2 | 4,303 | 16.191 |

Compared with original Rust, the SDK's median p95 fell **13.26%**, throughput
rose **16.28%** and peak process memory rose **2.46%**. Both Rust targets
allow at most a 10% increase. The Python rows include the interpreter and
are reported separately. Typed construction adds work and allocations.
This is a local end-to-end parsing and discovery benchmark. It does not
measure network latency, concurrent service capacity or whole-desktop memory.

| Final raw run | Original p95 µs | SDK p95 µs | Change | Memory change |
|---|---:|---:|---:|---:|
| [1](../benchmarks/windows-final-1.json) | 267.5 | 232.0 | −13.27% | +1.99% |
| [2](../benchmarks/windows-final-2.json) | 293.3 | 238.0 | −18.85% | +2.53% |
| [3](../benchmarks/windows-final-3.json) | 329.8 | 269.9 | −18.16% | +2.46% |
| [4](../benchmarks/windows-final-4.json) | 275.4 | 264.4 | −3.99% | +1.92% |
| [5](../benchmarks/windows-final-5.json) | 321.5 | 254.4 | −20.87% | +2.60% |

Each process reads the same small synthetic dashboard, history, classroom,
three boards with a second page, and one assignment. They produce four
courses, seven activities and one ordinary attachment. The original path
uses the original Rust parsers and orchestration from the Windows Archive
baseline with only the local fixture
responder and minimal job support. It uses its original parser dependencies.
The SDK includes discovery state, safety checks and reference invalidation.
The native binding includes Rust serialization. The typed Python path adds
JSON decoding and frozen models. The original private source is read into an
ignored temporary build directory only when `--archive` is supplied.

We collect per-operation nanoseconds with monotonic clocks and Windows peak
working set from the actual child process, including Python's child behind a
venv launcher. Executables run sequentially in a fixed order. Windows CPU
frequency and scheduling were uncontrolled. A slow run is retained. The small
fixture and variation between runs limit generalization to large classrooms.

## What changed

The [first measurement](../benchmarks/before.json) missed both Rust goals.
Its p95 rose from 217.7 to 252.0 µs (+15.76%) and memory rose 13.48%.
Repeated selector compilation and inclusion of the network implementation
in the synthetic executable were avoidable costs. Constant selectors are now
cached per worker. Typed internal transport dispatch lets the linker omit
unused HTTP machinery from the offline benchmark. A synthetic client cannot
fall through to a socket.

After adding missing access checks, three further runs measured p95 changes of
+9.10%, +8.86% and +3.87% ([run 1](../benchmarks/windows-1.json),
[run 2](../benchmarks/windows-2.json), [run 3](../benchmarks/windows-3.json)).
Each used 100 warmups and 1,000 iterations. Inspection showed repeated lookups
of individual attribute names on each DOM ancestor. The final implementation
scans each element's existing attributes in one pass for that check and tracks
the attachment budget incrementally. The final five runs increased sample size
and include the later fixes for explicit denials, conflicting references and
concurrent rediscovery. An earlier iteration measured p95 −7.88% and peak +2.86%.
The stages differ in more than one detail. These measurements support the
combined improvement and do not isolate individual causal contributions.

## Python and cancellation

| Measurement | p50 | p95 | Samples per run |
|---|---:|---:|---:|
| Fresh `import learnus` | 37.33 ms | 43.84 ms | 20 processes |
| Eight clients opening, discovering, reading, cancelling and closing | 0.899 ms | 1.544 ms | 30 batches |
| Closing eight already populated clients via eight workers | 0.192 ms | 0.269 ms | 30 batches |

Cold import starts timing inside a fresh interpreter. It excludes interpreter
startup. The worker measurements include task dispatch. The close-only test
checks that all eight clients subsequently raise `ClosedError`.
As a small-call proxy, repeated idempotent `cancel` averaged 0.99 ns in Rust,
41.78 ns via the native extension and 75.52 ns via the Python facade
(medians of 100,000-call means). Python loop and dispatch costs are included.
This proxy does not estimate an arbitrary FFI crossing or cancellation of
a blocked socket.

## Streaming

A separate loopback server emits fixed 64 KiB synthetic blocks. Every size
has three complete transfers and one cancellation. Complete byte counts and
SHA-256 were checked independently in Python. [Raw records](../benchmarks/stream.json)
include the largest callback, bytes delivered, receipt, duration and process
peak. All callbacks were at most 65,536 bytes.

| Input | Median MiB/s | Median peak MiB | Cancellation to return |
|---|---:|---:|---:|
| 1 MiB | 709.62 | 8.477 | 108.0 µs |
| 64 MiB | 141.54 | 8.676 | 13.8 µs |
| 256 MiB | 128.76 | 8.793 | 3.6 µs |

Median peak increased about 0.32 MiB across a 256-fold change in input.
The single 1 MiB transfer can fit in transport buffering. Prefer the larger
sizes for throughput comparisons. Cancellation starts in the sink once it
receives at least 1 MiB. No cancelled run produced a receipt. A stop while a
network read is blocked may wait until the configured timeout. Separate tests
exercise queue release, partial bodies, failed sinks, timeout and concurrent
close. No school load test was run.

## Reproduce

Install the candidate through [the development workflow](../CONTRIBUTING.md).
The following PowerShell commands recompute the committed statistics and then
rerun the measurements. Use a scratch checkout when preserving raw evidence.

```powershell
python scripts/bench_report.py
foreach ($i in 1..5) {
    python scripts/bench.py --archive $env:ARCHIVE_BASELINE_PATH --count 3000 --warmup 300 --out "benchmarks/windows-final-$i.json"
}
python scripts/stream.py
python scripts/bench_report.py
```

The original comparison requires permission to read the pinned private
Archive commit. Set `ARCHIVE_BASELINE_PATH` to its checkout or provide the
full ID via `--archive-revision` for another checkout of the same repository.
The [harness](../scripts/legacy.py) checks the five original inputs against
`archive_source_sha256` before use. Each Git blob is prefixed with its byte
length as an eight-byte big-endian integer. Private commit IDs are omitted.
Independent developers can run `python scripts/bench.py --out local.json`
for the SDK and both Python paths without Archive. The saved original raw
samples remain available for audit. Fixture hashes, tool versions, sample
counts and platform details are included in each final JSON file.
