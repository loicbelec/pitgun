# Physical and software boundary of the first hybrid screen

The Racing Simulator resolves explicit installed hardware and its additional
mass. Racing Solver owns segment-time energy transitions. The generic Pitgun
framework receives no era rule, engine name heuristic or actor-specific physics.
Ordinary constructors do not select this capability.

```text
old requested shaft work = actual ICE shaft work + electric shaft deployment
braking wheel work = friction braking + recovered wheel work
delta E_store = eta_charge * recovered_shaft
              - electric_shaft / eta_discharge - auxiliary_energy
recovered_shaft = recovered_wheel * eta_reverse_driveline
fuel = BSFC * actual_ICE_shaft_work / 3,600,000 + existing idle flow * elapsed time
```

Every spatial segment uses its solved elapsed time; no telemetry-sampling clock
or race-speed control drives the physical store. A pure dispatcher makes thermal
coupling retries start from the same lap-initial battery state. Only the accepted
lap carries state forward. Throughput counters reset at the next lap, energy does
not. Pits preserve electrical energy; the kernel currently requires explicit zero
electrical auxiliaries until service auxiliary semantics are qualified. The pure
dispatcher already accounts for and bounds an auxiliary draw without borrowing
future braking. No thermal battery node, ageing, charging from ICE or MGU-H.

Regeneration is limited by actual braking work, an authored0.6eligible share,
reverse transmission efficiency, shaft power/torque, store headroom and per-lap
stored-energy budget. It is disabled below clutch lock speed. Motor deployment
uses only energy already present above reserve and stays within the old total
propulsion request, its shaft power/torque and the discharge budget. Mechanical
wheel/shaft ledgers and fuel/heat ledgers distinguish actual ICE and electrical
work. Conversion losses are explicit environmental terms. Total braking force
and tire force demand remain physically present; electric braking is not free grip.

The pinned physical digest includes both the resolved base input (including50kg
added mass) and enabled hybrid input. Result/lap longitudinal ledgers add an
optional versioned electrical block with initial/final state, flow/loss/storage
terms and observed peak power/torque. No-store output omits that block exactly.
Model/catalog/Authority/Verifier admission and wire/BYOE controls are still future
work; an offline native constructor is not an admitted game feature.

## Primary references and transfer limits — accessed28 November2026

[FIA2025 technical regulations, issue3, p53](https://www.fia.com/sites/default/files/documents/fia_2025_formula_1_technical_regulations_-_issue_03_-_2025-04-07.pdf)
gives120kW MGU-K mechanical power,4MJ usable ES swing,2MJ/lap MGU-K-to-ES and
4MJ/lap ES-to-MGU-K flows. The architecture also includes MGU-H; this kinetic-only
model cannot reproduce its total energy supply.

[FIA2026 technical regulations, issue21, C5.2.7–C5.2.11](https://www.fia.com/system/files/documents/fia_2026_f1_regulations_-_section_c_technical_-_iss_21_-_2026-10-19.pdf)
gives350kW absolute DC power,4MJ usable ES swing and8.5MJ/lap DC recharge ceiling,
with event/session reductions including7MJ. Speed-dependent deployment and a
separate500Nm mechanical torque bound apply. Regulatory ECU0.97 conversion is not
an identified physical round-trip efficiency.

The120/300kW shaft caps, stored charge/discharge envelopes,0.9/0.9 conversion,
0.6braking share and50kg mass here are explicitly authored research hypotheses.
Mechanical powers and stored-energy counters are not interchangeable with FIA
DC bus limits; no2025/2026 regulatory conformity or identified industrial battery
is claimed. The six earlier approved ICE/fuel properties remain untouched.

These are III V6T mechanical surrogates, including an extreme spent80/cap82 case;
they are not full actual V/VI cars. If100kg fails, inspect actual modern power-unit
maps/flow limits, hardware, aerodynamic demand and controller opportunity under
a new protocol. Do not hide failure by increasing ICE efficiency, shrinking losses
or granting unrecorded electric energy. Any later candidate must qualify full
distance and fuel/electrical reserves together on fresh circuits and seeds.
