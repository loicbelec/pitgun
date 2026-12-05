use pitgun_contract::canonical_json_digest;
use pitgun_racing_simulator::{RacingCatalogSnapshot, RunRaceRequest, qualified_career};
use pitgun_racing_solver::{
    ResolvedSimulationSessionV3, ResolvedSimulationStepV3, hybrid_energy::*, lap_boundary::*,
};
use serde_json::{Value, json};
fn request(stage: &str, short: bool) -> RunRaceRequest {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../experiments/era5_hybrid_v1/results/career-fixtures-v1.json"
    ))
    .unwrap();
    let f = corpus["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == format!("craft_engineering:era5-{stage}"))
        .unwrap();
    let mut r = f["preparedRequests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["circuitId"] == "MONZA")
        .unwrap()["request"]
        .clone();
    if short {
        r["input"]["laps"] = json!(3);
        r["input"]["pit_strategy"] = Value::Null;
        let player = r["input"]["competitors"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c["id"] == "player")
            .unwrap();
        player["stint_strategy"] = json!({"stints":[{"tire_id":"hard","laps":1},{"tire_id":"medium","laps":2}],"pit_laps":[1]});
    }
    serde_json::from_value(r).unwrap()
}
#[test]
fn actual_ownership_selects_electrical_hardware_not_the_era_or_bench() {
    let c = RacingCatalogSnapshot::embedded_hybrid_era().unwrap();
    assert!(!qualified_career::is_service_model(
        &qualified_career::model_identity_for(&c).unwrap()
    ));
    let entry = qualified_career::prepare_request(request("entry", true), &c).unwrap();
    let cars = qualified_career::resolve_cars(&entry, &c).unwrap();
    assert!(cars["player"].hybrid.is_none());
    assert!(cars.values().all(|c| c.input.state.fuel_mass == 170.));
    assert_eq!(cars.values().filter(|c| c.hybrid.is_some()).count(), 9);
    let mut denied = entry;
    denied.input.hybrid_deployment_mode_v1 = Some(HybridDeploymentModeV1::Attack);
    assert!(
        qualified_career::resolve_cars(&denied, &c)
            .unwrap_err()
            .contains("installed works")
    );
    let works = qualified_career::prepare_request(request("developed", true), &c).unwrap();
    let cars = qualified_career::resolve_cars(&works, &c).unwrap();
    assert_eq!(cars.values().filter(|c| c.hybrid.is_some()).count(), 10);
    assert_eq!(
        cars["player"].hybrid.as_ref().unwrap().installed_engine_id,
        "v6t_hybrid"
    );
}
#[test]
fn deployment_is_bounded_input_not_new_hardware_or_unrecorded_energy() {
    let c = RacingCatalogSnapshot::embedded_hybrid_era().unwrap();
    let mut r = qualified_career::prepare_request(request("developed", true), &c).unwrap();
    let mut digests = vec![];
    for mode in [
        HybridDeploymentModeV1::Conserve,
        HybridDeploymentModeV1::Balanced,
        HybridDeploymentModeV1::Attack,
    ] {
        r.input.hybrid_deployment_mode_v1 = Some(mode);
        let cars = qualified_career::resolve_cars(&r, &c).unwrap();
        let h = cars["player"].hybrid.as_ref().unwrap();
        assert_eq!(h.energy.deployment_mode_v1, Some(mode));
        assert_eq!(h.energy.parameters.max_deploy_shaft_power_w, 300000.);
        assert_eq!(h.energy.initial_state.stored_energy_j, 2e6);
        assert_eq!(cars["player"].input.state.fuel_mass, 100.);
        digests.push(canonical_json_digest(&r.input).unwrap());
    }
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);
}
fn drive(mode: HybridDeploymentModeV1) -> (Value, Vec<HybridEnergyAccountingV1>) {
    let c = RacingCatalogSnapshot::embedded_hybrid_era().unwrap();
    let mut r = qualified_career::prepare_request(request("developed", true), &c).unwrap();
    r.input.hybrid_deployment_mode_v1 = Some(mode);
    let mut car = qualified_career::resolve_cars(&r, &c)
        .unwrap()
        .remove("player")
        .unwrap();
    let h = car.hybrid.take().unwrap();
    let mut solver = ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(
        BoundaryDiagnosticRequestV1 {
            schema_version: BoundaryDiagnosticVersionV1::V1,
            forecast: BoundaryForecastV1::ReachableWearV1,
            recompute_invariant: false,
            input: car.input,
        },
        false,
        h.energy,
    )
    .unwrap();
    let mut laps = vec![];
    loop {
        match solver.advance().unwrap() {
            ResolvedSimulationStepV3::Lap(l) => {
                laps.push(l.longitudinal_energy_v1.unwrap().hybrid_energy_v1.unwrap())
            }
            ResolvedSimulationStepV3::Complete(r) => {
                return (
                    json!({"result":canonical_json_digest(&r).unwrap(),"time":r.total_time_s,"fuel":r.final_state.fuel_mass}),
                    laps,
                );
            }
        }
    }
}
#[test]
fn battery_carries_through_paid_service_and_laps_and_replays_exactly() {
    let (a, laps) = drive(HybridDeploymentModeV1::Attack);
    let (b, repeated) = drive(HybridDeploymentModeV1::Attack);
    assert_eq!(a, b);
    assert_eq!(laps, repeated);
    assert_eq!(laps.len(), 3);
    assert_eq!(laps[0].initial_state.stored_energy_j, 2e6);
    for pair in laps.windows(2) {
        assert_eq!(
            pair[0].final_state.stored_energy_j,
            pair[1].initial_state.stored_energy_j
        );
        assert_eq!(pair[1].initial_state.charged_store_energy_this_lap_j, 0.);
        assert_eq!(pair[1].initial_state.discharged_store_energy_this_lap_j, 0.);
    }
    for l in &laps {
        assert!(l.ledger.balance_residual_j().abs() < 0.001);
        assert!((0.2e6 - 1e-6..=4e6).contains(&l.final_state.stored_energy_j));
        assert!(l.ledger.maximum_deploy_shaft_power_w <= 300000. + 1e-6);
        assert!(l.ledger.deployed_shaft_j > 0.);
    }
    let (_, held) = drive(HybridDeploymentModeV1::Conserve);
    assert!(held.iter().all(|l| l.ledger.deployed_shaft_j == 0.));
    assert!(held.last().unwrap().final_state.stored_energy_j >= 2e6);
}

