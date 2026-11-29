# Frozen thermal candidate validation — do not replace the shared profile

Native protocol/source **cee045f**. Candidate remains exactly
`6b966694f2d005f9d40969057f6f59f3f3a5ca24960a69dcb46688ba4a78ce01`.
No coefficient or criterion changed during this validation. Three eras ran
serially with one native process, separately pinned I/II and III adapters.

**114 attempts,113 completed GP,6,667 accepted laps.** One incomplete trajectory
is explicitly fuel depletion; all completed rows pass native numerical,
energy/thermal/service/boundary checks. All6 full-data fresh repeats are exact.
108 unique input resolutions form54 paired preparations: only the candidate
capacity/exchange fields differ. I/II100kg and III140kg stay fixed per pair.

## Legacy regression and nominal III behavior

Times are best of the four sampled **legal** plans under each policy, same
vehicle/budget/driver/seed; positive change is slower. This is not a player
win rate or a new nine-car calibration.

| Era | Actual stage | Circuit | Candidate time change | Regression gate |
|---|---|---|---:|---|
| 1 | entry | MONZA | +4.83% | FAIL |
| 1 | entry | SILVERSTONE | +6.25% | FAIL |
| 2 | entry | MONZA | +4.82% | FAIL |
| 2 | entry | SILVERSTONE | +6.25% | FAIL |
| 2 | exit | MONZA | -1.55% | PASS |
| 2 | exit | SILVERSTONE | -1.03% | PASS |
| 3 | exit | MONTREAL | -9.73% | PASS |
| 3 | exit | SAOPAULO | -11.84% | PASS |

The original V8 entry cars inI andII become4.8–6.3% slower. At Monza, hard-only
mean tread temperature falls82.2→68.9°C and temperature-only grip0.835→0.683;
soft-only falls83.1→68.3°C and0.932→0.795. No sampled legal plan meets the
preregistered time/grip preservation guard in those four entry scenarios.
The developed V8 era-II exit improves by1.0–1.6% and passes both contexts.
The tire coefficient set identified on the high-performance reference is
therefore not a justified uniform replacement across these operating regimes.
This comparison does not isolate engine power from all other vehicle/load
changes; matched hardware/load tests are the appropriate next development.

At nominal IIIexit43 on Montreal and SãoPaulo, **all three compounds** meet the
usable-compound checks in these diagnostics, on fresh seed84031. Best sampled
legal times improve9.7% and11.8%. Three-stop H/M/H/M loses26.49s and23.41s to
best legal1/2stop plans, including the newly covered equal-thirds H/M/H plan.
The practical thermal and non-universal-three-stop gates pass. These positives
remain bounded evidence; they do not override entry or fuel failures.

## Fuel scope is requalified by physics changes

At IIImax82/spent80, Charles, seed84047, candidate140kg at Montreal accepts68
laps, then cannot traverse lap69/70: required2.034959kg, available0.213685kg.
SãoPaulo's corresponding candidate finishes with1.117367kg. Four unique
nominal Montreal candidate cases finish with4.48–4.74kg, below the unchanged5kg
reserve gate (one exact repeat duplicates that evidence). In total there are
five unique completed cases below reserve, plus the incomplete stress case.

The old profile's140kg screen did not qualify the revised profile's higher
performance/shaft work. No BSFC, depletion rule or charge was adjusted to hide
these outcomes. Future work must requalify a common conservative IIIcharge for
player/all nine, without reopening deferred fuel-map/economy gameplay (#498).
An extra mass changes the physical trajectory, so simple arithmetic is not a
new reserve proof.

## Decision and next development boundary

**REFINE / DO_NOT_REPLACE_SHARED_PROFILE.** Legacy legal-plan regression and
finish/reserve gates fail; nominal IIIthermal and stint checks pass. Keep the
owner's I/II game profile unchanged and do not claim global/IIIgame admission.

Next freeze a small development protocol at matched circuit/seed to compare
low/high-load vehicle references and heat-flow response. Examine source versus
exchange dependence on speed/contact load and declared tire properties. Preserve
one common energy law in the generic Solver; do not conceal failure with an
arbitrary era switch or a threshold change. Existing qualified I/II and useful
IIIresults are separate evidence. Any further candidate is a new development
version, then needs a fresh validation cohort. No more IA fitting until this
physics/charge boundary is resolved.

## Reproduction and analysis guard

Completed-cache full review at **cee045f** launches0subprocess/solver calls and
preserves bytes+mtimes of238 native/journal/archive/review files. See
`results/resume-v1.json`. Reproduce that native/cache identity from its frozen
commit; later reporting changes are not relabeled as its source.

After completion, analysis adds explicit all-three-era and registered-adapter
checks, with two regression tests, preventing an isolated completed era from
being treated as the whole validation. Reanalysis of all frozen archives is
**exactly unchanged**, with no GP rerun or threshold alteration; source hash and
proof are in `results/analysis-guard-v1.json`. Eight focused Python tests pass;
the unchanged I/II native adapter's2 tests, build and strict scoped Clippy pass.
III uses its earlier frozen81f6544e executable. No new browser/WASM/full-suite
claim.

Retained complete/partial native receipts, lap summaries and ledgers:
`results/era1-v1.json.gz`, era2-v1.json.gz and era3-v1.json.gz. Combined review
and decision bind all artifact hashes. `selection-v2.json` in the parent stays
immutable history; this decision records the rejected shared adoption.

No model/game/catalog/provider/deployed change occurred. No computation remains
active. Existing local I/IIpreview5253 and player saves are unchanged.
