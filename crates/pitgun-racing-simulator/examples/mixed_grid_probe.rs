//! Offline paired qualification. Each row selects a resolved car. No network, scores or replays.
use pitgun_racing_simulator::{
    RacingCatalogSnapshot, RunRaceRequest,
    qualified_career::{self, QualifiedResolvedCarV1},
};
use pitgun_racing_solver::{
    ResolvedSimulationSessionV3 as Session, ResolvedSimulationStepV3 as Step,
    hybrid_energy::{HybridPlanV4, HybridTacticV4},
    lap_boundary::{BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1},
};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

use pitgun_racing_simulator::works_engines as works_v1;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Chassis {
    Modern,
    MassOnly,
    GripOnly,
    RollingOnly,
    WheelsOnly,
}

// Offline counterfactuals only. No trial is a game request field.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum IvTrial {
    SharedPlan,
    MidpointMass,
    CarbonPlan,
}

use works_v1::CoolingTrial;
use works_v1::wing::WingPolicy;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    key: String,
    actor: Option<String>,
    architecture: Option<works_v1::Architecture>,
    iv_trial: Option<IvTrial>,
    cooling_trial: Option<CoolingTrial>,
    final_drive: Option<works_v1::FinalDrive>,
    rival_wing: Option<WingPolicy>,
    #[serde(default)]
    rival_allocation: bool,
    chassis: Option<Chassis>,
    kg: Option<f64>,
    ice_kw: Option<f64>,
    // Sensitivity runs only. No overrides are accepted by the game.
    grip: Option<f64>,
    torque_scale: Option<f64>,
    #[serde(default)]
    stations_m: Vec<u32>,
    radiator_scale: Option<f64>,
    efficiency_scale: Option<f64>,
    #[serde(default)]
    push: bool,
    #[serde(default)]
    candidate: bool,
    #[serde(default)]
    efficiency: bool,
}

fn transfer(
    original: &mut pitgun_racing_contract::TuningSpec,
    proposed: &pitgun_racing_contract::TuningSpec,
    budget: f64,
) -> Result<(), String> {
    let points = [
        proposed.aero_points,
        proposed.chassis_points,
        proposed.engine_points,
        proposed.cooling_points,
    ];
    if !points
        .iter()
        .all(|p| (0.0..=20.).contains(p) && p.fract() == 0.)
        || points.iter().sum::<f64>() != budget
        || proposed.gear_ratio_slider != original.gear_ratio_slider
        || proposed.downforce_slider != original.downforce_slider
    {
        return Err("allocation study must preserve the catalog budget and sliders".into());
    }
    original.clone_from(proposed);
    Ok(())
}

fn trial_grid(
    raw: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    actor: &str,
    carbon_plan: bool,
    reallocate: bool,
    wing: Option<WingPolicy>,
) -> Result<BTreeMap<String, QualifiedResolvedCarV1>, String> {
    // Admission regenerates the entire rival grid from the catalog. Only
    // restore the studied rival's plan and (if explicitly enabled) points.
    let entrant = raw
        .input
        .race
        .competitors
        .iter()
        .find(|c| {
            if carbon_plan {
                c.id == actor && !c.is_player
            } else {
                c.is_player
            }
        })
        .ok_or("missing study entrant")?;
    let allocation = reallocate.then(|| entrant.tuning.clone());
    let plan = entrant
        .stint_strategy
        .clone()
        .filter(|s| s.pit_laps.len() == 2 || (carbon_plan && s.pit_laps.len() == 1))
        .ok_or("missing or unsupported offline plan")?;
    let mut prepared = qualified_career::prepare_request(raw, snapshot)?;
    let target = prepared
        .input
        .race
        .competitors
        .iter_mut()
        .find(|c| c.id == actor && !c.is_player)
        .ok_or("plan comparison requires a rival")?;
    target.stint_strategy = Some(plan);
    if let Some(allocation) = allocation {
        transfer(&mut target.tuning, &allocation, target.budget_cap)?;
    }
    if let Some(policy) = wing {
        target.tuning.downforce_slider = policy.setting(
            &prepared.input.race.track_id,
            target.tuning.downforce_slider,
        )?;
    }
    qualified_career::resolve_cars(&prepared, snapshot)
}

