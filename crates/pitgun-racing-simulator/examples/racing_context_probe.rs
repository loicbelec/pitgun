//! Consumes an explicitly prepared local input; no signing, provider or network.
//! Native acceptance for the candidate, not an Authority/Verifier service verdict.
use pitgun_contract::{IncrementalExecutionStreamEventV1, canonical_json_digest};
use pitgun_racing_contract::RacingDriverInstructionTimelineV1;
use pitgun_racing_simulator::{control_prototype::*, *};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    request_json: String,
    catalog_bundle_json: String,
    timeline_json: String,
    config_json: String,
}

fn main() -> Result<(), String> {
    let file = std::env::args()
        .nth(1)
        .ok_or("Pass an explicitly prepared local input JSON file")?;
    let input: Input = serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    // Fixed local fixture identity, never an Authority-issued execution claim.
    let execution_id = "019b0000-0000-7000-8000-000000000001"
        .parse()
        .map_err(|e: pitgun_contract::RunContractError| e.to_string())?;
    let request: RunRaceRequest =
        serde_json::from_str(&input.request_json).map_err(|e| e.to_string())?;
    let catalog = RacingCatalogSnapshot::from_bundle_json(&input.catalog_bundle_json)
        .map_err(|e| e.to_string())?;
    let timeline: RacingDriverInstructionTimelineV1 =
        serde_json::from_str(&input.timeline_json).map_err(|e| e.to_string())?;
    let config: LocalControlConfig =
        serde_json::from_str(&input.config_json).map_err(|e| e.to_string())?;
    let mut session = LocalControlledRacingSession::start(
        request.clone(),
        &catalog,
        timeline.clone(),
        config.clone(),
    )?;
    let mut contexts = vec![];
    let mut boundaries = vec![];
    let mut observations = vec![];
    let mut consultation_observations = vec![];
    let output;
    loop {
        let next = session.advance()?;
        if let Some(context) = session.latest_controller_context()?
            && contexts.last().is_none_or(|old: &ControllerContext| {
                old.measurement.lap != context.measurement.lap
            })
        {
            observations.push(
                session
                    .latest_simulation_observation(execution_id)?
                    .ok_or("missing shared observation")?,
            );
            contexts.push(context);
        }
        match next {
            ControlStep::AwaitingDecision(observation) => {
                consultation_observations.push(observation.simulation_observation(execution_id)?);
                boundaries.push((*observation).clone());
                session.propose(Proposal::for_observation(
                    &observation,
                    format!("context-{}", observation.decision_sequence),
                    ProposalSource::ReferenceController,
                    Action::KeepPlan,
                )?)?;
            }
            ControlStep::Batch(batch) => {
                if let Some(IncrementalExecutionStreamEventV1::Complete(result)) = batch
                    .records()
                    .iter()
                    .map(|r| r.event())
                    .find(|e| matches!(e, IncrementalExecutionStreamEventV1::Complete(_)))
                {
                    output = result.clone();
                    break;
                }
            }
        }
    }
    let applied = session
        .journal()
        .iter()
        .filter_map(|entry| {
            if let JournalEntry::Applied(applied) = entry {
                Some(applied.clone())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let replayed = replay(request, &catalog, timeline, config, &applied)?;
    let digest = canonical_json_digest(&output).map_err(|e| e.to_string())?;
    if canonical_json_digest(&replayed).map_err(|e| e.to_string())? != digest {
        return Err("local native replay differs".into());
    }
    let evidence =
        evidence::RacingRunEvidenceV1::from_race_output(&output).map_err(|e| e.to_string())?;
    let native_evidence =
        json!({"output":evidence.output,"telemetry_summary":evidence.telemetry_summary});
    println!(
        "{}",
        json!({"scope":"Local candidate, no service authorization or provider calls","contexts":contexts,"boundaries":boundaries,"observations":observations,"consultation_observations":consultation_observations,"native_full_result_digest":digest,"native_evidence":native_evidence,"native_replay_matches":true,"applied":applied})
    );
    Ok(())
}
