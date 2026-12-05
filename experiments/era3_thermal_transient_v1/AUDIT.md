# Aggregate heat audit and interpretation

The solver uses total vehicle mass, total normal load and the combined tire
force capacity. Its reduced rolling/deformation losses are included in the
mechanical energy solve, not generated from lateral force times forward speed.
There is **no hidden multiplication by four** in the thermal step. The heat
capacities/conductances must therefore represent the same aggregate effective
system. Code consistency is not identification of their numerical values.

For normal forceN, distanceΔs and bounded combined utilizationu:

- Rolling work = c_rr·N·Δs.
- Additional deformation work is the energy-accounted reduced resistance
  c_def·N·u²·Δs, with explicit driver-correction workload scaling.
- Stored tire heat = r_roll·E_roll + r_def·E_def. The remainder is explicitly
  booked as direct environmental dissipation.
- Surface receives f_surface·r_def·E_def; carcass receives rolling heat and the
  remaining deformation heat. All four tires' mechanical work is aggregated.

The two balances are:

`Cs*dTs/dt = Ps - G*(Ts-Tb) - Hair(v)*(Ts-Tair) - Hroad*(Ts-Troad)`

`Cb*dTb/dt = Pb + G*(Ts-Tb) - Hbulk*(Tb-Tair)`

CapacitiesCs/Cb areJ/K, conductancesG/H areW/K (already effective h·area),
Hair=Hidle+Hv·speed, powersW. Multiplying or dividing *all* powers,
capacities and conductances consistently by4 yields the same temperatures;
dividing only one family changes the model and is not a unit correction.

Current hard capacities are13.8kJ/K and80.5kJ/K aggregate, internalG=400W/K.
At Barcelona actual-exit43/hard-two-stop, first-lap ledger gives roughly5.45kW
to surface and10.55kW to carcass. At lap21, surface ends152.1°C while mean
carcass is166.9°C. The model can conserve energy accurately while approaching
an unsuitable equilibrium. Large bulk inertia also delays the initial response.

Capacities govern transient rates; source/external-exchange balance governs
steady behavior. Reducing capacities alone accelerates approach to the same
overheated equilibrium. Increasing exchanges alone may worsen a cold out-lap.
This motivates separate and combined trials without touching grip/wear laws.

The node named `surface` is an **effective lumped tread temperature** in this
model, not a spatially resolved IR flash/hotspot temperature. The link from this
state to grip is a reduced-model hypothesis. Do not interpret a local hot spot,
whole tread or carcass measurement interchangeably, or equate a capacity scale
directly to a measured full tire mass.

## Primary literature and limits

- [Farroni et al., TRT EVO,2019, DOI10.1177/0954407018808992](https://www.megaride.eu/wp-content/uploads/2022/06/0954407018808992.pdf):
  distinguishes fast external-layer response from slower internal layers and
  discusses grip correlation with internal tread temperature. Supports auditing
  thermal state meaning and separate time scales; it does not validate Pitgun's
  two-node coefficients or its direct use of lumped tread temperature.
- [Tyre and brake thermal management in NASCAR, DOI10.1080/00423114.2024.2342534](https://www.tandfonline.com/doi/full/10.1080/00423114.2024.2342534):
  two lumped tread/carcass heat balances are a relevant reduced architecture.
  Publisher full text was inaccessible in this pass; no numerical parameter
  values are copied from it. Earlier retrieved abstract/equation descriptions
  are context, not evidence of an identified F1 model.
- [Pirelli test warm-up context and Mercedes explanation](../era3_grip_ablation_v1/REFERENCES.md):
  warm-up and useful operating-region targets must be recorded with conditions.

No tire calorimetry/heat-transfer telemetry dataset currently identifies these
parameters. Candidate improvements demonstrate representative model behavior
and reproducible calibration methodology, not industrial predictive accuracy.
