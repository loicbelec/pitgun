# From measurements to model context

Pitgun started with real-time telemetry processing. A simulation is one source of
those measurements. This guide follows a statistic, then shows how an
interactive host can turn evidence into a bounded question. You can inspect
the examples in this repository without a game account.

[Current and proposed data paths · editable draw.io](img/context.drawio)
· [Connect permissions](../apps/pitgun-cli/CONNECT.md#before-you-pair)
· [Cross-domain review](FRAMEWORK_AUDIT_2026-12-19.md)

## 1. Reproduce a measurement

From a source checkout with stable Rust, run

```sh
cargo run --locked -p pitgun-cli -- demo racing --seed 42 --output ./pitgun-quickstart-run
```

Look for these lines in the output of `racing.single-lap@1.0.0`.

```text
frames      427 in 7 batches
metric      racing.observed-maximum-speed = 355.60 km/h
replay      OK
verification VERIFIED
```

How can you check the speed? The [demo](../apps/pitgun-cli/src/demo/racing.rs)
chooses a parameter. A [generic reducer](../crates/pitgun-core/src/telemetry_aggregate.rs)
keeps a count and the greatest usable finite number for that parameter.
The [replay reader](../apps/pitgun-cli/src/replay.rs) recalculates the metric.
No usable sample is an error. A missing speed should never silently become
0 km/h. The [quickstart](QUICKSTART.md) includes a deliberate verification
failure.

The maximum is the greatest **observed** speed. It cannot establish the speed
between two samples. Similarly, a peak power loss over a lap cannot tell us
whether that loss occurred on a particular straight. The interval and units
are part of the meaning of a statistic.

For an example with two batches and a missing reading, try
[online power statistics](STATISTICS.md). The same eligibility rule feeds
the V1 maximum and the optional in-memory summary. The other statistics
remain outside the versioned V1 artifact.

## 2. Inspect an interactive request

The standalone demo ends at verification. Interactive applications add
an optional path.

```mermaid
flowchart LR
    A[Measurements] --> B[Domain summary]
    B --> C[Observation]
    C --> D{Request due?}
    D -->|No| E[Continue]
    D -->|Yes| F[Scoped mission]
    F --> G[Connect adapter]
    G --> H[Model or rule]
    H --> I{Host validates}
    I -->|Advice| J[Show to user]
    I -->|Permitted action| K[Record and apply]
    I -->|Invalid or late| L[Follow host policy]
```

An [experimental observation](../crates/pitgun-contract/src/observation.rs)
binds a typed payload to an execution, logical clock, sequence, covered
interval, disclosure horizon, schema identity and source digests. The
observation alone cannot schedule a model call. The host decides when to
ask, what operation is permitted and when the answer expires.

**One person can have two tasks.** In Racing, the Performance Analyst can
suggest the next practice plan and review a completed session. Those jobs
use the same team assignment with different contracts.

| Inspect | Before FP2 | After FP2 |
|---|---|---|
| Operation | `practice-plan` | `post-session` |
| Available facts | Draft, permitted options, budget, bonuses, revealed FP1 evidence | Eligible completed laps, setup, measured losses and an optional paired comparison |
| Example question | Which offered change should we test? | Was the same deficit measured twice? |
| Allowed output | Offered adjustment, tyre programme, measure and reason | Observation, hypothesis, limitation and follow-up |
| Effect | The player can apply a draft, then start separately | The player can review the advice |
| Source | [Input](../apps/pitgun-cli/src/connect/practice-input.json) · [adapter](../apps/pitgun-cli/src/connect/practice.rs) | [Input](../apps/pitgun-cli/src/connect/performance-input.json) · [adapter](../apps/pitgun-cli/src/connect/analyst.rs) |

Trace a field from the schema to the model. A power loss of 325 basis points
becomes 3.25% in the Racing projection. A missing reading stays unknown.
The [provider client](../crates/pitgun-connect/src/ollama.rs) assembles
the instructions, projected facts and output schema. The MCP observation,
provider request and accepted outcome are three different records.

Try the [adapter tests](../apps/pitgun-cli/CONNECT.md#before-you-pair).
Then inspect the [strategy adapter](../apps/pitgun-cli/src/connect/racing.rs).
The Rust model path supports the v1/v2 strategy inputs in this checkout.
The experimental v3 path has a deterministic reference handler only.

The [Monza decision brief](../experiments/strategy_windows_v1/DECISION_CONTEXT.md)
is a separate native experiment. Its adapter translates a frozen observation
into possible changes to the remaining plan. The model can cite a measurement
by key. Neither the pairing protocol nor the live prompt uses this profile yet.

## 3. Change the domain

The [IEEE 14 example](../experiments/grid_connect/README.md) sends the same
synthetic grid measurement under two permissions. The analyst can assess
a threshold crossing. A controller can propose 0 or 15 MW of discharge for
the next interval. The host knows the next load and withholds it from the
participant. The test uses deterministic rules and a local host.

The participant can check schema identities and permissions in both domains.
The meaning of an overloaded line, like the meaning of a tyre window, belongs
to the domain. A successful dispatch in this example establishes neither
optimal control nor a general hosted verification service.

## 4. Engineering review · 21 December 2026

| Existing component | Keep | Qualification before reuse |
|---|---|---|
| [Segment processor](../crates/pitgun-core/src/segment.rs) | Incremental count, extrema, mean, sum and population standard deviation | Check boundary samples, missing keys, final flush, ordering and resumption across arbitrary batch splits. |
| [Typed aggregate](../crates/pitgun-core/src/telemetry_aggregate.rs) and [metric contract](../crates/pitgun-contract/src/metrics.rs) | Quality filtering, explicit missing data, versioned maximum | The older segment statistics are not part of this V1 metric contract. Preserve V1 replay. |
| [Formula processor](../crates/pitgun-core/src/formula/processor.rs) and [pipeline](../crates/pitgun-core/src/pipeline.rs) | Observed-data processing | Measure small synchronous reducers separately from asynchronous ingestion before choosing a WASM dependency. |
| Observation and [participant](../crates/pitgun-connect/src/contract.rs) | Domain-neutral envelope and compiled adapters | Check horizon, units, permissions, cancellation and expiry per operation. |
| Racing, grid and provider adapters | Domain-specific summaries, thresholds and projections | Compare actual model-visible facts before claiming equivalent inputs. |

### Next qualification gates

1. **Facts.** Capture the same synthetic request on each route. Compare
   evidence horizon, field names, units, missingness, rounding, precision and
   allowed outputs. Inspect the final provider input after projection. Keep
   prompts and grants separate. A model allowlist is local configuration.
   The [ten Racing examples](../apps/pitgun-cli/CONNECT.md#what-the-model-sees)
   cover practice plans, live and final advice, and strategy proposals. Tests
   check parsed values, instructions, prompt versions and response schemas
   before inference. A generic context profile remains a design proposal.
2. **Cost.** Compare an unchanged weekend with analysis disabled, enabled
   and enabled with candidate reducers. Hold the physics step, sample cadence,
   inputs and applied action log fixed. Record WASM capacity, browser peak
   RSS, JS allocations, task latency and bytes at each boundary separately.
   Never infer total memory from the size of a JSON document.
3. **Reproduction.** Change batch sizes, interrupt and resume at a boundary,
   replay without inference, and compare metrics, event order and outcomes.
   Record the effective choices. Model inference can vary on identical inputs.
4. **Portability.** Repeat across several grid intervals, with charge,
   discharge and a missed deadline. Resolve numerical tolerances separately
   for each domain before publishing contracts through the existing catalog.

Keep full telemetry out of the model request. A future observation pipeline
should retain only the running state and bounded summaries it needs. The
application decides how much telemetry its charts need independently.
