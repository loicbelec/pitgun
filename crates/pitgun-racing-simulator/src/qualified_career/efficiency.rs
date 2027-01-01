//! Era V local preview. Resolve once per car, outside the integration loop.
use super::{QualifiedCareerProfile, ResolvedSimulationRequestV3, works_flow_limit_w};
use crate::cooling_hardware::RacingCoolingHardwareReceiptV1;

// Fixed bench conditions. Never size hardware using today's weather or circuit.
const DESIGN_DELTA_K: f64 = 75.;
const DESIGN_SPEED_MPS: f64 = 60.;

fn efficiency_scale(fraction: f64) -> f64 {
    let remaining = 1. - fraction;
    1. + 0.08 * (0.25 - remaining * remaining)
}

pub(super) fn apply(
    input: &mut ResolvedSimulationRequestV3,
    profile: &QualifiedCareerProfile,
    radiator: &RacingCoolingHardwareReceiptV1,
    engine_points: f64,
) -> Result<(), String> {
    // Median shaft duty in V6's 24-race survey, rounded to the closest 5%.
    let duty = match radiator.installed_engine_id.as_str() {
        "v6t" => 0.65,
        "v6t_hybrid" => 0.55,
        _ => return Ok(()),
    };
    let fuel = input
        .fuel_mass
        .as_mut()
        .ok_or("missing combustion parameters")?;
    let thermal = input
        .thermal_physics_v2
        .as_mut()
        .ok_or("missing engine thermal model")?;
    let heat = &mut thermal.engine;
    let lhv = heat.fuel_lower_heating_value_j_per_kg;
    let idle_w = fuel.idle_fuel_flow_kg_per_s * lhv;
    let catalog_eta = 3_600_000. / (fuel.brake_specific_fuel_consumption_kg_per_kwh * lhv);
    let above_idle_w = match radiator.installed_engine_id.as_str() {
        "v6t" => {
            fuel.maximum_ice_shaft_power_w
                .ok_or("missing turbo limit")?
                / catalog_eta
        }
        _ => works_flow_limit_w(profile)? - idle_w,
    };

    // Reference heat rejection at unit size. Keep the existing thermostat,
    // passive losses, thermal capacity, size curve and drag cost. Better engine
    // efficiency reduces actual waste heat without shrinking the radiator.
    let design_w =
        (idle_w + duty * above_idle_w * (1. - catalog_eta)) * heat.coolant_waste_fraction;
    let unit_idle = heat.radiator_idle_conductance_w_per_k / radiator.size;
    let unit_speed = (design_w / DESIGN_DELTA_K - unit_idle - heat.passive_conductance_w_per_k)
        / DESIGN_SPEED_MPS;
    if !unit_speed.is_finite() || unit_speed <= 0. {
        return Err("invalid era V heat rejection design point".into());
    }
    heat.radiator_speed_conductance_w_per_k_mps = unit_speed * radiator.size;

    let cap = crate::V3CandidateExperimentProfile::default()
        .tuning_response
        .development_points_cap;
    let scale = efficiency_scale(engine_points.round().clamp(0., cap) / cap);
    fuel.brake_specific_fuel_consumption_kg_per_kwh /= scale;
    // Preserve the fuel flow envelope. Hybrid hardware resolves its own
    // shaft limit from the new specific consumption immediately afterwards.
    if let Some(limit) = &mut fuel.maximum_ice_shaft_power_w {
        *limit *= scale;
    }
    fuel.validate()?;
    thermal.validate(fuel)
}
