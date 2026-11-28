# Era-III direct grip intervention — thermal response is decisive in these cases

Frozen source **284f78a**; native binary
`81f6544e657e52f1ea94fafff82811d53692b03bd6e2af387354c1541d191736`.
Only the offline example gained an optional explicit diagnostic intervention.
No production Solver/Simulator library, game, WASM, catalog or deployment change.
The old4738e324 executable and all earlier artifacts remain available.

## Reproducibility and scope

**39 completed single-car GP /2,561 laps**, one native process. Nine controls
recomputed with the new executable reproduce the previous complete native data
exactly before any intervention is run. All checks and≥5kg reserve pass;
minimum6.708903kg. Three entire-data fresh repeats are exact and disabled direct
grip factors are observed exactly1. Eleven native tests and four Python design/
receipt tests pass; scoped strict Clippy, rustfmt, Python compile and whitespace
checks pass. Completed-cache full review launches zero subprocess/solver calls,
preserving bytes+mtimes of81 native/journal/archive/review files.

Same actual-exit43 preparation, driver, seed83051,140kg and authored hard-only
one/two/three-stop plans. Initial, replacement and thermal-compound tires all
receive the declared intervention. Heat/work, capacities/exchanges, mounting,
thermal wear accumulation/amplification, fuel and engine remain active.
Every variant physically re-solves the trajectory; no telemetry/time scaling.
Single-compound plans and neutralized grip are diagnostic, not game proposals.

## Is three stops still faster than two?

Values are **time3−time2 in seconds**, including service. Negative favors three
stops; positive means the extra stop loses time.

| Circuit | Current profile | No direct temperature loss | No direct wear loss | Neither direct loss |
|---|---:|---:|---:|---:|
| BARCELONA | -213.76 | +7.03 | -187.89 | +25.58 |
| MONZA | -140.60 | +18.06 | -122.30 | +23.81 |
| MONACO | -55.88 | +18.35 | -47.63 | +23.90 |

With direct thermal grip neutralized, **two stops** are the sampled best in all
three contexts. With direct wear grip neutralized alone, **three stops** remain
best. With both neutralized, **one stop** is best. Thus the direct thermal
performance response is decisive for the3-versus2 incentive in these samples;
wear already creates a meaningful one-versus-two tradeoff without direct
thermal loss. Increasing wear loss blindly is not supported by this result.

The three-vs-two delta moves by220.79s at Barcelona,158.66s at Monza and74.23s
at Monaco when removing direct temperature loss. These are intervention
contrasts, **not an additive percentage attribution**: speed, generated heat,
wear and fuel change together. Factorial interactions are retained in review.
Removing temperature loss also removes both cold and hot direct penalties;
it does not isolate one side of the curve. The observed long-stint heating
helps locate the concern but is not a proved arithmetic bug or identified
physical tire parameters. No global stop optimum has been established.

## Owner question — is70°C a disadvantage, and how fast is warm-up?

Yes. In the unchanged policy, temperature-only grip factors at70°C are:
soft0.8145, medium0.7563, hard0.6944. These multiply effective grip, not lap time;
31% direct grip loss does not mean31% longer laps. The hard95%-of-peak band is
95–125°C. Its cold penalty is already substantial.

The old matched hard-only two-stop references give:

| Circuit | First lap with some time in band, relative to stint start | First lap with time above125°C | End-of-stint surface°C |
|---|---:|---:|---:|
| Barcelona | 3 | 7 | 150.7–151.7 |
| Monza | 3 | 6 | 159.7–162.5 |
| Monaco | 4–5 | 13–15 | 137.8–140.4 |

This is not instantaneous warm-up. First exposure in band does not mean a
stable equilibrium or exact crossing timestamp. Read-only extraction and
source archive hash: `results/warmup-v1.json`. Initial/pit surface and carcass
start70°C with zero wear. Cold out-laps also contain motion/driver effects;
do not attribute their entire lap-time deficit to temperature alone.

The model has both a cold cost and a later sustained heating cost. Repeated
fresh sets can pay the former and avoid enough of the latter to repay22s
service many times over. The intervention evidence supports investigating
thermal transients/equilibrium and performance coupling **before** another AI
fit or stronger wear penalty. It does not support eliminating temperature
sensitivity as a production fix.

## Next bounded correction study

Validate warm-up **and** long-stint temperature behavior together, using source-
informed targets. Inspect source partition, heat capacities, exchanges and grip
response separately; avoid fitting only pit counts. Keep a meaningful operating
window, cold/hot disadvantage and permanent wear/life tradeoff. A shared-policy
change must recheck existing I/II evidence before replacing it, followed by III
plan coverage, fresh reserved budgets/seeds and native/WASM/local admission.

[Primary context and limitations](REFERENCES.md) explain why a test warm-up lap
is not a universal coefficient or fixed lap-count target for every era/circuit.
All corrected-profile work remains pending. Existing I/II preview5253 and
hosted environments are unchanged; no campaign remains running.

Full receipts, lap summaries, ledgers, source/overlay identities and exact
results: `results/ablation-v1.json.gz`, SHA256
`8216b6b6917a038410d280a61dd9ac76b927e341919c7cef82f8ef8dc4fa837e`.
`results/resume-v1.json` proves cache-only review; `decision-v1.json` binds all
artifacts and explicitly denies runtime admission.
