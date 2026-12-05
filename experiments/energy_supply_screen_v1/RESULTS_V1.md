# Approved energy properties implemented — 100 kg surrogate gate fails

Frozen native source **5fa4322**. All six approved central efficiency/fuel pairs
are implemented in an opt-in Racing-owned resolver, with derived BSFC, validated
engine compatibility, versioned policy receipt/digest and coupled chemical heat.
No generic framework era switch or ordinary constructor/catalog/game admission.
Neither battery recovery nor a new engine torque/vehicle map is implemented.

**25 native attempts / 15 complete GP / 1,342 accepted laps.** The remaining ten
attempts are explicit fuel shortfalls, including one historical shortfall control
and one fresh repeated shortfall. There are no numerical/unexpected failures.
All accepted prefixes pass energy/fuel/dissipation/continuity checks, even when
the GP cannot finish. Four entire historical output bridges and three fresh
whole/partial repeats are exact. Completed-cache review adds zero native calls;
see `results/resume-v1.json` for byte/mtime identity proof.

Four new resolver unit tests, two adapter input/identity tests, five focused
protocol tests, release builds and strict scoped Clippy pass. The resolver uses
a clone for atomic application and changes only fuel conversion and LHV; no
initial-mass override, cooling multiplier or delivered-power change is hidden
inside the efficiency resource. No broad browser/WASM/full-suite claim.

## Modern100 kg — same V6T mechanics, no electrical recovery

The 42%/41.5 MJ/kg and 46%/39.5 MJ/kg pairs are **ICE-only same-hardware
surrogates on retained III fixtures**, not actual V/VI career vehicles. They all
start at the real 100 kg. Monza53 uses a nominal43-point reference; Montreal70
uses max82/spent80 Charles. H/M/H equal-thirds, two services, fixed conditions.

| Revision | Circuit | Cooling points | Last accepted lap | Planned laps | Fuel remaining |
|---|---|---:|---:|---:|---:|
| Advanced42% | Monza | 11 | 48 | 53 | 0.031 kg |
| Advanced42% | Monza | 1 | 48 | 53 | 0.509 kg |
| Future ICE46% | Monza | 11 | 50 | 53 | 0.033 kg |
| Future ICE46% | Monza | 1 | 50 | 53 | 0.513 kg |
| Advanced42% | Montreal | 20 | 56 | 70 | 0.999 kg |
| Future ICE46% | Montreal | 20 | 58 | 70 | 1.534 kg |

All six fail the frozen complete-GP-plus5kg-reserve gate. They have no thermal
power derating in the accepted prefix (minimum fraction1.0), so the shortfall is
not explained by protective overheating in these modern surrogate runs. The
lower-cooling cars save a little fuel through lower cooling drag, but do not
finish. Do not accept such a partial run as a 100 kg modern qualification.

The approved historical turbo32%/41.5MJ/kg also depletes at140kg: Monza accepts
51/53, Montreal60/70. The optimized34%/42.8MJ/kg Monza surrogate completes with
7.708kg reserve. These outcomes do not justify a modern efficiency for an old
turbo, or changing the coefficients after observing this cohort.

## Engine-family heat rejection needs a joint check

Actual Monza I/II mechanics,100kg, legacy tire policy. Within each pair engine,
chassis, aero, driver, strategy and sliders stay fixed; adding cooling points
also increases the declared budget, so this is not an equal-budget ranking.

| Approved family | Cooling | Engine maximum | Minimum thermal power fraction | Finish fuel |
|---|---:|---:|---:|---:|
| Initial26% | 0 | 203.5°C | 0.626 | 56.171 kg |
| Initial26% | 4 | 160.0°C | 0.800 | 47.612 kg |
| Developed29% | 1 | 133.8°C | 0.857 | 16.544 kg |
| Developed29% | 4 | 110.4°C | 0.997 | 10.948 kg |

The initial engine radiator mapping remains14 W/(K·m/s), versus45 for developed
V8 and70 for V6T, before cooling sizing. Lower efficiency means more waste heat;
the old heat-rejection sizing was not thereby requalified. The extreme I
temperatures are **not a credible selected operating calibration**, even though
the arithmetic and finite-energy solver checks pass. No new temperature ceiling
was retroactively introduced as a preregistered gate; this is an explicit
physical-review concern requiring a separate family-sizing study.

Conversely the modern surrogate at Monza remains below its derating threshold
even with cooling1 (about103.9°C at42%,98.5°C at46%). Cooling/drag/heat tradeoffs
must therefore be reconsidered together, without inventing additional heat to
force a point allocation. This experiment proves neither balanced I temperatures
nor adequate modern cooling incentives.

## Decision and next step

**REFINE.** Energy properties are implemented and reproducible; the owner's
modern100kg goal is not yet achieved. Keep the approved central values and this
negative result. No new charge/profile/runtime/catalog/provider release; I/II
preview5253 and saves unchanged.

Next inspect accepted mechanical work/loss partition and actual modern hardware,
then specify explicit recuperation/battery flows rather than conceal them in ICE
efficiency. Separately requalify family heat-rejection sizing and the pending
tire source/exchange model. A modern surrogate failure is not proof that a
complete modern/hybrid vehicle cannot meet100kg, but simply raising eta or LHV
past the agreed plausible values is not an acceptable fix. Full era fixtures,
joint validation and IA fitting remain downstream.

Complete/partial native evidence and policy/input/result digests are retained in
`results/era{1,2,3}-v1.json.gz`, with the combined review and cache-resume proof.
Reproduce native/cache identity from source5fa4322; later diagnostics use new
namespaces and cannot relabel these outcomes.
