# Five-era candidate assembly —5 December2026

The release candidate is catalog1.10.7/model0.16.7, profile1.6.0 and service
control policy3.6.0. Earlier immutable catalogs and runtimes remain unchanged.
It is a game qualification, not an industrial model identification.

## Qualification status

-150kg era-IV proposal: **REFINE**. Four preregistered ceiling/downforce1 stress
  controls invalidate it: two fuel-depleted races; two finish below5kg reserve.
  Keep all47rows and the original acceptance criteria. No coefficient retuning.
-160kg successor: all47 actual indexed cases pass, minimum7.445266kg reserve,
  monotonic fuel, residual checks and two exact repeats. Cache resume makes zero
  calls and preserves every row. See results/fuel160-v1.json.
-28-case full-car native/WASM matrix at57e3: exact, including two fresh repeats.
  Cache resume performs zero native calls; all28 compressed rows remain unchanged.
  See results/portable-native-wasm-v1.json. This covers the ordinary solver;
  signed live interventions have their separate HTTP/Verifier acceptance. The
  repaired16d0396/f22314c7 runtime also passes all28 with a zero-call resume; see
  results/portable-native-wasm-final-v1.json.
-HTTP integration exposed a live-replacement compound mismatch. The new
  candidate must compile delegated sets using its actual era-specific operating
  policy and portable arithmetic, just like its initial thermal model. Historical
  service identities retain their original compiler. After the repair, keep/pit/timeout are independently VERIFIED; six altered
  histories are rejected and corrupt server bytes remain PENDING then recover.
-Linux native CI has a full Sakhir/Pedro and three hybrid-mode result identity
  anchor. The complete Linux test suite (including these anchors) passes at1827db0.
  Golden Node/WASM and hermetic scenario-to-VERIFIED also pass. Two final style
  diagnostics require this nonphysical cleanup before whole CI becomes green.

## Recorded electrical telemetry

`pitgun.racing-hybrid-telemetry/v1` is read-only data from accepted Rust segments.
Only hybrid hardware emits it; presentation reads observations up to its cursor.

| Native channel | Unit | Meaning |
|---|---|---|
|5120 sim.battery_soc_pct|%|Stored energy divided by capacity; current4MJ pack retains a5% protected floor|
|5121 sim.battery_energy_j|J|Recorded storage at segment start|
|5122 sim.battery_recovery_w|W|Accepted charged-store energy/segment duration, after charge losses|
|5123 sim.battery_deployment_w|W|Accepted energy delivered to the shaft/segment duration|

No UI integration reconstructs energy from these channels. Final accounting
comes from native ledgers, including charge/discharge losses and residual checks.
The sidecar is skipped in historical serialized solver results. No live energy
control is added. Current hybrid hardware is a kinetic-only game abstraction;
no claim of FIA-regulation equivalence or a complete MGU-H thermal cycle.

## Evidence and delivery

Raw qualification rows, failed diagnostics, executable/WASM hashes and resume
proofs stay in `.maintenance/five-era-release-2026-12-05.local` outside Git.
Commit compact summaries; preserve failures and source identities. Runtime
admission, catalog publication, retained artifact installation and independent
signed replay are mandatory separate staging checks. Production is outside scope.
The existing tire-carcass research temperature guard remains an open model limit;
this game delivery must not silently close or relax it.
