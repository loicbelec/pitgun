//! Offline era-III probe. Shared thermal/energy solver; no game/runtime admission.
use pitgun_contract::canonical_json_digest;
use pitgun_racing_contract::{CompetitorStintStrategy, RacingDrivingMode};
use pitgun_racing_simulator::{
    RacingCatalogSnapshot, RunRaceRequest,
    fuel_preparation::{FuelPreparationPolicyV1, prepare_fuel_v1},
    qualified_career,
    thermal_career::resolve_thermal_career_v1,
    thermal_driver::{
        ThermalDriverPolicyV1, apply_thermal_driver_v1, resolve_thermal_driver_resource_v1,
        resolve_thermal_driver_v1,
    },
    tire_operating::{TireOperatingPolicyV1, compile_tire_operating_v1},
};
use pitgun_racing_solver::{
    ResolvedSimulationRequestV3, ResolvedSimulationSessionV3, ResolvedSimulationStepV3, TireParams,
    TireWearGripCurveV1,
    lap_boundary::{BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1},
    thermal_physics::ThermalLedgerV2,
    tire_temperature_grip_factor, tire_wear_grip_factor,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[path = "support/tire_heat_observation.rs"]
mod heat_observation;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    policy_id: String,
    circuit: String,
    seed: u64,
    fixture_id: String,
    actor: String,
    kind: String,
    effective_budget: u16,
    effective_allocation: [u16; 4],
    downforce: f64,
    gear: f64,
    mode: RacingDrivingMode,
    strategy: CompetitorStintStrategy,
    /// Explicit experimental energy revision; absent retains the historical path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    energy_supply_revision: Option<String>,
    /// Offline observability only; false/absent retains historical output bytes.
    #[serde(default, skip_serializing_if = "heat_observation::disabled")]
    observe_heat_v1: bool,
    /// Existing accepted-lap work ledger only; no solver or control intervention.
    #[serde(default, skip_serializing_if = "heat_observation::disabled")]
    observe_mechanical_work_v1: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hybrid_hardware_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hybrid_policy_revision: Option<HybridResearchPolicyV1>,
    #[serde(default, skip_serializing_if = "heat_observation::disabled")]
    hybrid_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial_fuel_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fixture_revision: Option<u8>,
    /// Offline diagnostic intervention only; absent cases retain historical bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direct_grip_ablation: Option<DirectGripAblationV1>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
enum HybridResearchPolicyV1 {
    #[serde(rename = "modern_flow_limit_v1")]
    ModernFlowLimitV1,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
enum DirectGripAblationV1 {
    #[serde(rename = "no_temperature_grip")]
    Temperature,
    #[serde(rename = "no_wear_grip")]
    Wear,
    #[serde(rename = "no_direct_grip_loss")]
    Both,
}

fn ablate_direct_grip(tire: &mut TireParams, mode: DirectGripAblationV1) {
    if mode != DirectGripAblationV1::Wear {
        tire.temp_min_k = 1.0;
    }
    if mode != DirectGripAblationV1::Temperature {
        // The candidate uses an explicit progressive curve; changing only the
        // legacy wear_grip_k would not disable its actual direct wear loss.
        tire.wear_grip_curve = Some(TireWearGripCurveV1::Progressive {
            linear_loss: 0.0,
            late_life_loss: 0.0,
            late_life_power: 4,
        });
    }
}

fn apply_direct_grip_ablation(
    input: &mut ResolvedSimulationRequestV3,
    mode: DirectGripAblationV1,
) -> Result<(), String> {
    ablate_direct_grip(&mut input.vehicle.tire, mode);
    for stop in &mut input.pit_plan.stops {
        ablate_direct_grip(&mut stop.tire, mode);
    }
    for compound in &mut input.thermal_physics_v2.as_mut().unwrap().compounds {
        ablate_direct_grip(&mut compound.tire, mode);
    }
    // Keep heat/work, thermal wear accumulation, engine, fuel, preparation and
    // all ordinary Solver validation active. No production policy is modified.
    ResolvedSimulationSessionV3::new(input.clone())?;
    Ok(())
}

#[cfg(test)]
fn execute(policy: &TireOperatingPolicyV1, case: &Case, audit_only: bool) -> Result<Value, String> {
    execute_with_fuel_estimate(policy, case, audit_only, None)
}

fn execute_with_fuel_estimate(
    policy: &TireOperatingPolicyV1,
    case: &Case,
    audit_only: bool,
    fuel_policy: Option<&FuelPreparationPolicyV1>,
) -> Result<Value, String> {
    let bytes = match case.fixture_revision {
        None | Some(1) => include_str!(
            "../../../experiments/era3_joint_preparation_v1/results/career-fixtures-v1.json"
        ),
        Some(2) => {
            include_str!("../../../experiments/era3_common_fuel_v1/results/career-fixtures-v2.json")
        }
        _ => return Err("unsupported career fixture revision".into()),
    };
    let fixtures: Value = serde_json::from_str(bytes).map_err(|e| e.to_string())?;
    let fixture = fixtures["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"].as_str() == Some(case.fixture_id.as_str()))
        .ok_or("missing retained career fixture")?;
    let era = fixture["era"].as_i64().ok_or("missing era")? as i32;
    if era != 3 {
        return Err("unsupported era".into());
    }
    let fixture_offsets: [u64; 4] = ["aero", "chassis", "engine", "cooling"]
        .map(|axis| fixture["offsets"][axis].as_u64().unwrap());
    let discretionary = fixture["discretionaryPoints"].as_u64().unwrap();
    let fixture_budget = discretionary + fixture_offsets.iter().sum::<u64>();
    let (offsets, components, min_downforce, max_downforce) = match case.kind.as_str() {
        "career" => {
            if case.actor != "balanced_reference"
                || u64::from(case.effective_budget) != fixture_budget
            {
                return Err(
                    "career case requires actual fixture budget and reference player".into(),
                );
            }
            (
                fixture_offsets,
                fixture["technology"]["components"].clone(),
                fixture["sliders"]["downforce"][0].as_f64().unwrap(),
                fixture["sliders"]["downforce"][1].as_f64().unwrap(),
            )
        }
        "field" => {
            let upper = fixtures["ownershipEnvelopes"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v["availableEffectiveCap"].as_u64())
                .max()
                .unwrap();
            let lower = fixtures["fixtures"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    v["discretionaryPoints"].as_u64().unwrap()
                        + ["aero", "chassis", "engine", "cooling"]
                            .iter()
                            .map(|axis| v["offsets"][axis].as_u64().unwrap())
                            .sum::<u64>()
                })
                .min()
                .unwrap();
            if !(lower..=upper).contains(&u64::from(case.effective_budget)) {
                return Err("outside exported era-III effective field envelope".into());
            }
            let developed = fixtures["fixtures"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["id"] == "craft_engineering:era3-developed")
                .unwrap();
            (
                ["aero", "chassis", "engine", "cooling"]
                    .map(|axis| developed["offsets"][axis].as_u64().unwrap()),
                fixtures["opponentTechnology"]["components"].clone(),
                0.0,
                1.0,
            )
        }
        _ => return Err("unknown budget kind".into()),
    };
    let a = case.effective_allocation;
    let effective_budget = u64::from(case.effective_budget);
    if a.iter().map(|v| u64::from(*v)).sum::<u64>() > effective_budget
        || a.iter()
            .zip(offsets)
            .any(|(p, f)| u64::from(*p) < f || *p > 20)
    {
        return Err("effective allocation must fit available cap, floors and axis limits".into());
    }
    if !case.downforce.is_finite() || !(min_downforce..=max_downforce).contains(&case.downforce) {
        return Err("downforce setting unavailable for installed components".into());
    }
    let catalog = RacingCatalogSnapshot::embedded_validated_career().map_err(|e| e.to_string())?;
    let base = qualified_career::profile(&catalog)?;
    let saved = fixture["preparedRequests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["circuitId"].as_str() == Some(case.circuit.as_str()))
        .ok_or("circuit outside exported regular/invitation contexts")?;
    let laps = saved["request"]["input"]["laps"]
        .as_u64()
        .ok_or("missing pinned GP laps")?;
    let mut wire = saved["request"].clone();
    // Resolve installed components and bonus floors from the retained fixture,
    // never infer an upgraded player engine merely from the era number.
    wire["input"]["competitor_vehicle_components"] = if components.is_null() {
        json!({})
    } else {
        json!({"player":components})
    };
    wire["seed"] = json!(case.seed);
    wire["input"]["seed"] = json!(case.seed);
    wire["input"]["track_id"] = json!(case.circuit);
    wire["input"]["laps"] = json!(laps);
    wire["input"]["pit_strategy"] = json!({"player_pit_laps":case.strategy.pit_laps});
    let tuning = json!({"aero_points":a[0],"chassis_points":a[1],"engine_points":a[2],"cooling_points":a[3],"downforce_slider":case.downforce,"gear_ratio_slider":case.gear});
    let player = &mut wire["input"]["competitors"][0];
    player["budget_cap"] = json!(effective_budget);
    player["tuning"] = tuning;
    player["stint_strategy"] = serde_json::to_value(&case.strategy).map_err(|e| e.to_string())?;
    // Remove ignored legacy presentation fields rather than retaining stale points.
    player.as_object_mut().unwrap().remove("points");
    let request: RunRaceRequest = serde_json::from_value(wire).map_err(|e| e.to_string())?;
    let mut request = request;
    request.input.race.competitors.retain(|c| c.is_player);
    request.input.competitor_profiles.clear();
    let driver_policy = ThermalDriverPolicyV1::from_catalog(&catalog)?;
    let mut input = resolve_thermal_career_v1(
        &request,
        &catalog,
        &base.thermal,
        &driver_policy,
        &std::collections::BTreeMap::new(),
    )?
    .competitors
    .remove("player")
    .ok_or("missing player")?
    .input;
    let compiled = compile_tire_operating_v1(&catalog, &base.thermal, policy)?;
    let ids: Vec<_> = case
        .strategy
        .stints
        .iter()
        .map(|s| s.tire_id.clone())
        .collect();
    compiled
        .performance
        .apply_initial_to_input(&mut input, &ids)?;
    let driver_policy = ThermalDriverPolicyV1::from_catalog(&catalog)?;
    let stream = input
        .driver_lapses_v1
        .as_ref()
        .unwrap()
        .noise_stream_id
        .clone();
    let driver = if case.actor == "balanced_reference" {
        resolve_thermal_driver_v1(
            &catalog,
            "balanced_reference",
            case.mode,
            &driver_policy,
            &stream,
        )?
    } else {
        let person = base.roster.get(&case.actor).ok_or("unknown fixed actor")?;
        if case.mode != person.mode {
            return Err("fixed actor mode must remain frozen".into());
        }
        resolve_thermal_driver_resource_v1(
            &person.resource,
            person.mode,
            &driver_policy,
            &format!("fixed-field:{}", case.actor),
        )?
    };
    apply_thermal_driver_v1(&mut input, &driver)?;
    if let Some(kg) = case.initial_fuel_kg {
        if !kg.is_finite() || !(1.0..=200.0).contains(&kg) {
            return Err("invalid explicit diagnostic initial fuel".into());
        }
        input.state.fuel_mass = kg;
    }
    if let Some(mode) = case.direct_grip_ablation {
        apply_direct_grip_ablation(&mut input, mode)?;
    }
    let energy_supply = if let Some(revision) = &case.energy_supply_revision {
        let energy_policy: pitgun_racing_simulator::energy_supply::RacingEnergySupplyPolicyV1 =
            serde_json::from_str(include_str!(
                "../../../experiments/era_fuel_efficiency_v1/candidate-v1.json"
            ))
            .map_err(|e| e.to_string())?;
        Some(
            pitgun_racing_simulator::energy_supply::apply_energy_supply_v1(
                &mut input,
                &energy_policy,
                components["engine_id"]
                    .as_str()
                    .ok_or("missing installed engine identity")?,
                revision,
            )?,
        )
    } else {
        None
    };
    let hybrid_hardware = if let Some(hardware) = &case.hybrid_hardware_revision {
        let policy_bytes = match case.hybrid_policy_revision {
            Some(HybridResearchPolicyV1::ModernFlowLimitV1) => {
                include_str!("../../../experiments/modern_flow_limit_v1/candidate-v1.json")
            }
            None => include_str!("../../../experiments/hybrid_energy_screen_v1/candidate-v1.json"),
        };
        let policy = serde_json::from_str(policy_bytes).map_err(|e| e.to_string())?;
        Some(
            pitgun_racing_simulator::hybrid_hardware::apply_hybrid_hardware_v1(
                &mut input,
                &policy,
                components["engine_id"]
                    .as_str()
                    .ok_or("missing installed engine")?,
                case.energy_supply_revision
                    .as_deref()
                    .ok_or("hybrid hardware requires explicit energy revision")?,
                hardware,
            )?,
        )
    } else {
        None
    };
    if (case.hybrid_enabled || case.hybrid_policy_revision.is_some()) && hybrid_hardware.is_none() {
        return Err("hybrid controller requires explicit hardware".into());
    }
    if fuel_policy.is_some() && hybrid_hardware.is_some() {
        return Err("hybrid initial fuel estimator is not qualified".into());
    }
    let physical_digest = if let Some(hardware)=&hybrid_hardware {
        canonical_json_digest(&json!({"input":input,"hybrid_energy":if case.hybrid_enabled{Some(hardware.energy)}else{None}}))
    }else{canonical_json_digest(&input)}.map_err(|e| e.to_string())?;
    if let Some(policy) = fuel_policy {
        let (receipt, prepared) = prepare_fuel_v1(&input, policy)?;
        return Ok(
            json!({"schema":"pitgun.era3-initial-fuel-estimate/v1","case":case,"original_physical_input_digest":physical_digest,"preparation":receipt,"prepared_input_available":prepared.is_some(),"scope":"Bounded initial-plan estimate only; no GP, capacity identification or model/runtime admission."}),
        );
    }
    let mut receipt = json!({"policy_id":case.policy_id,"resolved_compounds":input.thermal_physics_v2.as_ref().unwrap().compounds,"policy_digest":compiled.policy_digest,"physical_input_digest":physical_digest,"request_digest":canonical_json_digest(&request).map_err(|e|e.to_string())?,"laps":laps,"budget":effective_budget,"spent_budget":a.iter().map(|v|u64::from(*v)).sum::<u64>(),"unused_budget":effective_budget-a.iter().map(|v|u64::from(*v)).sum::<u64>(),"fixture_available_effective_budget":fixture_budget,"kind":case.kind,"actor":case.actor,"bonus_offsets":offsets,"points":a,"fixture_id":case.fixture_id,"fixture_digest":canonical_json_digest(fixture).map_err(|e|e.to_string())?,"components":components,"driver":driver,"initial_state":input.state,"engine":input.vehicle.engine,"mechanical":input.mechanical,"pit_loss_s":input.config.pit_time_penalty_s,"stops":input.pit_plan.stops.iter().map(|s|s.lap).collect::<Vec<_>>()});
    if let Some(mode) = case.direct_grip_ablation {
        receipt["direct_grip_ablation"] = json!({
            "schema": "pitgun.diagnostic-direct-grip-ablation/v1", "mode": mode,
            "initial_tire": input.vehicle.tire,
            "pit_tires": input.pit_plan.stops.iter().map(|s| &s.tire).collect::<Vec<_>>()
        });
    }
    if let Some(energy) = energy_supply {
        receipt["energy_supply_v1"] = serde_json::to_value(energy).map_err(|e| e.to_string())?;
        receipt["energy_supply_v1"]["resolved_engine_heat"] =
            serde_json::to_value(input.thermal_physics_v2.as_ref().unwrap().engine)
                .map_err(|e| e.to_string())?;
    }
    if let Some(hardware) = &hybrid_hardware {
        receipt["hybrid_hardware_v1"] =
            serde_json::to_value(hardware).map_err(|e| e.to_string())?;
        receipt["hybrid_hardware_v1"]["enabled"] = json!(case.hybrid_enabled);
    }
    if audit_only {
        return Ok(json!({"case":case,"receipt":receipt,"resolved_only":true}));
    }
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
    let mut session = if case.hybrid_enabled {
        ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(
            session_request,
            false,
            hybrid_hardware.as_ref().unwrap().energy,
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
                rows.push(json!({"lap":lap.lap_index,"tire_id":ids[input.pit_plan.stops.iter().filter(|p|p.lap<lap.lap_index).count()],"time_s":lap.lap_time_s,"elapsed_s":lap.cumulative_time_s,"surface_mean_c":ts/duration,"hot_fraction":hot/duration,"cold_fraction":cold/duration,"temperature_grip_mean":grip_sum/duration,"wear_grip_mean":wear_grip_sum/duration,"surface_start_c":s.tire_temp[0],"surface_end_c":s.tire_temp.last(),"surface_max_c":s.tire_temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),"carcass_max_c":s.tire_carcass_temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),"fuel_after_lap_kg":lap.state_after_lap.fuel_mass,"thermal_ledger":lap.thermal_v2.unwrap().ledger,"carcass_mean_c":tb/duration,"peak_window_fraction":peak/duration,"wear_start":s.tire_wear[0],"wear_end":s.tire_wear.last(),"wear_grip_end":tire_wear_grip_factor(*s.tire_wear.last().unwrap(),tire),"minimum_temperature_grip":s.tire_temp.iter().map(|t|tire_temperature_grip_factor(*t,tire)).fold(1.0_f64,f64::min),"minimum_power_fraction":minimum_power,"derated_time_s":derated,"engine_max_c":s.temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),"service_completed":lap.pit_stop_completed,"driver_lapses":s.driver_lapses_v1.len()}));
                if case.observe_heat_v1 {
                    rows.last_mut().unwrap()["heat_observation_v1"] =
                        heat_observation::observe(&input, &lap, tire)?;
                }
                if case.observe_mechanical_work_v1 {
                    rows.last_mut().unwrap()["mechanical_work_v1"] = serde_json::to_value(
                        lap.longitudinal_energy_v1
                            .as_ref()
                            .ok_or("mechanical observation: accepted work ledger required")?,
                    )
                    .map_err(|e| e.to_string())?;
                }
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
        json!({"schema":"pitgun.era3-joint-native-case/v1","case":case,"receipt":receipt,"outcome":outcome,"laps":rows,"maximum_carry_jumps_speed_engine_surface_carcass_wear":jumps,"pit_resets_exact":pit_resets,"thermal_ledger":ledger}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2
        && !(args.len() == 3 && args[2] == "--resolve-only")
        && !(args.len() == 4 && args[2] == "--fuel-estimate")
    {
        return Err(
            "usage: era3_budget_probe POLICY CASE [--resolve-only | --fuel-estimate FUEL_POLICY]"
                .into(),
        );
    }
    let policy: TireOperatingPolicyV1 = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    let case: Case = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let fuel_policy = if args.len() == 4 {
        Some(serde_json::from_slice::<FuelPreparationPolicyV1>(
            &std::fs::read(&args[3])?,
        )?)
    } else {
        None
    };
    let output = match execute_with_fuel_estimate(
        &policy,
        &case,
        args.len() == 3,
        fuel_policy.as_ref(),
    ) {
        Ok(output) => output,
        Err(error) => {
            json!({"schema":"pitgun.era3-joint-native-case/v1","case":case,"outcome":{"ok":false,"phase":"resolution","error":error}})
        }
    };
    println!("{}", serde_json::to_string(&output)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> TireOperatingPolicyV1 {
        serde_json::from_str(include_str!(
            "../../../experiments/thermal_balance_sensitivity_v1/rolling-heat-065.json"
        ))
        .unwrap()
    }
    fn case() -> Case {
        serde_json::from_value(json!({"id":"era3-test","policy_id":"rolling-heat-065","circuit":"BARCELONA","seed":83017,
 "fixture_id":"craft_engineering:era3-developed","actor":"franz_hermann","kind":"field","effective_budget":34,"effective_allocation":[7,8,12,7],"downforce":0.5,"gear":0.5,"mode":"balanced",
 "strategy":{"stints":[{"tire_id":"medium","laps":33},{"tire_id":"hard","laps":33}],"pit_laps":[33]}})).unwrap()
    }
    #[test]
    fn explicit_energy_revision_preserves_hardware_and_binds_derived_consumption() {
        let mut c = case();
        assert!(
            serde_json::to_value(&c)
                .unwrap()
                .get("energy_supply_revision")
                .is_none()
        );
        let before = execute(&policy(), &c, true).unwrap();
        c.energy_supply_revision = Some("turbo_initial".into());
        let after = execute(&policy(), &c, true).unwrap();
        for key in [
            "engine",
            "mechanical",
            "driver",
            "components",
            "initial_state",
            "points",
            "resolved_compounds",
            "request_digest",
        ] {
            assert_eq!(before["receipt"][key], after["receipt"][key]);
        }
        assert_ne!(
            before["receipt"]["physical_input_digest"],
            after["receipt"]["physical_input_digest"]
        );
        let e = &after["receipt"]["energy_supply_v1"];
        assert_eq!(e["engine_revision_id"], "turbo_initial");
        let b = e["fuel_consumption"]["brake_specific_fuel_consumption_kg_per_kwh"]
            .as_f64()
            .unwrap();
        let eta = e["brake_thermal_efficiency"].as_f64().unwrap();
        let lhv = e["lower_heating_value_j_per_kg"].as_f64().unwrap();
        assert!((b * eta * lhv - 3_600_000.).abs() < 1e-8);
        c.energy_supply_revision = Some("classic_v8_initial".into());
        assert!(execute(&policy(), &c, true).is_err());
    }
    #[test]
    fn heat_observation_is_output_only_and_absent_by_default() {
        let mut c = case();
        assert!(
            serde_json::to_value(&c)
                .unwrap()
                .get("observe_heat_v1")
                .is_none()
        );
        let baseline = execute(&policy(), &c, true).unwrap();
        c.observe_heat_v1 = true;
        let observed = execute(&policy(), &c, true).unwrap();
        assert_eq!(baseline["receipt"], observed["receipt"]);
        assert_eq!(observed["case"]["observe_heat_v1"], true);
    }
    #[test]
    fn mechanical_observation_is_output_only_and_absent_by_default() {
        let mut c = case();
        assert!(
            serde_json::to_value(&c)
                .unwrap()
                .get("observe_mechanical_work_v1")
                .is_none()
        );
        let baseline = execute(&policy(), &c, true).unwrap();
        c.observe_mechanical_work_v1 = true;
        let observed = execute(&policy(), &c, true).unwrap();
        assert_eq!(baseline["receipt"], observed["receipt"]);
        assert_eq!(observed["case"]["observe_mechanical_work_v1"], true);
    }
    #[test]
    fn hybrid_hardware_adds_explicit_mass_and_binds_controller_separately() {
        let mut c = case();
        c.energy_supply_revision = Some("hybrid_ice_candidate".into());
        let baseline = execute(&policy(), &c, true).unwrap();
        c.hybrid_hardware_revision = Some("kinetic_300".into());
        let disabled = execute(&policy(), &c, true).unwrap();
        assert_eq!(
            disabled["receipt"]["hybrid_hardware_v1"]["additional_vehicle_mass_kg"],
            50.
        );
        assert_eq!(
            disabled["receipt"]["hybrid_hardware_v1"]["resolved_empty_mass_kg"],
            850.
        );
        for key in [
            "engine",
            "mechanical",
            "driver",
            "initial_state",
            "components",
            "points",
            "resolved_compounds",
            "energy_supply_v1",
        ] {
            assert_eq!(baseline["receipt"][key], disabled["receipt"][key]);
        }
        c.hybrid_enabled = true;
        let enabled = execute(&policy(), &c, true).unwrap();
        assert_ne!(
            disabled["receipt"]["physical_input_digest"],
            enabled["receipt"]["physical_input_digest"]
        );
        assert_eq!(enabled["receipt"]["hybrid_hardware_v1"]["enabled"], true);
        c.hybrid_hardware_revision = None;
        assert!(execute(&policy(), &c, true).is_err());
    }
    #[test]
    fn modern_flow_limit_resolves_from_actual_fuel_conversion_and_idle_energy() {
        let mut c = case();
        c.energy_supply_revision = Some("hybrid_ice_candidate".into());
        c.hybrid_hardware_revision = Some("flow3000_hybrid".into());
        c.hybrid_policy_revision = Some(HybridResearchPolicyV1::ModernFlowLimitV1);
        c.hybrid_enabled = true;
        let d = execute(&policy(), &c, true).unwrap();
        let r = &d["receipt"];
        let h = &r["hybrid_hardware_v1"];
        let e = &r["energy_supply_v1"];
        let limit = h["energy"]["parameters"]["maximum_ice_shaft_power_w"]
            .as_f64()
            .unwrap();
        let eta = e["brake_thermal_efficiency"].as_f64().unwrap();
        let lhv = e["lower_heating_value_j_per_kg"].as_f64().unwrap();
        let idle = e["fuel_consumption"]["idle_fuel_flow_kg_per_s"]
            .as_f64()
            .unwrap();
        assert!((limit / eta + idle * lhv - 3e9 / 3600.).abs() < 1e-8);
        assert_eq!(h["resolved_empty_mass_kg"], 850.);
        c.hybrid_hardware_revision = None;
        assert!(execute(&policy(), &c, true).is_err());
    }
    #[test]
    fn field_keeps_turbo_traits_and_cap() {
        let r = execute(&policy(), &case(), true).unwrap();
        assert_eq!(r["receipt"]["components"]["engine_id"], "v6t");
        assert_eq!(r["receipt"]["budget"], 34);
        assert_eq!(
            r["receipt"]["driver"]["lapse_profile"]["noise_stream_id"],
            "fixed-field:franz_hermann"
        );
    }
    #[test]
    fn entry_player_keeps_actual_v8() {
        let mut c = case();
        c.kind = "career".into();
        c.actor = "balanced_reference".into();
        c.fixture_id = "craft_engineering:era3-entry".into();
        c.effective_budget = 24;
        c.effective_allocation = [4, 6, 8, 6];
        let r = execute(&policy(), &c, true).unwrap();
        assert_eq!(r["receipt"]["components"]["engine_id"], "v8_1970");
    }
    #[test]
    fn unused_points_above_axis_saturation_are_explicit() {
        let mut c = case();
        c.effective_budget = 82;
        c.effective_allocation = [20; 4];
        let r = execute(&policy(), &c, true).unwrap();
        assert_eq!(r["receipt"]["spent_budget"], 80);
        assert_eq!(r["receipt"]["unused_budget"], 2);
    }
    #[test]
    fn rejects_unknown_contexts_caps_and_floor_violations() {
        let mut c = case();
        c.circuit = "YASMARINA".into();
        assert!(execute(&policy(), &c, true).is_err());
        c = case();
        c.effective_budget = 83;
        assert!(execute(&policy(), &c, true).is_err());
        c = case();
        c.effective_allocation = [0, 8, 19, 7];
        assert!(execute(&policy(), &c, true).is_err());
    }
    #[test]
    fn every_exported_doctrine_and_circuit_resolves_actual_components() {
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../../experiments/era3_joint_preparation_v1/results/career-fixtures-v1.json"
        ))
        .unwrap();
        let mut count = 0;
        for fixture in fixtures["fixtures"].as_array().unwrap() {
            for saved in fixture["preparedRequests"].as_array().unwrap() {
                let mut c = case();
                c.kind = "career".into();
                c.actor = "balanced_reference".into();
                c.fixture_id = fixture["id"].as_str().unwrap().into();
                c.circuit = saved["circuitId"].as_str().unwrap().into();
                c.effective_budget = (fixture["discretionaryPoints"].as_u64().unwrap()
                    + ["aero", "chassis", "engine", "cooling"]
                        .iter()
                        .map(|a| fixture["offsets"][a].as_u64().unwrap())
                        .sum::<u64>()) as u16;
                let tuning = &saved["request"]["input"]["competitors"][0]["tuning"];
                c.effective_allocation = [
                    "aero_points",
                    "chassis_points",
                    "engine_points",
                    "cooling_points",
                ]
                .map(|a| tuning[a].as_f64().unwrap() as u16);
                let laps = saved["request"]["input"]["laps"].as_u64().unwrap() as u16;
                let split = laps / 2;
                c.strategy=serde_json::from_value(json!({"stints":[{"tire_id":"medium","laps":split},{"tire_id":"hard","laps":laps-split}],"pit_laps":[split]})).unwrap();
                let r = execute(&policy(), &c, true).unwrap();
                assert_eq!(
                    r["receipt"]["components"],
                    fixture["technology"]["components"]
                );
                assert_eq!(r["receipt"]["laps"], laps);
                count += 1;
            }
        }
        assert_eq!(count, 99);
    }
    #[test]
    fn fuel_estimation_binds_unchanged_physical_input_and_existing_policy() {
        let c = case();
        let original = execute(&policy(), &c, true).unwrap();
        let fuel_policy: FuelPreparationPolicyV1 = serde_json::from_str(include_str!(
            "../../../experiments/fuel_preparation_v1/profile-v1.json"
        ))
        .unwrap();
        let estimated =
            execute_with_fuel_estimate(&policy(), &c, false, Some(&fuel_policy)).unwrap();
        assert_eq!(
            estimated["original_physical_input_digest"],
            original["receipt"]["physical_input_digest"]
        );
        assert_eq!(
            estimated["preparation"]["source_input_digest"],
            original["receipt"]["physical_input_digest"]
        );
        assert_eq!(original["receipt"]["initial_state"]["fuel_mass"], 100.0);
        assert_eq!(
            estimated["preparation"]["pilots"].as_array().unwrap().len(),
            2
        );
    }
    #[test]
    fn explicit_fuel_counterfactual_changes_only_starting_mass() {
        let mut c = case();
        let original = execute(&policy(), &c, true).unwrap();
        c.initial_fuel_kg = Some(110.0);
        let changed = execute(&policy(), &c, true).unwrap();
        assert_eq!(changed["receipt"]["initial_state"]["fuel_mass"], 110.0);
        assert_eq!(changed["receipt"]["points"], original["receipt"]["points"]);
        assert_eq!(
            changed["receipt"]["components"],
            original["receipt"]["components"]
        );
        assert_eq!(changed["receipt"]["driver"], original["receipt"]["driver"]);
        c.initial_fuel_kg = Some(-1.0);
        assert!(execute(&policy(), &c, true).is_err());
    }
    #[test]
    fn practice_only_context_uses_explicit_revision_without_rebinding_old_fixtures() {
        let mut c = case();
        c.circuit = "SAOPAULO".into();
        c.initial_fuel_kg = Some(160.0);
        c.strategy=serde_json::from_value(json!({"stints":[{"tire_id":"medium","laps":35},{"tire_id":"hard","laps":36}],"pit_laps":[35]})).unwrap();
        assert!(execute(&policy(), &c, true).is_err());
        c.fixture_revision = Some(2);
        let r = execute(&policy(), &c, true).unwrap();
        assert_eq!(r["receipt"]["laps"], 71);
        assert_eq!(r["receipt"]["initial_state"]["fuel_mass"], 160.0);
        assert_eq!(r["receipt"]["components"]["engine_id"], "v6t");
    }
    #[test]
    fn absent_ablation_preserves_case_and_receipt_shape() {
        let c = case();
        assert!(
            serde_json::to_value(&c)
                .unwrap()
                .get("direct_grip_ablation")
                .is_none()
        );
        assert!(
            execute(&policy(), &c, true).unwrap()["receipt"]
                .get("direct_grip_ablation")
                .is_none()
        );
    }
    #[test]
    fn direct_ablations_cover_initial_pit_and_thermal_tires_without_changing_heat() {
        let baseline = execute(&policy(), &case(), true).unwrap();
        for mode in [
            DirectGripAblationV1::Temperature,
            DirectGripAblationV1::Wear,
            DirectGripAblationV1::Both,
        ] {
            let mut c = case();
            c.direct_grip_ablation = Some(mode);
            let changed = execute(&policy(), &c, true).unwrap();
            let r = &changed["receipt"];
            for key in [
                "engine",
                "mechanical",
                "driver",
                "initial_state",
                "points",
                "pit_loss_s",
                "stops",
            ] {
                assert_eq!(r[key], baseline["receipt"][key]);
            }
            let diagnostic = &r["direct_grip_ablation"];
            let mut tires = vec![diagnostic["initial_tire"].clone()];
            tires.extend(diagnostic["pit_tires"].as_array().unwrap().iter().cloned());
            for (i, compound) in r["resolved_compounds"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                assert_eq!(
                    compound["heat"],
                    baseline["receipt"]["resolved_compounds"][i]["heat"]
                );
                tires.push(compound["tire"].clone());
            }
            for tire in tires {
                let t: TireParams = serde_json::from_value(tire).unwrap();
                assert_eq!(
                    tire_temperature_grip_factor(200.0, &t) == 1.0,
                    mode != DirectGripAblationV1::Wear
                );
                assert_eq!(
                    tire_wear_grip_factor(1.0, &t) == 1.0,
                    mode != DirectGripAblationV1::Temperature
                );
            }
            assert_ne!(
                r["physical_input_digest"],
                baseline["receipt"]["physical_input_digest"]
            );
        }
    }
    #[test]
    fn unknown_direct_grip_intervention_is_rejected() {
        let mut c = serde_json::to_value(case()).unwrap();
        c["direct_grip_ablation"] = json!("unknown");
        assert!(serde_json::from_value::<Case>(c).is_err());
    }
}
