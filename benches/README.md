# Private Linux measurement procedure

Run after the live acceptance test passes. Keep raw samples under ignored
`artifacts/`. Record the revision, exact lockfiles, kernel, CPU, RAM, Brave
build and flags, Node version and Rust release profile. Pin the same power mode.
Alternate implementation order on the same idle machine.

1. Use tests/fixture.py and the disposable profile setup from tests/live.py.
   Reset profile state between trials. Warm the browser and fixture separately.
   Use one pair of baseline servers per client and one release-mode Rust
   process per client. Disable Node telemetry and CrUX. Keep Brave, the fixture
   and harness outside the server process group.
2. Run five warm-ups then at least 30 measured trials for each combination of
   implementation, one or three simultaneous clients and workload. Use a
   synchronization barrier before each concurrent stage. Time with a monotonic
   clock. Report process-cold startup separately from OS cache conditions.
3. Measure spawn to initialized, first list plus scoped read, 60 seconds of
   connected idle, then 20 repetitions of list, read #known, read main as text
   and miss #absent. For Node route list to DevTools and reads to Extras.
   Validate the origin, scoped phrase, error and unchanged fixture. Record
   differences in redaction, Markdown and overlays. Do not compare timings
   for inequivalent results. Repeat batching separately when available.
4. Sample each server process and descendants every 100 ms. Sum simultaneous
   RSS from /proc/PID/status and PSS from smaps_rollup. Record their peak and
   idle mean, process counts and user plus system time deltas from stat in
   clock ticks divided by getconf CLK_TCK. Divide idle CPU seconds by 60 to
   report cores. Record the sampling resolution and any missed short processes.
5. For each trial record elapsed milliseconds per stage, calls, UTF-8 response
   bytes, success and failure category. Report median and nearest-rank p95
   over successful trials plus failures and success rate over all attempts.
   No token claim without a named tokenizer and version.

No measurements yet. The targets in PLAN.md are hypotheses.
