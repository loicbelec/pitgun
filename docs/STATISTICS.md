# Streaming statistics

Can a calculation survive a pause without keeping every sample? Try it
with five synthetic meter readings. No model, game server or network source
is involved.

```sh
cargo run --locked -p pitgun-core --example observed_power_windows
```

```text
Window 1 · 3 usable readings · mean 160 MW · peak 170 MW
Window 2 · no usable readings
```

The [example](../crates/pitgun-core/examples/observed_power_windows.rs) uses
two different boundaries.

| Input | Values in MW | Meaning |
|---|---|---|
| Batch A | 150 good, 990 bad | Keep 150. Pause with the window open. |
| Batch B | 160 degraded, 170 good | Resume with the saved state. Report the first window. |
| New window | 0 with no signal | Report a missing mean. The system has no evidence of zero power. |

A batch tells you **when values arrived together**. A window tells you
**which values answer a question**. The application can choose a lap, a
section or a grid interval. It also owns the unit, stream identity, order,
timestamps and disclosure horizon.

## Choose the narrowest operation

| Input and purpose | Rust entry point | Behaviour |
|---|---|---|
| Finite scalar values in order | [OnlineStats](../crates/pitgun-core/src/statistics.rs) | Fixed state for count, sum, mean, extrema and population standard deviation. |
| Typed frames, one parameter | [usable_parameter_values](../crates/pitgun-core/src/telemetry_aggregate.rs) | Iterator over eligible values. Feed it to the accumulator without creating a second series. |
| Reproduce a V1 artifact | [aggregate_telemetry_parameter](../crates/pitgun-core/src/telemetry_aggregate.rs) | Same eligibility, specialized maximum and checked count. Empty input returns an error. |
| Events identified by channel | [SegmentAggregateProcessor](../crates/pitgun-core/src/segment.rs) | A changed finite key starts a new segment. One accumulator per distinct target. Emits selected fields in configuration order. |

For typed frames, every matching good or degraded sample counts, in input
order. The V1 conversion accepts numeric strings and booleans. Failed
conversions and non-finite results are skipped. Treat units and expected
types as an admission policy upstream. The legacy event format has no quality
field. Filter invalid measurements before converting to events.

The empty count and sum are zero. Extrema, mean and deviation are absent.
One valid value has zero deviation. The mean weights samples equally, which
can be misleading for irregularly spaced power readings. Computing energy
requires durations and an explicit integration rule. Summing readings in MW
does not yield MWh.

### What the accumulator stores

For a new sample x and updated count n, Welford's recurrence updates the
mean and the sum of squared deviations M2 in input order.

```text
delta = x - old_mean
mean  = old_mean + delta / n
M2    = old_M2 + delta * (x - mean)
population standard deviation = sqrt(M2 / n)
```

The count, sum, mean, M2 and two extrema suffice. Keep finite physical
values within the numerical range of the intermediate operations. Copying
the state and continuing from the next sample preserves the arithmetic
order. Reordering or combining independently rounded summaries may change
the answer. This in-memory state has no durable wire format. A persistent
checkpoint would also need the input position and a versioned definition of
the window. V1 [derived metrics](../crates/pitgun-contract/src/metrics.rs)
still publish only a maximum.

### Existing event semantics

An invalid key leaves the open segment unchanged. Before the first valid
key, values are ignored. Within a segment, start and end timestamps are the
extrema of all events except rejected keys, even for unselected channels.
Only finite target readings update statistics. A repeated key after a
different segment opens a new window. For duplicate targets, the last
metric selection applies to each output slot. The two emission flags
control changes and the final flush independently.

## Review of the existing components · 21 December 2026

| Component | Decision |
|---|---|
| Ordered numerical reductions | Keep the incremental arithmetic. Reuse channel state instead of allocating channel names per reading. |
| Versioned maximum | Keep the fast path. Share eligibility with the new statistics and preserve replay. |
| [Formula processor](../crates/pitgun-core/src/formula/processor.rs) | Keep for batch-local formulae. It uses the last value of each dependency in the batch. Arbitrary transport splits can change its output. Exclude it from cross-batch metrics until an alignment rule exists. |
| [Live pipeline](../crates/pitgun-core/src/pipeline.rs) | A single inbox replaces per-receiver polling. Test finite sources, rollback and restart. Keep live arrival order outside deterministic replay. Ingress is still unbounded. A slow subscriber can lose its subscription. |
| [Operational counters](../crates/pitgun-core/src/io.rs) | Wall-clock throughput and arrival diagnostics stay separate from logical simulation time. |
| Racing and grid adapters | Keep the meaning of a lap, threshold or overload in the domain. Check the cost of integration before adding a dependency to a simulation worker. |

## Reproduce the checks

```sh
cargo test --locked -p pitgun-core
cargo run --locked -p pitgun-core --example observed_segment_aggregation
# With Node.js and the Rust wasm32-unknown-unknown target installed
bash scripts/check-statistics-parity.sh
cargo bench --locked -p pitgun-core --bench statistics
```

The [compatibility tests](../crates/pitgun-core/tests/statistics_compatibility.rs)
include all 512 partitions of ten ordered events, empty batches, repeated EOF,
quality and numeric conversion, duplicate targets and a pause at every sample
of an offset series. The [native/WASM check](../scripts/check-statistics-parity.sh)
compares 318 outputs by bit pattern on a fixed synthetic vector. It covers
the scalar accumulator only. It does not establish universal floating-point
portability, or exercise the browser renderer or the game worker.

### Local measurements

Rust 1.89.0, macOS arm64, Criterion 0.5.1, release, 30 samples per case.
The [fixture](../crates/pitgun-core/benches/statistics.rs) builds 53 windows
of 704 readings per channel with eight channels. Before timing, it checks
the event and typed paths on the same values. Each estimate covers the
complete fixture. Setup and data generation are excluded.

| Case | Original at 26ac65a | Candidate at 644acd4 | Repeat |
|---|---:|---:|---:|
| Named events, six statistics on one target | 8.223 ms | 2.236 ms | 2.200 ms |
| Named events, six statistics on eight targets | 14.247 ms | 3.797 ms | 3.716 ms |
| Typed V1 maximum, one parameter | 187 µs | 166 µs | 191 µs |
| Typed six statistics, one parameter | — | — | 205 µs |

The named-event path takes roughly 73% less time in both trials. The V1
timings vary enough that we make no speed claim. The typed path reads
pre-grouped windows, whereas the event processor detects keys and emits
owned records. Use the same row for comparisons. No game execution,
model latency, memory reduction or full-race speedup is measured here.

The next integration check should compare one Racing summary against the
existing post-session evidence with identical inputs, sample cadence and
accepted decisions. Keep UI series and an observation's release horizon
independent. See [from measurements to model context](OBSERVATIONS_AND_CONTEXT.md).