fn execute(mut car: QualifiedResolvedCarV1, c: &Case) -> Result<serde_json::Value, String> {
    if matches!(
        c.iv_trial,
        Some(IvTrial::MidpointMass | IvTrial::CarbonPlan)
    ) {
        works_v1::fit_carbon_monocoque(&mut car)?;
    }
    if let Some(grip) = c.grip {
        if !matches!(c.chassis, Some(Chassis::Modern)) || !(1.5..=1.8).contains(&grip) {
            return Err("grip study needs the modern chassis and a bounded coefficient".into());
        }
        car.input.vehicle.chassis.mu0 = grip;
    }
    if let Some(scale) = c.torque_scale {
        if car.hybrid.is_some()
            || c.chassis.is_some()
            || c.ice_kw.is_some()
            || !(0.75..=1.1).contains(&scale)
        {
            return Err("invalid engine map study".into());
        }
        for v in &mut car.input.vehicle.engine.trq {
            *v *= scale;
        }
    }
    if let Some(kg) = c.kg {
        car.input.state.fuel_mass = kg;
    }
    if let Some(kw) = c.ice_kw {
        if let Some(h) = car.hybrid.as_mut() {
            h.energy.parameters.maximum_ice_shaft_power_w = Some(kw * 1000.);
        } else {
            car.input
                .fuel_mass
                .as_mut()
                .unwrap()
                .maximum_ice_shaft_power_w = Some(kw * 1000.);
        }
    }
    let heat = &mut car
        .input
        .thermal_physics_v2
        .as_mut()
        .ok_or("thermal model required")?
        .engine;
    if let Some(scale) = c.radiator_scale {
        if !scale.is_finite() || scale <= 0. {
            return Err("invalid radiator scale".into());
        }
        heat.radiator_speed_conductance_w_per_k_mps *= scale;
    }
    let consumption = car.input.fuel_mass.as_mut().ok_or("fuel model required")?;
    let limit = if let Some(h) = car.hybrid.as_mut() {
        &mut h.energy.parameters.maximum_ice_shaft_power_w
    } else {
        &mut consumption.maximum_ice_shaft_power_w
    };
    if let Some(scale) = c.efficiency_scale {
        if !scale.is_finite() || scale <= 0. || c.ice_kw.is_some() {
            return Err("invalid or conflicting efficiency override".into());
        }
        consumption.brake_specific_fuel_consumption_kg_per_kwh /= scale;
        *limit
            .as_mut()
            .ok_or("efficiency sweep needs a flow-limited engine")? *= scale;
    }
    let efficiency = 3_600_000.
        / (consumption.brake_specific_fuel_consumption_kg_per_kwh
            * heat.fuel_lower_heating_value_j_per_kg);
    let conductance = heat.radiator_speed_conductance_w_per_k_mps;
    let fuel = car.input.state.fuel_mass;
    let chassis = car.input.vehicle.chassis.clone();
    let losses = car.input.mechanical.driveline_efficiency;
    let ratios = car.input.vehicle.engine.gear_ratios.clone();
    let sixth_ceiling_mps =
        car.input.vehicle.engine.n_max * std::f64::consts::TAU * chassis.r_wheel
            / (60. * ratios.last().ok_or("no top gear")?);
    let mut top_gear_s = 0.0;
    let mut near_ceiling_s = 0.0;
    let curvature = car.input.track.kappa.clone();
    let gravity = chassis.g;
    let mut dynamics = diagnostics::Dynamics::default();
    let mut profile = diagnostics::Profile::new(&c.stations_m, &car.input.track.s)?;
    let request = BoundaryDiagnosticRequestV1 {
        schema_version: BoundaryDiagnosticVersionV1::V1,
        forecast: BoundaryForecastV1::ReachableWearV1,
        recompute_invariant: false,
        input: car.input,
    };
    let plan = c.push.then_some(HybridPlanV4 {
        first_lap: 1,
        mode: HybridTacticV4::Harvest,
        next: Some(HybridTacticV4::Attack),
    });
    let mut session = if let Some(h) = car.hybrid {
        if c.candidate {
            Session::new_hybrid_control_v6(request, false, h.energy, plan)?
        } else {
            Session::new_hybrid_control_v5(request, false, h.energy, plan)?
        }
    } else {
        Session::new_boundary_diagnostic(request, false)?
    };
    let mut peak = [0.0_f64; 5];
    let mut best = f64::INFINITY;
    let mut second = None;
    loop {
        match session.advance()? {
            Step::Lap(lap) => {
                best = best.min(lap.lap_time_s);
                if lap.lap_index == 2 {
                    second = Some(lap.lap_time_s);
                }
                let s = &lap.solution;
                dynamics.observe(s, &curvature, gravity)?;
                if c.final_drive.is_some() {
                    for (i, ts) in s.t.windows(2).enumerate() {
                        if usize::from(s.gear[i]) == ratios.len() {
                            let dt = ts[1] - ts[0];
                            top_gear_s += dt;
                            if s.v[i] >= 0.99 * sixth_ceiling_mps {
                                near_ceiling_s += dt;
                            }
                        }
                    }
                }
                if lap.lap_index > 1 {
                    profile.observe(s)?;
                }
                for p in &s.energy_power_points {
                    peak[0] = peak[0].max(p.shaft_w / 1000.);
                    peak[1] = peak[1].max(p.wheel_w / 1000.);
                }
                for p in &s.hybrid_telemetry_v1 {
                    peak[2] = peak[2].max(p.deployed_shaft_power_w / 1000.);
                }
                for v in &s.v {
                    peak[3] = peak[3].max(v * 3.6);
                }
                for t in &s.temp {
                    peak[4] = peak[4].max(*t);
                }
            }
            Step::Complete(out) => {
                let rounded_laps_ms: u64 = out
                    .lap_times_s
                    .iter()
                    .map(|s| (s * 1000.).round() as u64)
                    .sum();
                let service_ms = ((out.total_time_s - out.lap_times_s.iter().sum::<f64>()) * 1000.)
                    .round() as u64;
                let ledger = out.longitudinal_energy_v1.as_ref().unwrap();
                let h = ledger.hybrid_energy_v1;
                let thermal = out.thermal_v2.as_ref().unwrap().ledger;
                let mechanical = out.mechanical_diagnostics_v3.as_ref().unwrap();
                let mut result = json!({"dynamics": dynamics.summary(), "flying":profile.summary(), "fuel":fuel,"left":out.final_state.fuel_mass,"total":out.total_time_s,"best":best,"second":second,
                  "rounded_total_ms":rounded_laps_ms + service_ms, "service_ms":service_ms,
                  "ice":peak[0],"wheel":peak[1],"assist":peak[2],"vmax":peak[3],"temp":peak[4],"laps":out.lap_times_s.len(),
                  "ice_mj":ledger.engine_shaft_work_j*1e-6,
                  "chassis":chassis, "driveline_efficiency":losses, "gears":ratios,
                  "efficiency":efficiency, "conductance":conductance,
                  "derated_s":mechanical.engine_derated_time_s,
                  "coolant_mj":thermal.engine_coolant_heat_j*1e-6,
                  "chemical_mj":thermal.fuel_chemical_energy_j*1e-6,
                  "drag_m2":mechanical.fixed_drag_area_m2,
                  "thermal_residual_j":ledger.maximum_thermal_balance_residual_j,
                  "fuel_residual_j":thermal.maximum_fuel_balance_residual_j,
                  "deploy_mj":h.map(|x|x.ledger.deployed_shaft_j*1e-6),
                  "recovered_mj":h.map(|x|x.ledger.charged_store_energy_j*1e-6),
                  "balance_j":h.map(|x|x.ledger.maximum_balance_residual_j)});
                if c.final_drive.is_some() {
                    result["top_gear"] = json!({"time_s":top_gear_s, "near_ceiling_s":near_ceiling_s,
                                                "ceiling_kph":sixth_ceiling_mps*3.6});
                }
                return Ok(result);
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fixtures: BTreeMap<String, RunRaceRequest> = serde_json::from_slice(&std::fs::read(
        std::env::args().nth(1).ok_or("expected fixtures file")?,
    )?)?;
    let snapshot = RacingCatalogSnapshot::embedded_five_era_candidate()?;
    let mut cache = BTreeMap::new();
    for line in std::io::stdin().lines() {
        let line = line?;
        let case: Case = serde_json::from_str(&line)?;
        let actor = case.actor.as_deref().unwrap_or("player");
        if case.torque_scale.is_some() && fixtures.get(&case.key).map(|r| r.input.era) != Some(4) {
            return Err("engine map study requires era IV".into());
        }
        if case.efficiency && !case.candidate {
            return Err("efficiency preview requires a mixed grid".into());
        }
        if case.iv_trial.is_some()
            && (fixtures.get(&case.key).map(|r| r.input.era) != Some(4)
                || !case.efficiency
                || case.architecture.is_none()
                || case.chassis.is_some()
                || case.grip.is_some()
                || case.push
                || case.ice_kw.is_some()
                || case.radiator_scale.is_some()
                || case.efficiency_scale.is_some())
        {
            return Err("trial requires the unmodified era IV works class".into());
        }
        let swap = matches!(
            case.iv_trial,
            Some(IvTrial::SharedPlan | IvTrial::CarbonPlan)
        );
        if case.rival_allocation
            && (case.iv_trial != Some(IvTrial::CarbonPlan)
                || actor == "player"
                || !matches!(case.cooling_trial, Some(CoolingTrial::Compact)))
        {
            return Err("allocation trials require a rival on the compact carbon grid".into());
        }
        if case.rival_wing.is_some()
            && (!case.rival_allocation || case.final_drive != Some(works_v1::FinalDrive::Season))
        {
            return Err(
                "wing trial requires a rival with the current allocation and final drive".into(),
            );
        }
        let swap = swap.then_some((
            actor.to_owned(),
            case.iv_trial == Some(IvTrial::CarbonPlan),
            case.rival_allocation,
            case.rival_wing,
        ));
        let key = (case.key.clone(), case.candidate, case.efficiency, swap);
        if !cache.contains_key(&key) {
            let raw = fixtures.get(&case.key).ok_or("unknown fixture")?.clone();
            let cars = if let Some((actor, carbon_plan, reallocate, wing)) = &key.3 {
                trial_grid(raw, &snapshot, actor, *carbon_plan, *reallocate, *wing)?
            } else if case.efficiency {
                #[cfg(feature = "local-hybrid-v7")]
                {
                    qualified_career::preview_efficiency(raw, &snapshot)?
                }
                #[cfg(not(feature = "local-hybrid-v7"))]
                return Err("build with local-hybrid-v7 for efficiency preview".into());
            } else if case.candidate {
                qualified_career::preview_mixed_grid(raw, &snapshot)?
            } else {
                let req = qualified_career::prepare_request(raw, &snapshot)?;
                qualified_career::resolve_cars(&req, &snapshot)?
            };
            cache.clear();
            cache.insert(key.clone(), cars);
        }
        let mut car = cache[&key].get(actor).ok_or("unknown competitor")?.clone();
        if let Some(chassis) = &case.chassis {
            #[cfg(feature = "local-hybrid-v8")]
            {
                let raw = &fixtures[&case.key];
                if raw.input.era != 5 || !case.efficiency || case.architecture.is_some() {
                    return Err("chassis study requires an era V efficiency baseline".into());
                }
                let modern = qualified_career::preview_modern_grid(raw.clone(), &snapshot)?
                    .remove(actor)
                    .ok_or("missing modern entrant")?;
                let changed = &modern.input.vehicle.chassis;
                let old = &mut car.input.vehicle;
                match chassis {
                    Chassis::Modern => car = modern,
                    Chassis::MassOnly => old.chassis.mass_empty = changed.mass_empty,
                    Chassis::GripOnly => old.chassis.mu0 = changed.mu0,
                    Chassis::RollingOnly => old.chassis.c_rr = changed.c_rr,
                    Chassis::WheelsOnly => {
                        // Preserve the driver's target top speed when the rolling radius changes.
                        old.chassis.r_wheel = changed.r_wheel;
                        old.engine.gear_ratios = modern.input.vehicle.engine.gear_ratios;
                    }
                }
            }
            #[cfg(not(feature = "local-hybrid-v8"))]
            return Err(format!("build with local-hybrid-v8 for {chassis:?}").into());
        }
        if case.final_drive.is_some()
            && (case.architecture.is_none()
                || !matches!(
                    case.iv_trial,
                    Some(IvTrial::MidpointMass | IvTrial::CarbonPlan)
                ))
        {
            return Err("final drive study requires a carbon works car".into());
        }
        if let Some(architecture) = case.architecture {
            if case.push {
                return Err("architecture sweep requires a non-hybrid entrant".into());
            }
            architecture.fit_with_drive(
                &fixtures[&case.key],
                actor,
                &mut car,
                case.final_drive.unwrap_or_default(),
            )?;
        }
        if let Some(trial) = case.cooling_trial {
            if !matches!(
                case.iv_trial,
                Some(IvTrial::MidpointMass | IvTrial::CarbonPlan)
            ) {
                return Err("cooling study requires the Era IV carbon grid".into());
            }
            let points = fixtures[&case.key]
                .input
                .race
                .competitors
                .iter()
                .find(|c| c.id == actor)
                .ok_or("unknown cooling entrant")?
                .tuning
                .cooling_points;
            trial.fit(&mut car, points)?;
        }
        let mut result = execute(car, &case).unwrap_or_else(|e| json!({"error":e}));
        if let Some(wing) = case.rival_wing {
            let input = &fixtures[&case.key].input.race;
            let stock = input
                .competitors
                .iter()
                .find(|c| c.id == actor)
                .ok_or("missing wing target")?
                .tuning
                .downforce_slider;
            result["downforce_slider"] = json!(wing.setting(&input.track_id, stock)?);
        }
        println!(
            "{}",
            json!({"case":serde_json::from_str::<serde_json::Value>(&line)?,"result":result,
                "study":case.architecture.map(|a| a.id())})
        );
    }
    Ok(())
}

#[path = "support/diagnostics.rs"]
mod diagnostics;

#[cfg(test)]
mod tests {
    use super::*;
    use pitgun_racing_contract::TuningSpec;

    #[test]
    fn allocation_experiment_accepts_only_an_exact_point_transfer() {
        let stock = TuningSpec {
            aero_points: 11.,
            chassis_points: 15.,
            engine_points: 18.,
            cooling_points: 15.,
            downforce_slider: 0.3,
            gear_ratio_slider: 0.6,
        };
        let candidate = TuningSpec {
            aero_points: 16.,
            chassis_points: 20.,
            cooling_points: 5.,
            ..stock
        };
        let mut applied = stock.clone();
        transfer(&mut applied, &candidate, 59.).unwrap();
        assert_eq!(applied, candidate);
        for rejected in [
            TuningSpec {
                cooling_points: 4.,
                ..candidate
            },
            TuningSpec {
                aero_points: 15.,
                chassis_points: 21.,
                ..candidate
            },
            TuningSpec {
                engine_points: 18.5,
                cooling_points: 4.5,
                ..candidate
            },
            TuningSpec {
                engine_points: f64::NAN,
                ..candidate
            },
            TuningSpec {
                downforce_slider: 0.4,
                ..candidate
            },
            TuningSpec {
                gear_ratio_slider: 0.5,
                ..candidate
            },
        ] {
            let mut applied = stock.clone();
            assert!(transfer(&mut applied, &rejected, 59.).is_err());
            assert_eq!(applied, stock);
        }
    }

    #[test]
    fn radiator_control_is_independent_of_installed_points() {
        let held = CoolingTrial::FixedRadiator { points: 3 };
        assert_eq!(held.size(3.).unwrap(), 1.125);
        assert_eq!(held.size(10.).unwrap(), 1.125);
        assert!(CoolingTrial::FixedRadiator { points: 21 }.size(3.).is_err());
    }

    #[test]
    fn compact_curve_rewards_every_point_and_rejects_bad_inputs() {
        let trial = CoolingTrial::Compact;
        for points in 0..20 {
            let k = f64::from(points);
            assert!(trial.size(k).unwrap() > 0.);
            assert!(trial.size(k + 1.).unwrap() > trial.size(k).unwrap());
        }
        for k in [f64::NAN, -1., 1.5, 21.] {
            assert!(trial.size(k).is_err());
        }
        assert!(
            serde_json::from_str::<CoolingTrial>(
                r#"{"test":"fixed-radiator","points":2,"drag":0.0}"#
            )
            .is_err()
        );
    }
}
