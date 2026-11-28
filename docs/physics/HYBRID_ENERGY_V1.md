# Engine properties, radiator hardware and causal hybrid energy V1

Status: **experimental native Racing capability**, not an admitted game model.
The generic Pitgun framework is unchanged. Racing Simulator resolves hardware,
fuel and policy; Racing Solver owns causal physical transitions. No era number,
player identity, external code or wall-clock input enters these energy equations.

## Energy flow

```mermaid
flowchart LR
    F[Fuel: mass and LHV] --> Q[Chemical energy]
    Q --> I[ICE shaft work]
    Q --> H[Engine coolant and exhaust heat]
    I --> J[Mechanical junction]
    B[Bounded battery] --> M[Electric motor]
    M --> J
    J --> W[Wheels and vehicle motion]
    W --> D[Drag and rolling losses]
    W --> K[Braking demand]
    K --> X[Friction heat]
    K --> G[Eligible regeneration]
    G --> B
    H --> R[Radiator and ambient]
    M --> L[Explicit conversion losses]
    G --> L
```

The first controller substitutes electrical work inside the old total propulsion
request. It does not add free total boost. Braking remains tire/axle limited;
regeneration replaces part of friction dissipation, not the braking-force demand.
Below clutch-lock speed it is disabled. Charge/deployment losses are explicit
environmental energy terms; battery temperature/ageing is not modeled yet.

## Versioned inputs and boundaries

- `energy_supply::RacingEnergySupplyPolicyV1` binds explicit installed-engine
  revisions to compatible fuel LHV and ICE efficiency. BSFC is derived; the
  approved six central values remain 26/29/32/34/42/46%, not measured full maps.
- `cooling_hardware::RacingCoolingHardwarePolicyV1` supplies actual radiator
  conductances and sizing. It is independent of current efficiency/weather;
  changing efficiency never secretly resizes the radiator or clips temperature.
- `hybrid_hardware::RacingHybridHardwarePolicyV1` binds compatible engine/energy
  revisions, additional chassis mass, electrical parameters/initial state and
  optional chemical-flow limit. No electrical capability comes from an engine
  name or era alone. Only trusted resources may resolve future game capabilities.
- `hybrid_energy::HybridEnergyInputV1` contains validated store, reserve,
  shaft-power/torque, eligible braking, reverse transmission and charge/discharge
  efficiencies, per-lap stored-energy budgets and initial electrical state.
- Optional `maximum_ice_shaft_power_w` is resolved from actual fuel conversion
  and an authored chemical-flow envelope. It is a physical availability bound,
  not a post-solve fuel-consumption clamp.

The native research entry point is
`ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1`.
Hash the base request and enabled electrical input together. Current probes do
this and retain both hardware-policy receipts and physical-input digest. Ordinary
constructors keep no hybrid input and preserve historical serialization/results.
The new capability still needs a declared Model/runtime/catalog identity and
Authority/Verifier admission before any public or career use.

## Equations and state

```text
BSFC [kg/kWh] = 3,600,000 / (eta_ICE * LHV [J/kg])
fuel_burn = BSFC * actual_ICE_work / 3,600,000 + idle_flow * elapsed_time

requested_shaft_work = actual_ICE_work + deployed_electric_shaft_work
braking_wheel_work = friction_brake_work + recovered_wheel_work
recovered_shaft_work = eta_reverse * recovered_wheel_work
delta E_store = eta_charge * recovered_shaft_work
              - electric_shaft_work / eta_discharge - auxiliary_energy

ICE_shaft_cap = eta_ICE * (chemical_power_cap - idle_flow * LHV)
```

The force/motion root includes the flow-limited ICE availability (with thermal,
driver and shift availability) plus motor energy already available in the store.
Root and tire-coupling retries are pure queries and consume no accepted charge.
The accepted segment then updates energy once. Every coupling iteration restarts
from the same lap-initial electrical state; only an accepted lap carries forward.

Per-lap throughput counters reset, stored energy does not. Pits do not recharge.
The first kernel requires explicit zero electrical auxiliaries until service
auxiliary semantics are qualified; the standalone dispatcher supports a bounded
auxiliary draw without borrowing future braking. No ICE charging or MGU-H.
Fuel mass still updates at lap/service boundaries as in the retained Solver.

## Accounting and replay

Accepted lap/result longitudinal ledgers add an optional versioned electrical
block: initial/final state, recovered/deployed work, storage change, conversion
losses and observed peak shaft power/torque. Flow-limited inputs add a bound/
observed-peak/time-at-limit witness. No-store/no-limit records omit these fields.

The mechanical ledger uses actual ICE work, separately recorded electrical shaft
work and recovered wheel energy; reverse drivetrain loss is explicit. Chemical
engine heat/fuel use actual ICE work only. Continuity and all ledgers are checked
even for a recorded fuel-shortfall prefix. Existing unresolved service-velocity
reset energy is not harvested into the battery.

Manufactured tests verify unchanged no-thermal-feedback motion under substitution,
fuel savings from actual replaced work, flow-limited motion, bounded power,
serialization/replay and state carry through pits. Full/partial retained outputs,
independent repeats and zero-native completed-cache byte/mtime proofs accompany
each frozen campaign. None establishes native/WASM equivalence automatically.

## Native evidence and limits

| Study | Native attempts | Result |
|---|---:|---|
| Early radiator development |50|Thermal gates pass; one 100 kg II case misses 5 kg reserve|
| Reserved early validation |81|All finish; bounded I 100 kg/II 105 kg samples pass|
| First coupled hybrid screen |20|Energy chain passes; four-case modern 100 kg gate fails|
| Chemical-flow + hybrid screen |28|All 16 powered cases finish 100 kg with >=5 kg reserve|

Reports and immutable data:

- [Early design](../../experiments/early_cooling_design_v1/RESULTS_V1.md).
- [Reserved early validation](../../experiments/early_cooling_validation_v1/RESULTS_V1.md).
- [First hybrid screen](../../experiments/hybrid_energy_screen_v1/RESULTS_V1.md).
- [Flow-limited screen](../../experiments/modern_flow_limit_v1/RESULTS_V1.md).

The modern screen includes 12 fresh-seed nominal 43-point contexts and four retained
Monza/Montreal 42/46% contexts, including an extreme spent 80/cap 82 reference. They
are V6T mechanical surrogates with 50 kg declared additional mass, not actual V/VI
career vehicles. Minimum powered reserve 11.969 kg. The first deterministic economy
controller is not an optimized deployment strategy or a guaranteed pace gain.

Before game admission: actual technology/hardware gates, broader optional budgets,
modern radiator/battery-thermal and pending tire-source/exchange qualification,
fixed-nine/player field, native/WASM and recovery/Authority/Verifier evidence.
Current early budgets sampled are 8/12 and 12/24; current game preview 5253, saves,
public catalog and hosted environments remain unchanged.

## Literature and authored hypotheses

Primary references and exact versions are listed in
[REFERENCES_HYBRID_V1.json](REFERENCES_HYBRID_V1.json). The constant chemical ceiling
is an order-of-magnitude transfer; RPM/partial-load/per-cylinder and electrical
speed/DC rules are not reproduced. The 4 MJ/120/300 kW, 0.9 conversion, eligible share
and 50 kg hardware choices are explicit research hypotheses, not identified
industrial hardware or FIA conformity. Full efficiency maps and player/agent
energy controls remain future work; simulation efficiency is not lifecycle carbon.
