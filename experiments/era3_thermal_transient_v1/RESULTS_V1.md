# Thermal transient V1 — numerical PASS, screening REFINE

Freeze b6dcc33. Five authored capacity/exchange variants,48 new GP /3 exact
repeats and9 imported controls. All finishes/numerical/reserve/repeat checks
pass. Completed-cache review adds0solver calls and preserves evidence bytes
and mtimes. See results/review-v1.json and resume-v1.json.

No profile passes every preregistered practical thermal criterion. Capacity
reduction alone gives fast warm-up but retains excessive late heating. Exchange
increase alone improves late temperatures but delays warm-up further. Combined
profiles improve both without changing grip, wear law or heat generation.

With capacity0.20/exchange1.50, late surface means fall to122°C at Barcelona,
127°C at Monza and107–109°C at Monaco. Barcelona passes all practical gates;
Monza still fails carcass≤145°C (about152°C); Monaco's second-lap temperature
factor reaches0.941/0.936/0.9299 on its three sets, with the last fraction below
0.93. Keep both failures: no rounding or gate relaxation to manufacture PASS.

A separately frozen V2 follow-up can test one authored stronger combined
intervention, preserving the same targets, baseline, tire laws and negative
results. This development step does not qualify I/II, other compounds, fresh
circuits/seeds, native/WASM/game admission or industrial predictive accuracy.
No production/game profile changed and no candidate is selected here.
