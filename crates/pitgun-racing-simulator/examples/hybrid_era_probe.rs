//! Local hybrid-era qualification through the same input resolver as the game.
use pitgun_contract::canonical_json_digest;
use pitgun_racing_simulator::{RacingCatalogSnapshot, RunRaceRequest, qualified_career};
use pitgun_racing_solver::{
    ResolvedSimulationRequestV3, ResolvedSimulationSessionV3, ResolvedSimulationStepV3,
    lap_boundary::{BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1},
    thermal_physics::ThermalLedgerV2,
    tire_temperature_grip_factor, tire_wear_grip_factor,
};
use serde_json::{Value, json};
fn execute(
    input: ResolvedSimulationRequestV3,
    policy: &pitgun_racing_simulator::tire_operating::TireOperatingPolicyV1,
    ids: Vec<String>,
    hybrid: Option<pitgun_racing_simulator::hybrid_hardware::RacingHybridHardwareReceiptV1>,
) -> Result<Value, String> {
    let receipt = json!({"physical_input_digest":canonical_json_digest(&json!({"input":&input,"hybrid":&hybrid})).map_err(|e|e.to_string())?,"input":input,"hybrid":hybrid});
    let mut expected = input.state.clone();
    let mut speed = 0.;
    let mut carcass = input
        .thermal_physics_v2
        .as_ref()
        .unwrap()
        .initial_carcass_temperature_c;
    let session_request = BoundaryDiagnosticRequestV1 {
        schema_version: BoundaryDiagnosticVersionV1::V1,
        forecast: BoundaryForecastV1::ReachableWearV1,
        recompute_invariant: false,
        input: input.clone(),
    };
    let mut session = if let Some(h) = hybrid {
        ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(
            session_request,
            false,
            h.energy,
        )?
    } else {
        ResolvedSimulationSessionV3::new_boundary_diagnostic(session_request, false)?
    };
    let mut rows = Vec::new();
    let mut jumps = [0.0_f64; 5];
    let mut ledger = ThermalLedgerV2::default();
    let mut pit_resets = true;
    let outcome = loop {
        match session.advance() {
            Ok(ResolvedSimulationStepV3::Lap(lap)) => {
                let s = &lap.solution;
                let start = [
                    s.v[0],
                    s.temp[0],
                    s.tire_temp[0],
                    s.tire_carcass_temp[0],
                    s.tire_wear[0],
                ];
                let previous = [
                    speed,
                    expected.engine_temp,
                    expected.tire_temp,
                    carcass,
                    expected.tire_wear,
                ];
                for i in 0..5 {
                    jumps[i] = jumps[i].max((start[i] - previous[i]).abs());
                }
                let tire = input
                    .pit_plan
                    .stops
                    .iter()
                    .rev()
                    .find(|p| p.lap < lap.lap_index)
                    .map(|p| &p.tire)
                    .unwrap_or(&input.vehicle.tire);
                let (mut duration, mut ts, mut tb, mut peak, mut derated) = (0., 0., 0., 0., 0.);
                let mut minimum_power = 1.0_f64;
                let (mut hot, mut cold, mut grip_sum, mut wear_grip_sum) = (0., 0., 0., 0.);
                let compound_id = &ids[input
                    .pit_plan
                    .stops
                    .iter()
                    .filter(|p| p.lap < lap.lap_index)
                    .count()];
                let [low, high] = policy.compounds[compound_id].peak_grip_window_c;
                for i in 0..s.t.len() - 1 {
                    let dt = s.t[i + 1] - s.t[i];
                    duration += dt;
                    hot += if s.tire_temp[i] > high { dt } else { 0. };
                    cold += if s.tire_temp[i] < low { dt } else { 0. };
                    grip_sum += tire_temperature_grip_factor(s.tire_temp[i], tire) * dt;
                    wear_grip_sum += tire_wear_grip_factor(s.tire_wear[i], tire) * dt;
                    ts += s.tire_temp[i] * dt;
                    tb += s.tire_carcass_temp[i] * dt;
                    if (low..=high).contains(&s.tire_temp[i]) {
                        peak += dt;
                    }
                    minimum_power = minimum_power.min(s.engine_derating_factor[i]);
                    if s.engine_derating_factor[i] < 0.999 {
                        derated += dt;
                    }
                }
                rows.push(json!({"lap":lap.lap_index,"tire_id":ids[input.pit_plan.stops.iter().filter(|p|p.lap<lap.lap_index).count()],"time_s":lap.lap_time_s,"elapsed_s":lap.cumulative_time_s,"surface_mean_c":ts/duration,"hot_fraction":hot/duration,"cold_fraction":cold/duration,"temperature_grip_mean":grip_sum/duration,"wear_grip_mean":wear_grip_sum/duration,"surface_start_c":s.tire_temp[0],"surface_end_c":s.tire_temp.last(),"surface_max_c":s.tire_temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),"carcass_max_c":s.tire_carcass_temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),"fuel_after_lap_kg":lap.state_after_lap.fuel_mass,"mechanical_work_v1":lap.longitudinal_energy_v1,"thermal_ledger":lap.thermal_v2.unwrap().ledger,"carcass_mean_c":tb/duration,"peak_window_fraction":peak/duration,"wear_start":s.tire_wear[0],"wear_end":s.tire_wear.last(),"wear_grip_end":tire_wear_grip_factor(*s.tire_wear.last().unwrap(),tire),"minimum_temperature_grip":s.tire_temp.iter().map(|t|tire_temperature_grip_factor(*t,tire)).fold(1.0_f64,f64::min),"minimum_power_fraction":minimum_power,"derated_time_s":derated,"engine_max_c":s.temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),"service_completed":lap.pit_stop_completed,"driver_lapses":s.driver_lapses_v1.len()}));
                ledger.accumulate(&lap.thermal_v2.unwrap().ledger);
                expected = lap.state_after_lap;
                carcass = lap.thermal_v2.unwrap().carcass_temperature_c;
                speed = lap.end_speed_mps.unwrap_or(0.);
                if lap.pit_stop_completed {
                    pit_resets &= expected.tire_temp == policy.performance.mount_temperature_c
                        && carcass == policy.performance.mount_temperature_c
                        && expected.tire_wear == 0.;
                }
            }
            Ok(ResolvedSimulationStepV3::Complete(result)) => {
                let service = result
                    .longitudinal_energy_v1
                    .as_ref()
                    .unwrap()
                    .service_time_s;
                let drive: f64 = result.lap_times_s.iter().sum();
                let accounting = (result.total_time_s - drive - service).abs();
                let boundary_work = session.boundary_work().unwrap_or_default();
                break json!({"ok":true,"time_s":result.total_time_s,"drive_time_s":drive,"service_time_s":service,"elapsed_accounting_residual_s":accounting,"result_digest":canonical_json_digest(&result).map_err(|e|e.to_string())?,"final_state":result.final_state,"maximum_cap_updates":boundary_work.laps.iter().filter_map(|l|l.reachable.as_ref().map(|r|r.uncommitted_cap_updates)).max().unwrap_or(0),"conservative_recomputes":boundary_work.laps.iter().filter(|l|l.reachable.as_ref().is_some_and(|r|r.conservative_recompute)).count()});
            }
            Err(error) => {
                break json!({"ok":false,"error":error,"accepted_laps":rows.len(),"last_accepted_state":expected});
            }
        }
    };
    Ok(
        json!({"schema":"pitgun.hybrid-era-native-case/v1","receipt":receipt,"outcome":outcome,"laps":rows,"maximum_carry_jumps_speed_engine_surface_carcass_wear":jumps,"pit_resets_exact":pit_resets,"thermal_ledger":ledger}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let mut request: RunRaceRequest = serde_json::from_slice(&std::fs::read(
        args.get(1)
            .ok_or("usage: hybrid_era_probe REQUEST [resolve|field|ACTOR]")?,
    )?)?;
    let mode = args.get(2).map(String::as_str).unwrap_or("player");
    if let Some(mode) = args.get(3) {
        request.input.hybrid_deployment_mode_v1 = Some(serde_json::from_value(json!(mode))?);
    }
    let catalog = RacingCatalogSnapshot::embedded_hybrid_era()?;
    let p = qualified_career::profile(&catalog)?;
    let request = qualified_career::prepare_request(request, &catalog)?;
    let inputs = qualified_career::resolve_cars(&request, &catalog)?;
    let mut result = json!({"schema":"pitgun.hybrid-era-probe/v1","model":qualified_career::hybrid_era_model_identity(),"request":request,
 "physical_inputs":inputs.iter().map(|(id,v)|(id.clone(),canonical_json_digest(v).unwrap())).collect::<std::collections::BTreeMap<_,_>>()});
    if mode == "field" {
        result["result"] = serde_json::to_value(qualified_career::run(request, &catalog)?)?;
    } else if mode != "resolve" {
        let policy = p
            .tire_operating_by_era
            .get(&request.input.era.to_string())
            .or(p.tire_operating.as_ref())
            .ok_or("missing tire policy")?;
        let car = request
            .input
            .race
            .competitors
            .iter()
            .find(|c| c.id == mode)
            .ok_or("unknown actor")?;
        let ids = car
            .stint_strategy
            .as_ref()
            .ok_or("missing stints")?
            .stints
            .iter()
            .map(|s| s.tire_id.clone())
            .collect();
        result["native"] = execute(
            inputs
                .get(mode)
                .ok_or("missing resolved actor")?
                .input
                .clone(),
            policy,
            ids,
            inputs.get(mode).and_then(|c| c.hybrid.clone()),
        )?;
    }
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
