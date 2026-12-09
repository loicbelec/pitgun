# Local Racing context and consultation cadence

8 December 2026. Experimental native/WASM candidate for framework #510/#417.
No physical equation, catalog resource, public service, signing policy, provider
quota, game UI or existing runtime artifact is changed by activating this source
branch locally. The game still uses f223/catalog1.10.7. No model is called here.

## Separate the three decisions

1. The Racing engine captures a bounded observation after each full completed
   player lap, independently of whether any controller is consulted.
2. A declared run policy selects consultation opportunities: events only, every
   lap, or every N laps. Existing configured event/planned reviews can add a reason.
3. Rendering and notifications choose what to show. They cannot generate physics,
   grant an action window or determine consultation cadence.

Gemini's hosted daily quota remains in its provider adapter. It is not a field of
this native policy. A local controller may be consulted each lap while manual UI
remains quiet. Host/provider latency, concurrency and action permissions remain
separate constraints. Model-only comparisons must share an opportunity policy;
complete-Engineer comparisons may vary it but must disclose resources and cadence.

## Opt-in configuration

Add to a local controlled session with service windows and no fixed decision_laps:

```json
{
  "controller_context": {
    "schema_version": "pitgun.racing-controller-context-policy/v1",
    "history_laps": 3
  },
  "consultation": {
    "schema_version": "pitgun.racing-consultation-policy/v1",
    "cadence": { "kind": "every_laps", "interval": 1 }
  }
}
```

`history_laps` is 1–5. `interval` is 1–128. `{"kind":"events_only"}` disables
scheduled consultations while preserving per-lap observations. Without configured
events this intentionally opens no window. Current event/planned-review selectors
are retained; their narrow rival relevance does not suppress scheduled cadence.
Coincident cadence and planned/rival reasons share one pending window.

Both options are omitted by default and skipped in historical serialized configs.
Old observation bytes also omit `context`. Fixed schedules, service eligibility,
proposal binding, exact retry and deadline/fallback semantics remain intact. A new
cadence cannot be changed during a run without changing its initial identity.
No provider URL, daily quota or popup flag is accepted in this policy.

## Context and time semantics

`context` on a new native observation binds its data in the native observation
digest. It includes the applicable context-policy digest, optional consultation
policy digest, finite review reasons and ordered recent completed-lap facts:

- Native lap index, cumulative end time in microseconds and existing lap time in
  milliseconds. This is not a new clean-lap or causal degradation estimate.
- Compound used during the completed lap, actual measured-state compound, and
  `after_lap` versus `after_lap_and_service`. The actual solver service-completed
  fact selects the phase; zero wear or a declared next compound does not.
- Fuel kg, raw wear fraction, surface temperature C, engine temperature C and
  carcass temperature C when the native thermal model supplies it; otherwise null.

Thus a completed soft lap followed by actual service can correctly expose a fresh
medium state. A precomputed next-lap service prefix is excluded. Snapshots are
captured immediately after a successful full lap/service commit, before computing
further player physics. A failed event commit cannot cause a retry to disclose a
physically advanced but unpublished lap; the last committed context is retained. Repeated read/wait calls neither advance nor mutate the frozen observation.

The candidate export `read_experimental_controlled_racing_context_json(handle)`
returns the latest full-lap context and native content digest, or null before a
completed fact. Reading grants no action window. This is a local handle API, not
an authenticated public polling endpoint. Its content digest is not a run identity
or authorization. Actions bind the complete native observation/run, including the
context, and clients must not reconstruct floating-point observation hashes in JS.
Read-only contexts have no review reasons; consultation observations append their
known reasons. A host must still release observations according to its authorized
logical/playback horizon rather than exposing a browser's buffered future.

History is held per session and bounded to five facts; measurement is the latest
fact. The existing action journal retains selected observations/decisions for
replay. This does not change the minimal HQ replay-cache policy or define full
benchmark retention. Existing submission/resource limits still apply.

## Qualification

