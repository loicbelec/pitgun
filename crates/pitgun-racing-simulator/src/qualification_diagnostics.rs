//! Read-only local qualification, never an Authority/Verifier admission route.
//! Runs a resolved car through the ordinary solver and retains bounded lap diagnostics.
use pitgun_contract::canonical_json_digest;
use pitgun_racing_solver::{
    ResolvedSimulationRequestV3, ResolvedSimulationSessionV3, ResolvedSimulationStepV3,
    lap_boundary::{BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualificationCar {
    pub input: ResolvedSimulationRequestV3,
    #[serde(default)]
    pub hybrid: Option<crate::hybrid_hardware::RacingHybridHardwareReceiptV1>,
    #[serde(default)]
    pub trace_lap: Option<u16>,
}

pub fn diagnose(car: QualificationCar) -> Result<Value, String> {
    let input_digest = canonical_json_digest(&json!({"input":car.input,"hybrid":car.hybrid}))
        .map_err(|e| e.to_string())?;
    let request = BoundaryDiagnosticRequestV1 {
        schema_version: BoundaryDiagnosticVersionV1::V1,
        forecast: BoundaryForecastV1::ReachableWearV1,
        recompute_invariant: false,
        input: car.input,
    };
    let mut session = if let Some(h) = car.hybrid {
        ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(request, false, h.energy)?
    } else {
        ResolvedSimulationSessionV3::new_boundary_diagnostic(request, false)?
    };
    let mut laps = Vec::new();
    let mut trace = None;
    let outcome = loop {
        match session.advance() {
            Ok(ResolvedSimulationStepV3::Lap(lap)) => {
                let s = &lap.solution;
                if car.trace_lap == Some(lap.lap_index) {
                    trace = Some(serde_json::to_value(s).map_err(|e| e.to_string())?);
                }
                laps.push(json!({"lap":lap.lap_index,"time_s":lap.lap_time_s,
                    "elapsed_s":lap.cumulative_time_s,"state":lap.state_after_lap,
                    "service_completed":lap.pit_stop_completed,
                    "surface_start_c":s.tire_temp.first(),"surface_end_c":s.tire_temp.last(),
                    "surface_max_c":s.tire_temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),
                    "carcass_max_c":s.tire_carcass_temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),
                    "engine_max_c":s.temp.iter().copied().fold(f64::NEG_INFINITY,f64::max),
                    "thermal":lap.thermal_v2,"energy":lap.longitudinal_energy_v1,
                    "solution_digest":canonical_json_digest(s).map_err(|e|e.to_string())?}));
            }
            Ok(ResolvedSimulationStepV3::Complete(result)) => {
                break json!({"ok":true,"time_s":result.total_time_s,"final_state":result.final_state,
                    "result_digest":canonical_json_digest(&result).map_err(|e|e.to_string())?});
            }
            Err(error) => break json!({"ok":false,"error":error}),
        }
    };
    Ok(
        json!({"schema":"pitgun.racing-local-qualification/v1","input_digest":input_digest,
        "laps":laps,"outcome":outcome,"trace":trace,"public_admission":false}),
    )
}

/// Local WASM diagnostic uses the same resolved JSON and code path as the CLI.
/// No service exposes this function and no result is a signed race claim.
#[cfg_attr(feature = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
pub fn diagnose_resolved_racing_car_json(input_json: String) -> String {
    let result = serde_json::from_str(&input_json)
        .map_err(|e| e.to_string())
        .and_then(diagnose);
    serde_json::to_string(&result.unwrap_or_else(|error| json!({"error":error}))).unwrap()
}

/// Resolve and execute without serializing intermediate floating-point state.
#[cfg_attr(feature = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
pub fn diagnose_qualified_racing_car_json(
    request_json: String,
    catalog_json: String,
    actor: String,
) -> String {
    let result = (|| -> Result<Value, String> {
        let catalog = crate::RacingCatalogSnapshot::from_bundle_json(&catalog_json)
            .map_err(|e| e.to_string())?;
        let request = crate::qualified_career::prepare_request(
            crate::parse_run_race_request(&request_json)?,
            &catalog,
        )?;
        let mut cars = crate::qualified_career::resolve_cars(&request, &catalog)?;
        let car = cars.remove(&actor).ok_or("Unknown diagnostic actor")?;
        diagnose(QualificationCar {
            input: car.input,
            hybrid: car.hybrid,
            trace_lap: None,
        })
    })();
    serde_json::to_string(&result.unwrap_or_else(|error| json!({"error":error}))).unwrap()
}
