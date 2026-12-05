# Offline observation qualified — physical trajectories unchanged

Source **622231d** freezes the two example adapters, shared observation helper,
protocol, policies, retained controls and executable hashes before compute.
No production library or game code changes. Existing I/II preview 5253 and player
saves stay unchanged. The previous shared-profile adoption rejection still holds.

**15 native GP / 795 accepted laps, all finish and pass ordinary invariants.**
One worker, I→II→III serial. These are six default-control runs, six independently
computed observation-enabled runs and three fresh observation-enabled repeats.
No imported GP is included in the count.

- All **six entire default native outputs** equal their retained operating-range
  reference data exactly, including physical input/result digests, all accepted
  lap summaries, state, outcome and ledgers.
- All **six enabled runs** recover their corresponding default output exactly
  after removing only the explicit case switch and added lap observations.
  Physical inputs and Solver execution remain identical with observation on/off.
- All **three full-data fresh repeats** are exact.
- Completed-cache review launches **zero native/subprocess calls**, preserving
  the bytes and mtimes of **43 files**. Proof in `results/resume-v1.json`.
- Accepted shaft-work and source-partition residuals meet the frozen 1e−10
  relative bound on every observed lap. Air/road flux estimation error is at
  most **0.00550% / 0.00955%**, below the preregistered 2% observation bound.

## What is observed and what is estimated

The live accepted lap already provides segment speed endpoints, held total
normal force and accepted engine powers. The observer computes bounded lap
summaries from these arrays, without retaining another full-race telemetry copy.
Normal force is for the aggregate four-tire model; no per-wheel measurement or
reconstruction is claimed. Engine availability is distinct from shaft delivery.

Rolling and deformation heat and their surface/carcass partition derive from
accepted work ledgers and explicit heat fractions. Accepted road and total-air
exchanges remain the Solver's authoritative ledgers. Surface-air versus
carcass-air exchange and internal transfer are separately labeled estimates,
integrating endpoint temperatures by trapezoids with accepted midpoint speed.
Their residuals above are quadrature errors, not relaxed energy-conservation
tolerances or an independently validated physical heat-transfer model.

## Operating-range observations

Monza, seed 85017, balanced driver, 0.5/0.5 sliders and identical hard-only
equal-thirds two-stop diagnostic. First-stint tail laps 15–17:

| Reference / profile | Mean speed | Mean aggregate load | Shaft power | Tire heat generated |
|---|---:|---:|---:|---:|
| I entry / original | 147.27 km/h | 8.713 kN | 76.70 kW | 6.826 kW |
| I entry / combined | 137.84 km/h | 8.714 kN | 70.88 kW | 6.894 kW |
| II exit / original | 173.06 km/h | 14.814 kN | 170.22 kW | 12.848 kW |
| II exit / combined | 172.58 km/h | 14.781 kN | 169.27 kW | 12.872 kW |
| III exit / original | 167.49 km/h | 15.509 kN | 254.42 kW | 18.032 kW |
| III exit / combined | 200.33 km/h | 17.787 kN | 345.78 kW | 20.224 kW |

Different references combine actual hardware, allocations and initial mass;
these cross-era rows do not isolate a single engine, aero or load cause. Within
each reference only the previously frozen thermal profile differs. This is
observation/development evidence, not new held-out performance validation.

For the combined profile, estimated external/internal transfers are:

| Reference | Tread → air | Carcass → air | Tread → road | Carcass → tread |
|---|---:|---:|---:|---:|
| I entry | 3.052 kW | 2.044 kW | 1.800 kW | 2.808 kW |
| II exit | 5.906 kW | 3.657 kW | 3.313 kW | 6.671 kW |
| III exit | 9.675 kW | 5.439 kW | 5.125 kW | 10.088 kW |

The emitted internal sign convention is surface→carcass; the table reverses its
negative values for readability. Surface and carcass are coupled: the latter
receives most generated heat in these references. The numbers constrain further
tests; they do **not** prove that changing road conduction alone will solve the
early-car cold/late-car hot tradeoff.

## Decision and next implementation

**OBSERVABILITY_VALIDATED**, not a physical profile selection. No coefficients,
grip/wear windows, fuel law, driver traits or pit penalty were changed. The
optional observation flag exists only in the offline example case contract;
absent/false retains the prior serialized shape and physical result identity.

The existing 13 adapter tests pass; two new resolution tests confirm default
serialization and enabled/default identical physical receipts. Three focused
Python protocol tests, release builds and strict scoped Clippy pass. No new
browser, WASM, provider or whole-framework test-suite claim.

Next freeze a bounded same-hardware source/load intervention, then an opt-in
speed/contact-geometry road-exchange hypothesis with explicit physical inputs,
finite stationary behavior and the existing signed energy ledger. Follow
`../thermal_operating_range_v1/NEXT_EXPERIMENT.md`; do not conceal a failure with
an era switch, temperature clipping or a new acceptance threshold. Source-law
refinement remains a separate hypothesis if a contact-only law is insufficient.

Only a selected thermal candidate can enter a new validation cohort, common
conservative III fuel screening and subsequent IA fitting. No admission or
deployment is authorized by this observation bridge. No computation remains
active. Reproduce the native/cache evidence from source 622231d.
