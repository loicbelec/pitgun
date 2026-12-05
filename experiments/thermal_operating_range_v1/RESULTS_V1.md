# Operating-range diagnosis — separate response speed from heat rejection

Native protocol/source **0fa21be**, unchanged frozen adapter binaries from the
prior validation. **15 new GP / 795 accepted laps**, all finish and pass native
checks, three fresh full-data repeats exact. No model selection or admission.
The completed-cache rerun launches **0 native/subprocess calls** and preserves
the bytes and mtimes of 43 native, journal, archive and review files.

Monza, seed 85017, balanced reference, 0.5/0.5 sliders, hard-only equal-thirds
two-stop diagnostic. Policies differ only in the declared capacity/external
conductance factors. References are actual I entry, II exit and III exit;
hardware, allocations and initial fuel differ **between** references. Effects
within a reference are paired interventions; a cross-era difference cannot be
attributed to engine power alone. No GP from the opened validation is relabeled
as held-out evidence.

## Thermal factorial

Time-weighted effective tread temperature on laps 15–17, before the first tire
replacement. These are diagnostic stint-tail observations, not equilibrium
measurements or measured tire surface/flash temperatures.

| Reference | Original | Capacity ×0.15 only | External exchange ×1.65 only | Both |
|---|---:|---:|---:|---:|
| I entry, budget 8 | 87.88°C | 89.48°C | 69.01°C | 69.27°C |
| II exit, budget 24 | 123.96°C | 128.52°C | 90.87°C | 92.20°C |
| III exit, budget 43 | 162.26°C | 165.69°C | 117.72°C | 119.65°C |

The low-reference cold result follows the increased external exchanges, not the
capacity reduction. Capacity reduction alone accelerates warm-up: first-two-lap
mean tread is 71.37→81.04°C (I), 76.29→101.36°C (II), 82.41→124.69°C (III).
It does not cure the late III overheating. Coupling to grip/speed changes actual
heat generation as well; neither trial is a prescribed identical heat input.

At I entry, tail temperature-only grip is 0.894→0.908 with capacity alone, but
0.682 with exchange alone and 0.687 with both. At III exit the original/capacity
variants reach the 0.65 temperature-grip floor, whereas exchange alone/both give
0.986/0.974. These are not win-rate or all-compound qualification statements.

Mean tire heat powers for the combined profile over the same tail:

| Reference | Generated | Air exchange | Road exchange | Storage change |
|---|---:|---:|---:|---:|
| I entry | 6.894 kW | 5.096 kW | 1.800 kW | −0.002 kW |
| II exit | 12.872 kW | 9.563 kW | 3.313 kW | −0.004 kW |
| III exit | 20.224 kW | 15.113 kW | 5.125 kW | −0.014 kW |

All finite-work, energy, service and boundary checks pass. All three references
finish with the prescribed reserve on this new Monza diagnostic; this does not
cancel the earlier Montreal depletion or qualify the shared 140 kg charge.

## Why the Montreal car exhausts its fuel

Reanalyse the two archived stress82/Charles/Montreal cases over their **same 68
accepted laps**, including two charged 22 s services. No new GP and no guessed
end-of-race extrapolation. Initial mass is the same 140 kg in each case.

The active law reconstructs consumption as:

`fuel_kg = shaft_work_J / 3,600,000 × 0.24 + elapsed_s × 0.0004`

Elapsed time here includes driving and charged services. BSFC is kg/kWh; shaft
work is the integrated actual engine work, not maximum engine power times race
duration. The model still has no selected fuel-saving map or battery recovery.

| First 68 accepted laps | Original profile | Combined candidate |
|---|---:|---:|
| Driving time | 6,445.01 s | 5,808.54 s |
| Shaft work | 1,927.21 MJ | 2,061.68 MJ |
| Fuel attributed to shaft work | 128.480 kg | 137.445 kg |
| Idle/time contribution, services included | 2.596 kg | 2.341 kg |
| Total consumed | 131.076 kg | 139.786 kg |
| Remaining after lap 68 | 8.924 kg | 0.214 kg |

The shaft work rises **6.98%**. Work-related consumption adds 8.965 kg; reduced
elapsed time saves only 0.255 kg. Net extra consumption is 8.710 kg. Each fuel
reconstruction residual is below 3e−14 kg. Tire thermal changes alter grip and
the resulting drive trajectory; faster completion need not use less fuel.

The candidate needs 2.035 kg to traverse lap 69 but has 0.214 kg. The native
shortfall is retained explicitly, rather than clamping fuel and pretending the
race finishes. The old profile finishes all 70 laps with 5.353 kg. This is a
previously screened charge becoming invalid under different physical behavior,
not evidence of fuel disappearing outside the work/time ledger. Additive deficit
arithmetic does not qualify a new charge, since extra mass changes the trajectory.

## Decision

**DIAGNOSTIC_ONLY**, no selected replacement. The prior shared-adoption rejection
stands. Four focused tests pass; no new Rust/browser/WASM verification claim.
No model/game/catalog/deployed change and no calculation remains active.

Next: inspect/contact-load and speed-dependent exchanges using explicit tire
properties, with a common generic law and meaningful low/high-load observables.
See [the next experiment boundary](NEXT_EXPERIMENT.md). Do not simply relax the
low-era acceptance thresholds or install an outcome-based era switch. Select a
new development definition before a fresh validation cohort. Requalify the common
conservative III fuel charge only after the thermal profile decision; efficiency
maps and fuel-control gameplay remain deferred under #498. IA fitting stays
behind this physical boundary.

Complete native rows and outcome/state/ledger evidence: `results/era{1,2,3}-v1.json.gz`;
combined review, row/archive digests and exact-cache proof: `results/review-v1.json`
and `results/resume-v1.json`. Reproduce the native/cache run from source 0fa21be.
