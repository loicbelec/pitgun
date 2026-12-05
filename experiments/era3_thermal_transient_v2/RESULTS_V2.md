# Thermal transient follow-up V2 — candidate frozen for validation

Protocol/source **bf3406a**, unchanged native81f6544e. Parent V1 remains
numerically PASS and screening REFINE; its failed gates/data are immutable.
One new authored profile, fast015_exchange165, passes **every inherited practical
thermal gate** on the three opened hard-only development contexts.

## What changes

Both **effective aggregate** thermal capacities are multiplied by0.15, the four
external conductances by1.65. The existing surface/carcass inertia ratio and
internal conductance remain intact. No new heat source, temperature clamp or
telemetry scaling. Mechanical losses, heat partition, grip windows/curves, wear
law/energy, driver, engine/cooling/fuel models,70°C preparation and22s pit cost
remain unchanged. These capacities are a reduced-model calibration hypothesis,
not an identified physical tire mass or heat-capacity measurement.

## Results under identical reference conditions

Temperature columns are mean effective-tread temperatures over the last3 laps
of each **one-stop** stint. Warm-up is first nonzero time in the hard95–125°C
band for each fresh set of the **two-stop** reference. Positive time3−time2
means the third stop loses time, including unchanged service cost.

| Circuit | Fresh-set window reached at relative lap | Old late surface°C | Candidate late surface°C | Time3−time2 (s) |
|---|---:|---:|---:|---:|
| BARCELONA | 1–1 | 148.1–148.7 | 114.7–115.2 | +21.34 |
| MONZA | 1–1 | 163.9–165.8 | 118.5–119.5 | +25.10 |
| MONACO | 2–2 | 140.2–141.6 | 101.0–102.2 | +31.71 |

Barcelona and Monza second-lap direct temperature-grip means are about0.99.
Monaco reaches0.942/0.937/0.931 on its three fresh sets: passes the preregistered
0.93 practical floor but **does not reach the0.95 aspiration**. Retain this
limitation. Monza late mean carcass reaches144.958°C, close to the145°C gate;
new budgets/seeds/conditions need to test that margin.

In these hard-only samples, two stops are best at Barcelona; one is best at
Monza and Monaco. Three lose21–32s versus two. **Stop-count results did not
enter selection**. This reverses the old systematic incentive without changing
pit penalties or erasing cold/hot/irreversible-wear effects. Single-compound
plans remain diagnostics, not admitted game-legal strategies or global optima.

## Verification and retained evidence

V2:11 new GP /722 new laps,9 exact old input/full-data imports, all finish,
numerical/service/continuity/reserve checks pass, minimum7.032566kg, two full-data
fresh repeats exact. Completed-cache review launches0solver calls and preserves
bytes+mtimes of44 files. Two new focused tests pass, reusing the unchanged V1
criterion/checker and six V1 tests. No new Rust, WASM or game change in this lot.

Across V1 and V2: **59 new GP /3,874 new laps**, five independent exact repeats,
eight focused tests. Both completed-cache proofs are retained. Native solver/
policy compiler unchanged; the earlier eleven probe tests/strict Clippy/fmt are
prior evidence, not a newly rerun suite. Earlier grip/stop/joint archives stay
exact history.

`selected-profile.json` is the frozen working TireOperatingPolicyV1;
`selection-v2.json` binds its source, parameters, result/archive hashes and
explicit **runtimeAdmitted:false** status. Full raw receipts/lap summaries/heat
ledgers: results/followup-v2.json.gz. Case source, policy and native physical
input/result digests remain distinct and bound.

## Next gate

Freeze before opening fresh circuits/seeds, medium/soft and mixed-compound
plans, existing era-I/II references and budget/driver variations. Retain cold
and off-nominal overheat possibilities. A candidate passing this development
screen is not a complete physical validation or identification from measured
F1 data. See the [audit and literature](../era3_thermal_transient_v1/AUDIT.md).

After this regression/qualification, revisit legal IA stint-plan coverage and
fresh reserved field evaluation, then native/WASM/recovery/signed/local admission.
No public catalog, runtime/game, personal save or deployment changed. Existing
I/II owner preview5253 stays on its previous qualified profile. No computation
remains active at completion of this report.
