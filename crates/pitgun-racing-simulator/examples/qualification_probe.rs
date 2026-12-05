//! Resolve trusted retained requests; optional fuel override is counterfactual research only.
use pitgun_racing_simulator::{
    RacingCatalogSnapshot, RunRaceRequest,
    qualification_diagnostics::{QualificationCar, diagnose},
    qualified_career,
};
use serde_json::json;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--resolved") {
        let input = std::fs::read_to_string(args.get(2).ok_or("--resolved FILE")?)?;
        println!(
            "{}",
            pitgun_racing_simulator::qualification_diagnostics::diagnose_resolved_racing_car_json(
                input
            )
        );
        return Ok(());
    }
    let request: RunRaceRequest = serde_json::from_slice(&std::fs::read(
        args.get(1).ok_or("REQUEST ACTOR [FUEL_KG] [TRACE_LAP]")?,
    )?)?;
    let actor = args.get(2).map(String::as_str).unwrap_or("player");
    let candidate =
        std::env::var("PITGUN_QUALIFICATION_CATALOG_VERSION").unwrap_or_else(|_| "1.10.6".into());
    let catalog = match candidate.as_str() {
        "1.10.6" => RacingCatalogSnapshot::embedded_hybrid_era()?,
        "1.10.7" => RacingCatalogSnapshot::embedded_five_era_candidate()?,
        _ => return Err("Unsupported qualification catalog".into()),
    };
    let prepared = qualified_career::prepare_request(request, &catalog)?;
    let mut cars = qualified_career::resolve_cars(&prepared, &catalog)?;
    if actor == "field" {
        let physical_inputs = cars
            .iter()
            .map(|(id, car)| {
                (
                    id.clone(),
                    pitgun_contract::canonical_json_digest(car).unwrap(),
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        let result = qualified_career::run(prepared.clone(), &catalog)?;
        println!(
            "{}",
            json!({"request":prepared,"physical_inputs":physical_inputs,"result":result,"public_admission":false})
        );
        return Ok(());
    }
    let mut car = cars.remove(actor).ok_or("Unknown actor")?;
    let fuel_override = args
        .get(3)
        .filter(|s| s.as_str() != "-")
        .map(|s| s.parse::<f64>())
        .transpose()?;
    if let Some(fuel) = fuel_override {
        if !fuel.is_finite() || !(1.0..=200.0).contains(&fuel) {
            return Err("Invalid study fuel".into());
        }
        car.input.state.fuel_mass = fuel;
    }
    let trace_lap = args.get(4).map(|s| s.parse::<u16>()).transpose()?;
    let resolved = json!({"input":car.input,"hybrid":car.hybrid,"trace_lap":trace_lap});
    if std::env::var_os("PITGUN_QUALIFICATION_RESOLVE_ONLY").is_some() {
        println!("{}", resolved);
        return Ok(());
    }
    let diagnostic = diagnose(QualificationCar {
        input: car.input,
        hybrid: car.hybrid,
        trace_lap,
    })?;
    println!(
        "{}",
        json!({"catalog_version":candidate,"model":qualified_career::model_identity_for(&catalog)?,"actor":actor,"prepared_request":prepared,"counterfactual_fuel_kg":fuel_override,
        "resolved":resolved,"diagnostic":diagnostic,"public_admission":false})
    );
    Ok(())
}
