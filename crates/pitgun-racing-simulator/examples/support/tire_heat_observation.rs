//! Offline, read-only accepted-lap observations. Never changes Solver inputs.
use pitgun_racing_solver::{ResolvedSimulationLapV3, ResolvedSimulationRequestV3, TireParams};
use serde_json::{Value, json};

pub fn disabled(value: &bool) -> bool {
    !value
}

pub fn observe(
    input: &ResolvedSimulationRequestV3,
    lap: &ResolvedSimulationLapV3,
    tire: &TireParams,
) -> Result<Value, String> {
    let profile = input
        .thermal_physics_v2
        .as_ref()
        .ok_or("missing thermal model")?;
    let heat = profile
        .compounds
        .iter()
        .find(|c| c.tire == *tire)
        .ok_or("missing active thermal compound")?
        .heat;
    let ledger = lap
        .thermal_v2
        .as_ref()
        .ok_or("missing thermal ledger")?
        .ledger;
    let s = &lap.solution;
    let n = s.t.len();
    if n < 2
        || [
            s.v.len(),
            s.tire_temp.len(),
            s.tire_carcass_temp.len(),
            s.tire_normal_load_n.len(),
            s.tire_force_utilization.len(),
            s.energy_power_points.len(),
        ]
        .into_iter()
        .any(|len| len != n)
    {
        return Err("missing aligned accepted-lap observations".into());
    }
    let mut duration = 0.;
    let (mut speed_time, mut load_time, mut utilization2_time) = (0., 0., 0.);
    let (mut shaft_time, mut available_time) = (0., 0.);
    let (mut surface_air, mut carcass_air, mut road, mut internal) = (0., 0., 0., 0.);
    let mut max_load = 0.0_f64;
    let air_c = input.config.tire_temp_amb;
    for i in 0..n - 1 {
        let dt = s.t[i + 1] - s.t[i];
        let speed = 0.5 * (s.v[i] + s.v[i + 1]);
        let surface = 0.5 * (s.tire_temp[i] + s.tire_temp[i + 1]);
        let carcass = 0.5 * (s.tire_carcass_temp[i] + s.tire_carcass_temp[i + 1]);
        let load = s.tire_normal_load_n[i];
        let utilization = s.tire_force_utilization[i];
        let powers = s.energy_power_points[i];
        if ![
            dt,
            speed,
            surface,
            carcass,
            load,
            utilization,
            powers.shaft_w,
            powers.available_engine_w,
        ]
        .into_iter()
        .all(f64::is_finite)
            || dt <= 0.
            || speed < 0.
            || load < 0.
        {
            return Err("invalid accepted-lap observations".into());
        }
        duration += dt;
        speed_time += speed * dt;
        load_time += load * dt;
        utilization2_time += utilization * utilization * dt;
        max_load = max_load.max(load);
        shaft_time += powers.shaft_w * dt;
        available_time += powers.available_engine_w * dt;
        surface_air += (heat.surface_air_idle_conductance_w_per_k
            + heat.surface_air_speed_conductance_w_per_k_mps * speed)
            * (surface - air_c)
            * dt;
        carcass_air += heat.carcass_air_conductance_w_per_k * (carcass - air_c) * dt;
        road += heat.surface_road_conductance_w_per_k * (surface - profile.road_temperature_c) * dt;
        internal += heat.surface_carcass_conductance_w_per_k * (surface - carcass) * dt;
    }
    let rolling_heat = ledger.tire_rolling_dissipation_j * heat.rolling_heat_fraction;
    let deformation_heat = ledger.tire_deformation_dissipation_j * heat.deformation_heat_fraction;
    let surface_heat = deformation_heat * heat.deformation_surface_fraction;
    let carcass_heat = rolling_heat + (1. - heat.deformation_surface_fraction) * deformation_heat;
    Ok(json!({
        "schema_version":"pitgun.offline-tire-heat-observation/v1",
        "duration_s":duration,"accepted_samples":n,
        "contact_speed_time_mean_mps":speed_time/duration,
        "aggregate_normal_load_time_mean_n":load_time/duration,
        "aggregate_normal_load_max_n":max_load,
        "contact_utilization_time_rms":(utilization2_time/duration).sqrt(),
        "accepted_mean_engine_shaft_w":shaft_time/duration,
        "accepted_mean_engine_available_w":available_time/duration,
        "accepted_shaft_work_minus_thermal_ledger_j":shaft_time-ledger.engine_shaft_work_j,
        "source_partition_from_accepted_ledger_j":{
            "rolling_to_tire":rolling_heat,"deformation_to_tire":deformation_heat,
            "surface":surface_heat,"carcass":carcass_heat,
            "partition_minus_generated_ledger":surface_heat+carcass_heat-ledger.tire_generated_heat_j},
        "estimated_exchange_j":{
            "surface_to_air":surface_air,"carcass_to_air":carcass_air,
            "surface_to_road":road,"surface_to_carcass":internal},
        "estimate_minus_accepted_ledger_j":{
            "air":surface_air+carcass_air-ledger.tire_air_exchange_signed_j,
            "road":road-ledger.tire_road_exchange_signed_j},
        "estimator":"trapezoidal endpoint temperatures; midpoint accepted speed; held segment load/powers. Exchange splits are estimates, not internal thermal-substep ledgers.",
        "aggregation":"all four tires; no reconstructed individual-wheel loads",
        "environment":{"air_c":air_c,"road_c":profile.road_temperature_c},
        "heat_parameters":heat
    }))
}