The unchanged model/catalog1.10.7 is exercised over five laps with the fixed nine
rivals, using a separate candidate WASM and a native probe. Five scenarios:

| Policy/scenario | Full-lap observations | Consultations after laps |
| --- | --- | --- |
| Events only, no event selector | 1,2,3,4,5 | none |
| Every 3 laps | 1,2,3,4,5 | 3 |
| Every lap | 1,2,3,4,5 | 1,2,3,4 |
| Every lap + planned review | 1,2,3,4,5 | 1,2,3,4; first reasons merged |
| Every lap, no player stop planned | 1,2,3,4,5 | 1,2,3,4 |

Full observation bindings and history values match native/WASM exactly. Each
native action history replays exactly. Governed output plus telemetry-summary
**evidence** also matches native/WASM, and the retained f223 WASM produces the
same Keep evidence. Compact completion has no full presentation-result digest;
the checker asserts actual evidence exists and compares its real values. It does
not pass by comparing missing properties. Native full-result digests separately
show Keep physics is unchanged across cadence choices. None of this is a new
Authority/Verifier service verdict or a broad physics calibration.

The largest measured context was 1694 UTF-8 JSON bytes with 3 retained facts (not a
token count or a five-fact peak-memory measurement). Source receipts:

- `experiments/controller_context_v1/acceptance-2026-12-08.json`
- `experiments/controller_context_v1/schema-acceptance-2026-12-08.json`

Final native simulator run: 177 tests passed. Eight context-related checks passed;
format and all public-schema checks passed. Clippy for library/examples passes.
All-target Clippy exposes two unchanged existing test-only lints: the mechanical
borrow in thermal_career.rs and parity_artifact's argument count in lib.rs; they
are not suppressed or changed by this work. An earlier new transport-test fixture
omitted its required decision clock; it was corrected and the final suite is green.

Run the probe/build with the current source and a matching bindgen generator
(Cargo.lock pins 0.2.106; the global 0.2.108 is not interchangeable). Keep candidate
outputs outside the game's frozen public runtime directories. Then:

```sh
node scripts/qualify-controller-context.mjs CANDIDATE_PKG NATIVE_PROBE NEW_EMPTY_OUTPUT [FROZEN_BRIDGE FROZEN_WASM]
python scripts/check-controller-context-evidence.py OUTPUT
python scripts/validate-schemas.py
```

`NATIVE_PROBE` is the release example `racing_context_probe`. Both old-runtime
arguments are required to claim retained-runtime comparison. The qualifier uses
compact replay, not presentation-history materialization, and records actual
runtime/bindings/probe byte hashes. Public schema checks do not deploy schemas.
The source evidence keeps metadata/history; original inputs and compact evidence
remain in the private operator directory. Provider/remote-service calls: 0.

## Remaining gates

9 December: the [shared observation envelope](SIMULATION_OBSERVATION_V1.md), native/WASM
passive and pending-consultation views, portable Racing vectors and experimental
Engineer-v3 schema are implemented locally. They reuse this context without
changing its existing bytes or the physical model. Their separate qualification
is recorded in `experiments/controller_context_v1/observation-acceptance-2026-12-09.json`.

- Engineer observation v3 projection, strict clients and portable artifact export;
  these native context schemas are not yet a provider request accepted by the game.
- Local Ollama/Pit Wall connection with real playback-clock eligibility, durable
  jobs, multi-window recovery and concise display of useful interventions. No
  extra native observation should imply a popup or a provider request automatically.
- Applicable model cards, complete relevant rival observations/current gaps,
  and configured versus total estimated pit cost, as scoped in #510. Existing
  narrow rival evidence is not secretly expanded by this cadence experiment.
- Signed service permissions and new-runtime admission before official use. The
  existing Authority config equality rejects arbitrary extra candidate options;
  no old signed grant authorizes this new cadence by implication.
- Model comparison/evaluation and controlled hosting/isolation before any ranked
  public BYO claim. Generic cross-domain schema stability remains a separate gate.
