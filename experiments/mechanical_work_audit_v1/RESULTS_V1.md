# Mechanical work audit — observation qualified, 100kg remains unqualified

Frozen source **7c3c8e6**, read-only native example addition. Four exact retained actual-100kg V6T mechanical surrogates (42/46%, Monza nominal43 and Montreal stress82), plus one fresh Montreal46 repeat. No physical coefficient, recovery, fuel credit, controller or ordinary runtime change.

**5 attempts / 0 complete GP / 270 accepted laps.** All five retain the known fuel-exhaustion outcome. Removing only the observation flag and added per-lap work ledger reproduces all four earlier entire outputs exactly, including receipt, telemetry summaries, thermal/fuel accounting and failure. One independent fresh partial result is exact. Local work/energy invariants and the existing accepted-prefix checks pass.

Completed-cache replay makes zero subprocess/native calls and preserves 16 files byte-for-byte and mtime-for-mtime. One new adapter input-invariance test, four focused protocol tests, release build, fmt and scoped strict Clippy pass. No broad browser/WASM/full-suite or performance claim.

## Accepted-prefix work partition

All energies below are MJ on accepted laps only. Different prefix lengths are not full-GP comparisons; no missing laps are extrapolated. Rolling includes basic rolling resistance and explicitly accounted tire deformation.

| Circuit / ICE efficiency | Laps accepted/planned | Shaft | Drag | Rolling | Friction brakes | Driveline | Clutch | Δ potential + kinetic |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| MONZA / 42% | 48/53 | 1707.75 | 767.83 | 140.34 | 711.98 | 85.39 | 0.028 | 2.19 |
| MONZA / 46% | 50/53 | 1778.72 | 799.94 | 146.17 | 741.45 | 88.93 | 0.028 | 2.19 |
| MONTREAL / 42% | 56/70 | 1692.07 | 920.92 | 125.54 | 555.90 | 84.60 | 0.032 | 5.09 |
| MONTREAL / 46% | 58/70 | 1752.96 | 954.18 | 130.06 | 575.95 | 87.65 | 0.032 | 5.09 |

The partition closes at both physical boundaries:
```text
W_shaft = W_wheel + W_driveline_loss + W_clutch_loss
W_wheel = W_drag + W_rolling + W_friction_brake + ΔE_potential + ΔE_kinetic
```

Monza: drag ~45.0%, friction brakes ~41.7%, rolling ~8.2%, driveline5.0% of shaft work. Montreal stress: drag ~54.4%, brakes ~32.9%, rolling ~7.4%, driveline5.0%. Average accepted shaft demand is ~346kW and ~355kW respectively. Clutch loss is negligible in this cohort. These are accounted model outputs, not proof that every underlying coefficient matches a real vehicle.

Thermal tire ledgers split rolling exactly into base rolling plus deformation: at46%, Monza113.43+32.74=146.17MJ and Montreal101.03+29.03=130.06MJ, modulo <1e-6J rounding. No hidden extra rolling contribution is identified. Work and fuel identities explain the existing burn; no unexplained energy leak is observed in accepted prefixes.

## Recovery opportunity, not a fuel correction

At46%, the accepted prefixes dissipate741.45MJ (Monza50laps) and575.95MJ (Montreal58laps) in friction brakes. Reusing all of that wheel energy losslessly would correspond arithmetically to42.95kg and33.37kg of ICE fuel on those same trajectories, after the current drivetrain ratio. This is deliberately a very loose upper bound. It must never be presented as a predicted saving or applied as a fuel rebate.

An actual model must respect the recoverable axle fraction, mechanical and electrical power/torque limits, braking duration, conversion losses, battery capacity/state, charging chronology, deployment opportunities and auxiliary demand. Changed fuel mass, engine heat and availability also change the trajectory. The evidence supports investigating explicit recovery; it does not establish that a particular battery or current hardware finishes a full GP on100kg.

## Next bounded development

1. Reconcile actual modern hardware/capabilities separately from these III mechanical surrogates; retain the approved engine/fuel values and modern100kg goal.
2. Implement an opt-in conservative hybrid energy junction, bounded store and deterministic economy-oriented controller under#246. Initially substitute electrical power for ICE demand within the existing total request; do not grant free extra propulsion.
3. Validate energy conservation, causal charging/deployment, state carry across laps/pits and deterministic replay before whole-GP/reserve qualification. No electrical credit from an engine name or era number.
4. Keep engine-family heat rejection and tire source/exchange requalification open (#472/#445); only then resume field calibration#496. Hybrid recovery is not a fix for early-car cooling or all non-hybrid fuel cases.

Implementation boundary and primary FIA anchors are in `NEXT_EXPERIMENT.md`. This audit finishes with **OBSERVATION_VALIDATED**, not physics/hybrid/runtime admission. Preview5253 and saves remain unchanged. All artifacts, including five partial outcomes, are retained.
