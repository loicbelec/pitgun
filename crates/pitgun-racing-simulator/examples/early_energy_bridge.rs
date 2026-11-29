//! Cross-check local early-energy runtime inputs against retained complete GP evidence.
use pitgun_contract::canonical_json_digest;
use pitgun_racing_simulator::{RacingCatalogSnapshot, RunRaceRequest, qualified_career};
use serde_json::{Value, json};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let proof: Value = serde_json::from_slice(&std::fs::read(
        args.get(1)
            .ok_or("usage: early_energy_bridge PROOF [races]")?,
    )?)?;
    let catalog = RacingCatalogSnapshot::embedded_early_energy()?;
    let mut vectors = Vec::new();
    let mut checked = 0;
    for vector in proof["vectors"].as_array().ok_or("missing vectors")? {
        let wire: RunRaceRequest = serde_json::from_value(vector["request"].clone())?;
        let wire = qualified_career::prepare_request(wire, &catalog)?;
        let inputs = qualified_career::resolve_inputs(&wire, &catalog)?;
        for (id, expected) in vector["expected"].as_object().ok_or("missing expected")? {
            let actual =
                canonical_json_digest(inputs.get(id).ok_or("missing competitor")?)?.to_string();
            if actual
                != expected["physical_input_digest"]
                    .as_str()
                    .ok_or("missing expected input")?
            {
                return Err(format!(
                    "physical input mismatch: {}/{id}: {actual} != {}",
                    vector["id"], expected["physical_input_digest"]
                )
                .into());
            }
            checked += 1;
        }
        let mut out = vector.clone();
        out["request"] = serde_json::to_value(&wire)?;
        if args.get(2).is_some_and(|x| x == "races") && vector["full_race_qa"] == true {
            let result = qualified_career::run(wire, &catalog)?;
            out["native_result"] = serde_json::to_value(result)?;
        }
        vectors.push(out);
    }
    println!(
        "{}",
        serde_json::to_string(
            &json!({"schema":"pitgun.early-energy-runtime-bridge/v1","model":qualified_career::early_energy_model_identity(),"profile":qualified_career::early_energy_profile_identity(),"checked_inputs":checked,"vectors":vectors})
        )?
    );
    Ok(())
}
