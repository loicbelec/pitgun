# Experimental simulation observations

9 December 2026 · framework #417 / #510 · local work, no deployed activation.

Pitgun is a general-purpose deterministic simulation framework. Racing is its
first domain. Energy will test this boundary before a generic contract is stable.
This increment reuses existing execution UUIDs, run digests, rational logical
clocks, artifact identities and canonical JSON digests. It does not introduce a
network service, a second event journal, a schema registry service or a broker.

## Responsibilities

An event records a domain fact. An observation exposes a measured view through an
explicit logical horizon. A decision request associates an observation with an
authorized opportunity, deadline and legal effects. An observation alone never
opens a decision, calls a provider or displays a popup.

`SimulationObservationV1<Payload>` is implemented in `pitgun-contract`. Metadata
binds the concrete execution, native run digest, independently ordered view,
sequence, logical clock, observation horizon, coverage of retained measurements,
exact payload schema identity and optional source-record digests. `payload_digest`
is the canonical content digest. `digest()` binds the **whole** envelope, including
metadata; it is not interchangeable with a payload hash or a native parent hash.

The domain owns payload meaning, units, aggregation/measurement policy, semantic
validation and actions. Provider adapters own prompts, bounded feature selection
and inference limits. The host owns authorization, release horizon and durable
recording before affected work advances. Presentation owns playback and messages.

Coverage is a closed span of **reported measurement times**. A single snapshot has
equal start/end. Overlapping retained histories are allowed. This is not a claim
that every physical sample in the interval was exported or aggregated. A native
lap duration is not a clean pace estimate. No raw telemetry frequency is changed.

## Racing adapter

The payload is the existing `racing-controller-context/v1`, including its policy
digests, 1–5 retained completed laps, measurement phase and consultation reasons.
No second independent calculation of fuel, temperatures or wear is introduced.
Read-only and consultation views use separate streams:

- `racing.player.completed-laps`: zero-based completed-lap sequence, no reasons,
  no asserted source-record linkage. Available after a successful native commit.
- `racing.player.consultations`: native decision sequence, consultation reasons,
  and the exact original native observation digest in `source_records`. The
  native observation/window remains the binding for actions.

The Racing clock uses integer microseconds with epoch 0 and rational tick 1/1.
The schema artifact ID is `racing-controller-context`, version `1.0.0`, and its
digest is calculated from the canonical checked-in schema JSON. This is schema
identity, **not** the physical model version or a Racing Catalog release version.
The native run digest binds the existing runtime/configuration/catalog inputs.

The passive native/WASM API `read_experimental_controlled_racing_observation_json`
does not compute another batch. `read_experimental_controlled_racing_consultation_json` wraps the already pending
native consultation, validates context/parent consistency and calculates digests
in Rust without deserializing caller-supplied observations. Neither API advances
the engine or discovers another decision.
The caller compares the recorded source digest to the original boundary digest;
JavaScript copies Rust digests instead of rebuilding floating-point identities.

The host-provided UUID must correspond to the authorized execution. This local
prototype does not prove that mapping. Buffered future facts must never be released
because compute has run ahead of the authorized playback/logical horizon.

## Schema/catalog handling and compatibility

`schemas/index.json` registers the generic envelope, its Racing composition and
Engineer projection v3 as **experimental**. JSON Schema validates structure; Rust
and adapter semantic checks additionally enforce coverage, history, phases,
parent bindings and content identity. Load known, pinned local schemas; never
fetch a schema URL supplied by a controller during a run.

The observation cursor rejects cross-run/view/clock/schema changes, duplicates
and decreasing horizons transactionally. Gaps are allowed for subscribers that
only consume selected observations. It does not implement an authorization check
or a durable job store. Source references are bounded to 64 and unique; an empty
list asserts no event provenance. Do not invent IDs for lap events.

Existing event/stream formats, v1/v2 Engineer requests, signed grants, runtime
artifacts and catalog releases remain unchanged. A schema address is an identity
and documentation location, not a new endpoint needed by the local client.
Branch changes do not publish schemas/catalogs or deploy services.

## Acceptance and remaining gates

The local qualifier compares actual native/WASM read and consultation envelopes,
parent bindings, context values and compact governed replay evidence. Generic
unit tests cover corrupted content, unsafe numbers, coverage, source references
and cross-run ordering. Source fixtures are checked with locally resolved schemas.

Engineer v3 is the portable provider projection of these facts, not an independent
source of simulation truth. The local client may consume it; the hosted Gemini
v1/v2 endpoint is not implicitly upgraded. Multi-window client orchestration,
playback integration, new signed service admission, model comparison and public
hosting protections remain separate gates. A synthetic payload test is not an
energy simulation or a pypowsybl integration.
