# Conservative hybrid increment — specification, not implemented

The work audit validates a read-only observation boundary, not a hybrid vehicle.
Keep the approved six efficiency/LHV pairs and the modern100kg target. The first
hybrid candidate must be separately frozen and tested, never credited against
the already-opened fuel cohort. Actual modern vehicle fixtures and early-engine
heat-rejection sizing remain separate requirements.

## Physical boundary

Add optional typed Racing/Solver energy inputs and state. Absence selects the
historical path exactly. Simulator owns installed technology, resource resolution
and deterministic controller policy; Solver owns causal physical transitions.
No generic framework era number, player identity or leaderboard outcome enters
an energy equation. Do not extract an industrial universal-battery abstraction
before a second domain supplies requirements.

At a declared mechanical shaft junction:

```text
P_requested = P_ICE + P_electric
dm_fuel/dt = P_ICE / (eta_ICE * LHV) + explicit_idle_flow
dE_store/dt = eta_charge * P_regen - P_electric/eta_discharge - P_aux
P_friction_brake = P_total_braking - P_regen_at_wheels
```

All power values must refer to documented physical locations; wheel/shaft and
DC conversions cannot silently share an efficiency. Requested braking remains
bounded by tire/axle capacity. Recuperation cannot exceed actual braking demand,
recoverable axle share, conversion power/torque, remaining per-lap envelope or
available store headroom. Deployment cannot consume future braking, exceed
available energy/reserve or exceed request/power/torque constraints. No charging
from the ICE, MGU-H, pit charger or service reset in this first increment.

The first deterministic controller replaces part of the existing ICE request
with electrical demand; total propulsion request stays capped at the old request.
Recover while braking, deploy where propulsion is requested, retain a bounded
reserve. No extra boost, player mode or learned controller yet. This isolates
energy substitution while still re-solving fuel-mass and thermal feedback.

Charge/discharge losses become explicit heat/environment terms. Fuel chemistry
and engine heat use actual ICE shaft work only. Brake ledger must split into
friction dissipation and recovered mechanical work, without double counting
either in the vehicle/shaft/thermal balance. Do not alter tire rolling/deformation
heat or invent a tire cooling benefit from recuperation.

Declare usable energy, initial energy, reserve, battery/system mass ownership,
charge/discharge powers, conversion efficiencies, auxiliaries and optional
per-lap budgets as separate resource properties with SI units and validation.
Capacity is not per-lap throughput. Initial charge must be recorded and cannot
be refreshed at a lap/pit boundary. Battery state, budgets and controller identity
must survive checkpoints, replay, interruption and agent decision boundaries.

## Primary order-of-magnitude anchors, accessed 28 November 2026

- [FIA 2025 technical regulations, issue3, diagram p53](https://www.fia.com/sites/default/files/documents/fia_2025_formula_1_technical_regulations_-_issue_03_-_2025-04-07.pdf):
  120kW MGU-K mechanical limits, 4MJ usable ES swing, 2MJ/lap MGU-K-to-ES and
  4MJ/lap ES-to-MGU-K flows. MGU-H also exists in this architecture; a kinetic-only
  Pitgun model does not reproduce its whole energy supply.
- [FIA 2026 technical regulations, issue21, C5.2.7–C5.2.11](https://www.fia.com/system/files/documents/fia_2026_f1_regulations_-_section_c_technical_-_iss_21_-_2026-10-19.pdf):
  350kW absolute DC power, 4MJ usable ES swing and 8.5MJ/lap DC recharge ceiling,
  subject to event/session adjustments including7MJ. Deployment is speed-limited;
  mechanical torque is separately bounded. A simple fixed cap is not regulatory
  conformity. The ECU's0.97 conversion convention is not a measured physical
  round-trip efficiency and must not be used as such.

These bracket possible authored capability profiles; they are not current Pitgun
resources. Do not choose the larger limit simply to make100kg pass. Select and
document the vehicle technology first. Reference issue/date/physical measurement
location must accompany any adopted limit. No universal modern fuel limit is
inferred from these electrical provisions.

## Freeze and acceptance before next compute

1. Unit/state tests: no-store exact identity; finite and bounded energy; no energy
   creation; zero/empty/full store; no future energy borrowing; brake split;
   all loss paths; lap/pit/restore continuity and per-lap budget reset semantics.
2. A short native paired diagnostic on retained Monza/Montreal inputs, disabled
   versus enabled, fixed conditions and an independent fresh repeat. Freeze all
   electrical constants and initial energy before calculating. No after-the-fact
   capacity, efficiency or threshold search on this cohort.
3. Complete full-GP validation with actual100kg and unchanged5kg finish reserve,
   including initial/final electrical-energy accounting, tire/cooling/derating
   effects, conservative low/high budgets and actual modern hardware. Any fuel
   shortfall remains explicit and does not become a successful partial run.
4. Fresh circuits/seeds and native/WASM/Authority/Verifier evidence before local
   game or catalog admission. No field fitting against an unqualified profile.

Efficiency maps and player/agent energy controls remain later work#498/#246.
The current audit has implemented none of these electrical transitions.
