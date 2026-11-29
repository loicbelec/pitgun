# Joint era III V1 — numerical PASS, preparation review REFINE

Frozen source **49e7355**, unchanged native binary
`4738e324fff03930b82ad99ad4fe5cd646e238d9e2766cee063273ad3bc7420c`.
All **836 single-car GP / 54,138 laps** completed across12 contexts.
One serial native worker; wrapped native calls total 3715.19s,
not an isolated solver/browser performance benchmark. No driver, fuel coefficient,
physics, game, WASM, service or public catalog change.

## Numerical evidence

All native checks, boundary continuity, service/elapsed accounting and ≥5kg
finish-reserve gates pass. Minimum observed finish reserve **6.506750kg**
(`III/common140/SPIELBERG/field-max79`). Both historical140kg full-data bridges and all18
independent fresh full-data repeats are exact. Preflight resolves all818 unique
inputs and72 equal-equipment/charge/point-budget actor groups.

Completed-cache replay recomputes the entire review, launches **zero subprocess /
solver calls**, and preserves bytes plus mtimes of1661 native/journal/archive/
review/candidate files. Proof: `results/resume-v1.json`.

## Preparation review

| Available effective budget | Common free reference median rank | Shortcut wins | Free reference faster than shortcut |
|---|---:|---:|---:|
| 24 | 3.0 | 0/12 | 12/12 |
| 43 | 3.0 | 0/12 | 12/12 |
| 82 | 3.0 | 0/12 | 12/12 |

The common-equipment reference is a finite best-of-two sample. It has no wins,
but medianP3 at all three anchors. The chassis/engine-only shortcut has no wins
and is slower in all12 contexts at each anchor. These are sampled comparisons,
not human win rates or a proof covering every legal setting. Driver traits are
unchanged and there is no forced front-runner ordering.

The **single authored actual-exit reference** (actual ownership floors, fixed
allocation/sliders, one stop) is **P10 in all12 contexts**. Its deficit to the
best selected AI ranges from 88.2s
to 273.4s. Thus both preregistered
actual-exit gates fail: median≤5 and at least one win.

The three-stop witness beats its one-stop exit baseline in all12 contexts,
by 319.0s
to 654.7s.
This fails the preregistered non-universal witness gate. **It does not establish
that three stops are optimal or better than the best two-stop plan**: this
matched actual-exit allocation has not yet been tested with two stops. The plans
also differ in compound sequence/stint lengths. No player/AI competitive plan
with three stops has been admitted; all competitive candidates use one/two.

## Decision and next bounded comparison

**REFINE**, with numerical gates intact. Preserve all three failed preparation
gates; do not relax them after observing the data. The emitted candidate is an
experimental training artifact, not a qualified or admitted policy.

Next freeze a small matched preparation/strategy comparison, especially two
stops on the actual-exit reference. Compare against the already measured one-
and three-stop witnesses, inspecting stint wear/grip, temperatures, derating
and service cost. Separate insufficient reference preparation coverage from a
physical-model problem before changing traits, physics or launching another
whole-era matrix. Do not conclude that actual-career players cannot win from
one authored preparation. Do not conclude that the physics is validated merely
because numerical conservation/reproducibility checks pass.

Only after resolving this review: freeze a candidate; fresh seeds/intermediate
budgets including developed34 and high79/82; native/WASM/recovery/signed-evidence
and local III admission. IV then V remain separate serial lots. Existing I/II
preview5253, personal saves and all hosted environments remain unchanged.

## Retained artifacts

`results/campaign-v1.json.gz` contains the complete source-pinned matrix, native
receipts, lap summaries, thermal ledgers, exact digests and positive/negative
review inputs. SHA256: `90000040d9a4da2238a2dc9e461b293e3a4aac478f71fcb88bf7ba93f7015f9d`.

`results/review-v1.json` retains every preregistered gate and context comparison;
`results/candidate-v1.json` is the unadmitted sampled field;
`decision-v1.json` binds their hashes and explicitly refuses qualification.
The original pilot and fuel-screen archives remain immutable history.
