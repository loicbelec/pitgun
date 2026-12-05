//! Resolve trusted retained requests; optional fuel override is counterfactual research only.
use pitgun_racing_simulator::{
    RacingCatalogSnapshot, RunRaceRequest,
    qualification_diagnostics::{QualificationCar, diagnose},
    qualified_career,
};
use serde_json::json;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let request: RunRaceRequest = serde_json::from_slice(&std::fs::read(
        args.get(1).ok_or("REQUEST ACTOR [FUEL_KG] [TRACE_LAP]")?,
    )?)?;
    let actor = args.get(2).map(String::as_str).unwrap_or("player");
    let catalog = RacingCatalogSnapshot::embedded_hybrid_era()?;
    let prepared = qualified_career::prepare_request(request, &catalog)?;
    let mut cars = qualified_career::resolve_cars(&prepared, &catalog)?;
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
        json!({"actor":actor,"prepared_request":prepared,"counterfactual_fuel_kg":fuel_override,
        "resolved":resolved,"diagnostic":diagnostic,"public_admission":false})
    );
    Ok(())
}
