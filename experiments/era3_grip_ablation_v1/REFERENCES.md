# Primary context for thermal response review

Consulted2026-11-28. These sources provide qualitative and test-protocol context,
not proprietary coefficients or measured parameters for Pitgun's reduced model.

- [Mercedes-AMG F1 — INSIGHT: Temperature Talk](https://www.mercedesamgf1.com/news/insight-temperature-talk):
  the team describes a limited useful temperature region, reduced grip below
  it, and performance loss/increased wear above it. Setup, driving and track
  conditions influence temperatures. This supports retaining cold/hot penalties
  while auditing their magnitude and dynamics; it does not identify our Gaussian
  width, heat partition or capacities.
- [Pirelli — Final day of Pirelli testing: Bottas and Vesti on track,30October2025](https://press.pirelli.com/final-day-of-pirelli-testing-bottas-and-vesti-on-track-0/):
  the2026 development test in Mexico used warm-up laps before performance runs,
  with most work onC3. Track temperature reached49°C. It is a useful protocol
  reference for reviewing warm-up, not proof that every compound/vehicle/track
  should reach its window in one lap. Different preparation and thermal
  conditions must be recorded before making a numerical comparison.

Pitgun observations in RESULTS_V1.md are native simulation results, not values
inferred from these articles. Surface and carcass are distinct states. A scalar
surface temperature and normalized wear cannot represent every physical tire
phenomenon; future parameter studies must state which quantity is being fitted.
