# Actual era-V hybrid qualification

This increment installs the retained causal hybrid kernel on actual `v6t_hybrid` career hardware. It does not rewrite earlier I–IV physics, manufacture a battery on era transition or automatically activate the era-IV KERS bench. The real route requires `e5_tech_buyout` (Works Power Unit Programme), whose prerequisites already include the engine deal and KERS bench.

## Physical and control boundary

- ICE conversion:42%, fuel LHV41.5 MJ/kg, constant chemical ceiling3000 MJ/h. The residual idle chemical load is subtracted before deriving available ICE shaft power. This is an explicit reduced model, not full FIA compliance.
- Explicit additional mass50 kg; usable store4 MJ, initial2 MJ, reserve0.2 MJ; shaft recovery/deployment ceilings300 kW, torque500 Nm, recovery fraction60%, reverse efficiency95%, charge/discharge90%. These retained research assumptions are not measured industrial hardware.
- Charge/discharge per-lap store-energy limits7/8.5 MJ; electrical auxiliary load0. The quantities are store/shaft energies, not regulatory DC bus measurements. No MGU-H, fuel-to-store charging, battery thermal/ageing or active charging in the pits.
- Accepted mechanical work is split into real ICE and electrical work; only ICE work burns fuel and generates combustion/coolant heat. Regeneration consumes eligible actual braking work, with the remainder going to friction. Energy is not borrowed from future braking; iterative force/thermal retries cannot debit accepted SOC.
- The charge persists across laps and service. Only lap throughput counters reset; tyre replacement never refills the battery.
- Initial request field `hybrid_deployment_mode_v1`: `conserve` requests zero assistance, `balanced` caps assistance at60% of the installed deployment power, `attack` allows the full envelope. Demand, torque, store, reserve and lap budgets still constrain each mode. Conserve saves electrical energy, not necessarily fuel. Changing the controller does not change physical hardware.
- The initial instruction is part of canonical Racing input and resolved car/receipt digests. Final `competitor_hybrid_energy_v1` accounting retains states, flows, losses and ICE-limit witnesses for every hybrid actor. Empty fields are omitted for legacy wire compatibility.

**This delivery governs initial modes. Midrace energy proposals, permissions, deadlines and applied-event replay are a separate extension of the existing Racing control journal; an arbitrary UI state change is not a simulation instruction.** No new racing semantics enter the generic framework.

## Common fuel and ownership

A preliminary full Monza control with the actual retained turbo and100 kg exhausted fuel during lap41; it is retained as negative evidence. The career cannot silently grant a works conversion efficiency or battery to that engine.

Trusted catalog1.10.6 therefore resolves the common race charge from the player's installed power unit:170 kg before the works hybrid,100 kg with the actual works hybrid. Every actor receives the same charge within that race. Rivals retain fixed hardware, personalities and preparations, independent of the player's spent points or results. The two fuel cohorts are distinct simulation inputs; they must remain distinguishable in future benchmarks. No replenishment or retrospective resizing occurs.

## Scope and provenance

Read-only real-game export: three doctrines × entry/developed/exit,216 prepared full-GP requests,24 accessible circuits and a conservative ownership envelope. Authored two-lap P9 accounting merely constructs legal career snapshots; it is not evidence of race performance.

`run.py` freezes43 physical attempts under a single nice15, requested20%-of-one-core worker. Checks and nonclaims are frozen in [ACCEPTANCE.md](ACCEPTANCE.md). Preserve earlier failed hybrid/flow screens and the preliminary100 kg legacy failure. Do not merge their evidence into successful actual-works claims.

Additive catalog1.10.6, model0.16.6, qualified profile1.5.0, local control identity3.5.0. No public catalog/LATEST promotion, Authority/Verifier admission, hosting or deployment. Existing I–IV3 ms cross-target timing and tire-attribution caveats remain open.

## Retained verdict

See [RESULTS_V1.md](RESULTS_V1.md): 43/43 GP / 2,686 laps, independent ledger audit and exact repeats pass within the frozen scope. Balanced outperforms persistent Attack on the two paired contexts; retain that finding before exposing player controls. The separate game evidence covers 430 resolved native/WASM cars, short-field exact timing/replay and a real interrupted/recovered full weekend. Admission and live energy actions remain separate.