#[test]
fn earlier_physical_inputs_remain_exact_and_energy_commands_fail_closed() {
    let previous = RacingCatalogSnapshot::embedded_four_era().unwrap();
    let next = RacingCatalogSnapshot::embedded_hybrid_era().unwrap();
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../experiments/era34_playable_v1/results/career-fixtures-v1.json"
    ))
    .unwrap();
    for era in [3, 4] {
        let f = corpus["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == format!("craft_engineering:era{era}-developed"))
            .unwrap();
        for r in f["preparedRequests"].as_array().unwrap().iter().take(2) {
            let raw: RunRaceRequest = serde_json::from_value(r["request"].clone()).unwrap();
            let a = qualified_career::prepare_request(raw.clone(), &previous).unwrap();
            let b = qualified_career::prepare_request(raw, &next).unwrap();
            assert_eq!(
                canonical_json_digest(&a.input).unwrap(),
                canonical_json_digest(&b.input).unwrap()
            );
            assert_eq!(
                canonical_json_digest(&qualified_career::resolve_inputs(&a, &previous).unwrap())
                    .unwrap(),
                canonical_json_digest(&qualified_career::resolve_inputs(&b, &next).unwrap())
                    .unwrap()
            );
            assert!(
                qualified_career::resolve_cars(&b, &next)
                    .unwrap()
                    .values()
                    .all(|c| c.hybrid.is_none())
            );
            let mut invalid = a;
            invalid.input.hybrid_deployment_mode_v1 = Some(HybridDeploymentModeV1::Attack);
            assert!(qualified_career::resolve_cars(&invalid, &previous).is_err());
        }
    }
}

#[test]
fn ordinary_incremental_host_retains_final_electrical_accounting_for_all_cars() {
    let catalog = RacingCatalogSnapshot::embedded_hybrid_era().unwrap();
    let request = qualified_career::prepare_request(request("developed", true), &catalog).unwrap();
    let result = qualified_career::run(request, &catalog).unwrap();
    assert_eq!(result.standings.len(), 10);
    assert_eq!(result.competitor_hybrid_energy_v1.len(), 10);
    for accounting in result.competitor_hybrid_energy_v1.values() {
        assert!(accounting.ledger.deployed_shaft_j > 0.);
        assert!(accounting.ledger.charged_store_energy_j > 0.);
        assert!(accounting.ledger.balance_residual_j().abs() < 1e-3);
        assert_eq!(accounting.initial_state.stored_energy_j, 2e6);
    }
}
