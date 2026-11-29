# Native hybrid junction — chain passes; modern100kg still needs refinement

Frozen source **2635c39**. **20attempts /5finishedGP /1,118accepted laps**. Remaining15are explicit fuel shortfalls, including retained controls and a repeated shortfall. Six entire historical bridges (two early and four modern) and two fresh full/partial repeats are exact. All accepted-prefix chemical/fuel/thermal/mechanical/electrical/SOC/power/torque/continuity checks pass; no numerical/unexpected failures. Cache replay adds zero subprocess/native calls and preserves57files' bytes/mtimes.

New optional native Solver shaft/store junction substitutes electrical work inside the old total request. Fuel and engine heat use actual ICE work. Store/headroom/reserve/throughput/shaft power/torque/eligible braking and conversion losses are explicit; state survives laps/pits without refills. Frozen initial2MJ is recorded, not regenerated each lap.50kg additional hardware mass is charged to every new comparator. No free boost, chemical-efficiency change or post-solve fuel rebate.

38Solver unit and62physical-kernel tests pass, including seven new controller tests and two coupled manufactured/state/replay tests.163Simulator library tests pass. One adapter hardware/controller binding test and two new screen tests pass; release builds, fmt and strict scoped Clippy pass. Existing four physical-test initializer lint issues were corrected without changing their assertions. No browser/WASM/performance claim.

## Actual100kg, +50kg electrical hardware,300kW mechanical profile

| Circuit / ICE revision | Accepted/planned laps | Finish/last accepted fuel | Electric shaft work | Final store |
|---|---:|---:|---:|---:|
| MONZA / direct_injection_advanced | 53/53 | 2.186kg | 237.13MJ | 0.20MJ |
| MONZA / hybrid_ice_candidate | 53/53 | 6.056kg | 237.60MJ | 0.20MJ |
| MONTREAL / direct_injection_advanced | 62/70 | 1.536kg | 208.66MJ | 0.20MJ |
| MONTREAL / hybrid_ice_candidate | 65/70 | 0.872kg | 218.61MJ | 0.20MJ |

Monza46% finishes53laps with6.056399kg, passing the frozen5kgreserve in that one case. Monza42% finishes with2.185620kg and fails reserve. Montreal42/46% accept62/65of70laps before fuel shortfall. All four120kW comparators still exhaust fuel. The whole four-case modern100kg gate therefore **fails**; do not relabel it from the positive Monza46% case.

These are retained III V6T mechanical surrogates, not complete modern V/VI vehicles. Shaft-request maps and instantaneous chemical-flow availability remain unconstrained by a modern flow envelope. Do not increase battery capacity, efficiencies, braking share or engine efficiency based on this opened cohort.

## Next physical increment

Introduce an explicit versioned engine chemical-flow envelope and derive its usable ICE shaft cap from approved eta/LHV plus the existing idle flow. The motion solve must respect that cap together with causal motor availability; fuel accounting cannot simply clip consumption after computing an unconstrained trajectory. Preserve this cohort, then compare unchanged no-limit controls, flow-only and flow+hybrid in a new frozen protocol. Primary modern reference and its simplified-transfer limits must be documented; a constant envelope is not full FIA compliance.

Early cooling development50GP and reserved81GP remain retained separately, selecting only bounded native I100kg/II105kg development. Current preview5253/saves, game/default, catalog, WASM/Authority/Verifier and deployments remain unchanged. Additional modern-hardware, tire, broader-budget and field qualification remain necessary.
