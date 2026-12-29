# Linux fixture benchmark

Run `cargo build --release --locked` and set `BROWSER_BIN` to a Chromium-based
browser. Run `python3 benches/measure.py --rust-only` for a standalone check.
For comparison, put the verified original two-server backup and its locked
dependencies under ignored `artifacts/private-baseline/`, then run
`python3 tests/baseline.py` and `python3 benches/measure.py`. The benchmark
writes only process and workload metrics to `artifacts/bench-*.json`.

## Method

One disposable browser profile per implementation and client count. The order
is Rust then Node for one client and Node then Rust for three clients. The
[fixture launcher](../tests/live.py) defines the browser flags. The harness
disables baseline telemetry and CrUX, runs a first tab list and scoped read,
samples 60 seconds of connected idle, and then measures repeated workflows.

A trial runs 20 repetitions per client. Each repetition lists tabs, reads
`#known`, reads `main` as text and checks that the absent selector returns an
error. The batch version puts the same four operations into a single request.
Three-client trials use a start barrier and report wall time for the whole
group. Each configuration has five warmups and 30 measured trials. An assertion
failure stops the benchmark. Response bytes count reserialized JSON results
without the JSON-RPC envelope. Browser and harness processes are excluded.

Linux process sampling sums RSS and PSS from `smaps_rollup` and CPU ticks from
`stat` across the server processes and descendants roughly every 100 ms.
Short-lived children can be missed. Cold initialization, first-call timing
and idle statistics are single observations per configuration. Server startup
is sequential. The fixture checks the origin, scoped text, heading and missing
selector behavior. Response formatting, redaction, and output sizes differ.
Power mode and background activity were uncontrolled. These measurements describe
this fixture only. They cannot establish general speed or full behavior parity.

## Local release run on 2026-12-29

Fedora 45 on x86-64, Linux 7.3.11, Intel Core i7-1065G7, about 15.2 GiB RAM,
Chrome for Testing 160.0.8195.19, Node 24.18.0, Rust 1.101.0 release profile.
The measured binary has SHA-256
`6adf288ac2d6e99117fc16e52dc514493f87730e78479a5e0b788977afe9a698`.
The baseline lockfiles are identified by the private backup's checksum manifest.

## Recorded samples

Each row below summarizes a single client group. CPU is process CPU seconds.
The idle columns use the mean of the 60-second observation. Peak includes both
single calls and batches for Rust. Memory figures are in MiB.

| Server | Clients | Processes | Startup ms | First read ms | Idle RSS | Idle PSS | Peak RSS | Peak PSS | Idle CPU s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Node | 1 | 2 | 1730.3 | 974.8 | 255.7 | 151.7 | 304.2 | 200.2 | 0.01 |
| Rust | 1 | 1 | 278.7 | 66.8 | 35.6 | 33.1 | 36.0 | 33.5 | 0.00 |
| Node | 3 | 6 | 4910.3 | 1447.9 | 768.1 | 451.1 | 1192.7 | 875.7 | 0.03 |
| Rust | 3 | 3 | 248.5 | 20.1 | 107.2 | 87.5 | 108.5 | 88.7 | 0.00 |

The following figures cover 30 warm trials per row. Calls and median result
bytes are per trial. CPU sums all measured trials, excluding warmups.

| Server | Clients | Calls | Median ms | p95 ms | Median bytes | CPU s | Success |
|---|---:|---:|---:|---:|---:|---:|---:|
| Node ordinary | 1 | 80 | 406.1 | 562.7 | 14660 | 8.24 | 30/30 |
| Rust ordinary | 1 | 80 | 257.4 | 476.9 | 17340 | 2.22 | 30/30 |
| Rust batch | 1 | 20 | 210.8 | 336.9 | 12740 | 1.45 | 30/30 |
| Node ordinary | 3 | 240 | 813.0 | 1062.6 | 43980 | 47.11 | 30/30 |
| Rust ordinary | 3 | 240 | 272.9 | 532.8 | 52020 | 6.75 | 30/30 |
| Rust batch | 3 | 60 | 248.7 | 407.2 | 38220 | 4.67 | 30/30 |

The batch workflow reduced four MCP round trips to one per repetition.
The browser still executes the steps in order. A measured zero for idle CPU
means no additional CPU ticks were observed between the two samples.
