# Offline thermal observability bridge V1

This implements only the observation prerequisite from operating-range V1.
No new heat-transfer equation, coefficients, model selection or game admission.

- Monza, seed 85017, I entry / II exit / III exit in serial. Same actual cases,
  hard-only two-stop diagnostic and 100/100/140 kg charges as 0fa21be.
- Original and combined capacity/exchange profiles, frozen unchanged.
- Per era: two default control GP, two observation-enabled GP, one independent
  repeat of the observation-enabled combined profile. Total 15 GP / 795 laps
  if all finish; one native process, Cargo at most two jobs.
- Default output must exactly match the entire retained native data from the
  two corresponding operating-range controls, not only time or final state.
- Observation-enabled input resolution must retain the exact physical digest,
  components, driver, tires, fuel and strategy receipt. Removing only the case
  switch and added lap observations must recover its default output exactly.
- All six default bridges, six enabled/default comparisons and three full-data
  repeats must match. Native work/energy/service/boundary checks remain active.
  Preserve failures; do not repair a physical trajectory inside the observer.

Accepted midpoint speed, held aggregate normal force and per-segment engine
powers are available in each live lap. Sources are partitioned from its accepted
work ledger using the declared heat fractions. Road and combined-air exchanges
remain the **accepted Solver ledger**. Their surface-air/carcass-air and internal
split is separately estimated by trapezoidal endpoint temperatures; report the
estimation residual rather than relabeling estimates as exact substep fluxes.

Before opening the new outputs, require source-partition and shaft-work residuals
below 1e-10 of max(1 J, corresponding accepted work), and air/road exchange
estimation residuals below 2% of max(1 J, absolute accepted exchange), for each
lap. These are observation checks, not changed physics acceptance thresholds.

Pin sources, executables, policies and archives before any GP. Persist via the
existing durable cache/journal, and prove completed-cache replay adds zero native
calls. The old frozen executables/caches remain immutable; reproduce old-source
campaigns from their original checkouts. Keep I/II preview 5253 and saves intact.
