# Chemical availability, mechanical motion and fuel bookkeeping

[FIA2026 issue21, C5.2.3–C5.2.6](https://www.fia.com/system/files/documents/fia_2026_f1_regulations_-_section_c_technical_-_iss_21_-_2026-10-19.pdf),
published19October2026 and consulted28November2026, distinguishes a3000MJ/h
chemical-energy ceiling from RPM and partial-load limits. This screen borrows the
ceiling's order of magnitude only. Per-cylinder, RPM/partial-load and electrical
speed/DC rules are not implemented here; this is not regulatory conformity.

The new optional hardware property is `fuel_energy_flow_limit_w`, in chemical W.
Racing resolves it using the actual selected fuel's LHV, power-based consumption
and existing idle flow. The resulting Solver parameter is mechanical shaft W:

```text
eta = 3,600,000 / (BSFC_kg_per_kWh * LHV_J_per_kg)
P_ICE_limit = eta * (Q_fuel_limit - idle_kg_per_s * LHV_J_per_kg)
Q_fuel_limit = 3000 * 1,000,000 / 3600 W
```

That is343.028kW at42%/41.5MJkg and376.065kW at46%/39.5MJkg. The approved
efficiency, fuel energy and idle flow are not altered to obtain those limits.
Higher efficiency can increase available mechanical power within the same
chemical envelope. The100kg starting load remains an independent game-model
target, not a reinterpretation of3000MJ/h as a mass/tank rule.

The spatial motion root takes the minimum of requested engine-map/driver limits,
tire traction and (flow-limited available ICE work + current battery-supplied
motor work) at each trial duration. It includes transmission/clutch work and
thermal/shift availability. The battery query is pure: root iterations consume no
SOC and cannot borrow energy from a later braking zone. The accepted segment then
updates electrical state once and computes fuel/engine heat from actual ICE work.
This is a mechanical-availability constraint, not post-solve consumption clipping.

The stationary slipping-clutch limit is finite: finite chemical power bounds
shaft torque at idle while finite battery energy cannot sustain infinite trial
duration. No invented positive minimum speed or unbounded battery power is used.
Available-engine power telemetry is capped consistently with actual availability.

The ledger adds an optional bound/observed-peak/time-at-limit witness only for
flow-limited inputs. Absent limits omit all new fields and keep earlier request,
resource and output identities. The frozen predecessor full-output controls
test this behavior, including enabled but uncapped hybrid runs.

The held-store comparator keeps the same4MJ store,2MJ initial energy and50kg
additional chassis mass, with reserve2MJ and eligible regeneration0. It supplies
no electrical work and keeps that energy constant. The powered version retains
reserve0.2MJ and eligible share0.6. Both physically re-solve the chemical envelope;
their controller policies are explicitly different.

All profiles remain mechanical surrogates on retained III fixtures. Actual V/VI
installed hardware maps, optional budgets, radiator and tire-source qualification,
IA field fitting, native/WASM/controller/Authority/Verifier/catalog integration
and any game release remain downstream. A positive fuel screen cannot validate
those untested dimensions or claim measured industrial accuracy.
