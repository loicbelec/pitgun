# Next bounded development — operating conditions, not an era switch

The factorial identifies the effect of the uniform exchange multiplier. It does
not identify which external path needs changing, nor establish a calibrated
new heat-transfer law. Do not install this proposal as a runtime correction.

## Bibliographic basis

- Cattani et al., **Tyre–Road Heat Transfer Coefficient Equation Proposal**,
  Applied Sciences 13(21), 11996 (2023),
  [DOI 10.3390/app132111996](https://www.mdpi.com/2076-3417/13/21/11996),
  equations 1, 11–12: contact power is `h_contact × area × temperature difference`;
  proposes `h_contact = sqrt(lambda × Cvol × speed / footprint_length)`.
  Distinguish a coefficient in W/(m² K) from Pitgun's aggregate conductance in
  W/K. Its limited empirical comparisons do not identify Pitgun's tire values.
- Farroni et al., **TRT EVO**, 2019,
  [DOI 10.1177/0954407018808992](https://journals.sagepub.com/doi/10.1177/0954407018808992):
  tire-specific thermal identification, contact geometry and velocity-dependent
  convection support keeping physical properties and operating inputs explicit.
- Hyttinen et al., **A semi-physical thermodynamic transient rolling resistance
  model with nonlinear viscoelasticity**, published 2023,
  [DOI 10.1007/s11043-023-09650-8](https://link.springer.com/article/10.1007/s11043-023-09650-8):
  coupled temperature/rolling resistance is a possible later source refinement;
  truck-tire parameters are not F1 calibration data.

References inspected 2026-11-28. No equation or parameter from these papers is
claimed to have been implemented by this diagnostic. The existing two-state
energy balance stays intact.

## Concrete next implementation boundary

1. Add offline observability for actual speed, normal load, source partitions
   and each external exchange path in the native diagnostic, with observed vs
   inferred quantities named distinctly. Preserve the original no-intervention
   physical path and compare its results against retained native controls.
2. Specify one opt-in versioned road-exchange hypothesis using aggregate contact
   geometry and speed/load. Declare reference area/length or tire stiffness and
   other needed physical properties as inputs. A reduced equal-four-load model
   is an explicit approximation, not reconstructed wheel-level measurement.
   Do not equate inflation pressure with contact pressure without qualification.
3. Account for contact area and contact duration together. Increasing area alone
   does not fully reproduce a footprint-dependent coefficient. Define finite,
   continuous stationary/very-low-speed behavior before evaluating the moving
   contact formula, whose short-contact derivation is not a static-tire law.
   All resulting signed road heat must remain in the same energy ledger.
4. Freeze a small same-hardware factorial of engine demand and normal load/aero,
   then realistic low/high reference runs. Keep capacities, grip/wear, mount
   temperature, driver traits and fuel laws fixed during that experiment.
   This provides stronger causal separation than the current cross-era rows.
5. Judge warm-up and late stint behavior across references, with retained failures
   and exact repeats; only then select a profile for fresh multi-compound/circuit
   validation and common-fuel screening. A successful diagnostic does not admit
   the whole III field or change I/II preview 5253 automatically.

No final coefficients are chosen here. The physical branch must show that an
operating-condition law helps without excessive complexity or concealed heat
sources. If it fails, source-temperature dependence and tire-specific properties
remain alternative hypotheses; do not force a desired temperature by clipping.
