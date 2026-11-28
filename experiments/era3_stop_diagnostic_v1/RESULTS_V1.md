# Era-III matched stint diagnostic — investigate the tire model

Frozen source **0893b39**, unchanged native executable4738e324 and selected
rolling-heat-065 profile. Same actual exit43 allocation, gear/aero, V6T hardware,
reference driver, seed83051 and140kg. Only the stint plan changes.

**88 complete rows:24 historical imports and64 new single-car GP /4,114 new
laps.** All native/continuity/thermal/service checks pass; minimum finish
reserve9.661884kg. All4 independent entire-data repeats are exact. Cache-only
replay launches zero subprocess/solver calls and preserves bytes+mtimes of178
native/journal/archive/review files. Six new focused design/receipt tests pass.
No physics, coefficient, driver, game, WASM or deployment changes.

## Counterfactual comparison against the retained nine

The original actual-exit H/M one-stop reference was P10 everywhere. The new
H/M/H quarter/half/quarter plan is P1 in11/12 contexts and P6 in Montreal,
against the **previous fixed nine cap43 times on the same seed**. These are
fixed-field counterfactual ranks, not a new coupled ten-car weekend or human
win rates. The soft/medium/hard equal-thirds plan remains worse than H/M/H.
Thus the original last-place reference did not prove player inability to win:
its preparation coverage was insufficient.

Three-stop H/M/H/M nevertheless beats **both sampled mixed-compound two-stop
plans in all12 contexts**. Hard-only three stops also beat hard-only two stops
everywhere. This meets both preregistered≥9/12 triage thresholds:
**INVESTIGATE_MODEL**. Hard-only plans and three-stop witnesses are diagnostics,
not admitted competitive policies. These authored timings are not global optima.

| Circuit | Best sampled two-stop rank | Three-stop gain vs best two (s) | Hard-only three-stop gain vs two (s) |
|---|---:|---:|---:|
| BARCELONA | 1 | 319.1 | 213.8 |
| BUDAPEST | 1 | 301.0 | 130.1 |
| MELBOURNE | 1 | 339.3 | 209.6 |
| MONTREAL | 6 | 317.2 | 175.3 |
| SILVERSTONE | 1 | 323.0 | 193.2 |
| MONZA | 1 | 249.6 | 140.6 |
| ZANDVOORT | 1 | 324.6 | 185.6 |
| SPIELBERG | 1 | 298.0 | 172.6 |
| MEXICO | 1 | 273.2 | 125.5 |
| MONACO | 1 | 224.3 | 55.9 |
| SPA | 1 | 301.8 | 175.2 |
| SAOPAULO | 1 | 324.3 | 197.8 |

The extra stop costs **22 seconds** on every context in this corpus; the
service charge is present in the total. Three-stop mixed gains are224.3–339.3s
net, hard-only gains55.9–213.8s net. Inflating pit cost to hide this result is
not the next step.

## What the telemetry and source establish

At Barcelona, hard-only two vs three stops have mean wear-grip factors0.985
vs0.994, temperature-grip factors0.794 vs0.841, and no near-full-wear laps.
Therefore the benefit is not restricted to avoiding completely worn tires.
The source model multiplies temperature and wear grip factors; high temperature
also increases wear accumulation. Pit service resets surface/carcass to70°C
and wear to0, so the fresh-set benefit includes a thermal reset.

Relevant unchanged implementation:
- `crates/pitgun-racing-solver/src/thermal_physics.rs`, TireHeatParamsV2::step:
  two heat capacities, heat/work balance, temperature-amplified wear.
- `crates/pitgun-racing-solver/src/wear_grip.rs`: progressive direct wear loss.
- `crates/pitgun-racing-solver/src/lib.rs`, effective_mu and
  tire_temperature_grip_factor: multiplicative factors and Gaussian thermal loss.

This identifies a reproducible coupling/parameterization concern for long era-III
stints, **not a proved arithmetic bug, identified real-world tire parameters,
or a causal split of seconds among heat and wear**. Different trajectories,
fuel and lap-boundary forecasts remain coupled. Numerical energy closure does
not establish physical plausibility. A dedicated intervention is needed.

## Next focused step

Before any further field fitting, use a few representative circuits and matched
hard-only plans to compare original, no-direct-temperature-grip,
no-direct-wear-grip and combined diagnostic variants. Keep heat/work and wear
state integration active. This separates the performance couplings without
rewriting engine cooling, energy accounting or driver characteristics.
Freeze a new protocol/policy namespace; retain all variants, source/input/result
hashes and exact repeats. Use the result plus primary physical references to
choose a justified long-stint thermal/performance correction, not a coefficient
chosen solely to force two stops.

Then qualify the correction, revisit complete IA plan coverage (including
H/M/H), and resume III reserved/native/WASM/local admission. Do not rerun a full
nine-driver/era campaign before that decision. Preserve the original836-GP
REFINE result. I/II preview5253 and public environments remain unchanged.

## Retained evidence

Complete source-bound receipts/lap summaries/thermal ledgers and reused-row
archive hashes: `results/diagnostic-v1.json.gz`. SHA256:
`532f8ea5c47e85b1ac83640e3c8bd264dea289e3b25fa057848db15ec89ec8c8`.

`results/review-v1.json` retains all plan/stint diagnostics; completed-cache
proof is `results/resume-v1.json`; `decision-v1.json` binds their hashes and
explicitly denies runtime admission. No run remains active.
