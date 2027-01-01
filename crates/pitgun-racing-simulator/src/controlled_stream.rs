//! Experimental local-only handle transport. Separate from signed driver-mode
//! execution. An explicit signed sidecar produces service evidence; omission
//! preserves legacy local handles and their underlying simulation identity.

use super::*;
use crate::control_prototype::energy::{EnergyGate, EnergyOrder};
use crate::control_prototype::{
    ControlStep, LocalControlConfig, LocalControlledRacingSession, Proposal,
};

const MAX_SESSIONS: usize = 4;
const MAX_SUBMISSIONS: usize = 256;

// Up to 126 decisions for a 128-lap GP, with room for one retry per
// decision in the existing submission budget. Keep the prior ceiling for
// signed sessions and arbitrary schedules.
fn within_window_budget(laps: u16, windows: &[u16], signed: bool) -> bool {
    windows.len() <= 64
        || (!signed && (67..=128).contains(&laps) && windows.iter().copied().eq(1..laps - 1))
}
mod terminal_transport;
// The request includes the full-resolution circuit profile; 256 KiB excluded
// legitimate tracks such as Silverstone. Keep a bounded, explicit transport cap.
pub(crate) const MAX_CONTROL_REQUEST_BYTES: usize = 1024 * 1024;

struct Session {
    engine: LocalControlledRacingSession,
    energy_orders: Vec<EnergyOrder>,
    output: Option<RaceOutput>,
    replay_evidence: Option<evidence::RacingRunEvidenceV1>,
    transport: Option<OutputTransport>,
    submissions: usize,
    signed_service: Option<(
        service_control::RacingServiceAuthorizationResponseV1,
        RacingCatalogSnapshot,
    )>,
    terminal: Option<terminal_transport::TerminalDelivery>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputTransport {
    Presentation,
    Replay,
    Chunked,
}

/// Local opt-in before pulling the first batch. Does not modify signed input.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn enable_experimental_controlled_racing_report_json(handle: u32) -> String {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let Some(session) = sessions.get_mut(&handle) else {
            return json_error("unknown control handle");
        };
        match session.engine.enable_race_report() {
            Ok(()) => "true".into(),
            Err(message) => json_error(message),
        }
    })
}

/// Read the final summary before consuming the handle. The trusted host
/// supplies the reveal horizon and owns any subsequent disclosure to a model.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn read_experimental_controlled_racing_report_json(handle: u32, revealed_laps: u16) -> String {
    SESSIONS.with(|sessions| {
        let sessions = sessions.borrow();
        let Some(session) = sessions.get(&handle) else {
            return json_error("unknown control handle");
        };
        match session.engine.final_race_report(revealed_laps) {
            Ok(Some(report)) => report.to_bounded_json().unwrap_or_else(json_error),
            Ok(None) => "null".into(),
            Err(message) => json_error(message),
        }
    })
}

/// Candidate-only read API. Reading does not advance the engine, open an action
/// window or expose the precomputed service prefix. Old runtime bytes lack this
/// capability; callers must not assume it exists from a bridge version alone.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn read_experimental_controlled_racing_context_json(handle: u32) -> String {
    SESSIONS.with(|sessions| {
        let sessions = sessions.borrow();
        let Some(session) = sessions.get(&handle) else { return json_error("unknown control handle"); };
        match session.engine.latest_controller_context() {
            Ok(context) => {
                let digest = match context.as_ref().map(|c| c.digest()).transpose() {
                    Ok(digest) => digest, Err(error) => return json_error(&error),
                };
                serde_json::json!({"schema_version":"pitgun.racing-context-read/v1", "handle":handle,
                    "context":context,"context_digest":digest}).to_string()
            }
            Err(error) => json_error(&error),
        }
    })
}

/// Experimental shared envelope for a passive read. The supplied UUID is a host
/// binding, not a new authorization. Returns null before the first committed lap.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn read_experimental_controlled_racing_observation_json(
    handle: u32,
    execution_id: String,
) -> String {
    let execution_id = match execution_id.parse::<pitgun_contract::ExecutionId>() {
        Ok(id) => id,
        Err(e) => return json_error(&e.to_string()),
    };
    SESSIONS.with(|sessions| {
        let sessions = sessions.borrow();
        let Some(session) = sessions.get(&handle) else {
            return json_error("unknown control handle");
        };
        match session.engine.latest_simulation_observation(execution_id) {
            Ok(observation) => match observation.as_ref().map(|o| o.digest()).transpose() {
                Ok(digest) => {
                    serde_json::json!({"observation":observation,"observation_digest":digest})
                        .to_string()
                }
                Err(e) => json_error(&e.to_string()),
            },
            Err(e) => json_error(&e),
        }
    })
}

/// Read the already pending native consultation. No pull, input deserialization,
/// controller permission or future prefix is introduced by this view.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn read_experimental_controlled_racing_consultation_json(
    handle: u32,
    execution_id: String,
) -> String {
    let execution_id = match execution_id.parse::<pitgun_contract::ExecutionId>() {
        Ok(id) => id,
        Err(e) => return json_error(&e.to_string()),
    };
    SESSIONS.with(|sessions| {
        let sessions = sessions.borrow();
        let Some(session) = sessions.get(&handle) else {
            return json_error("unknown control handle");
        };
        match session.engine.pending_simulation_observation(execution_id) {
            Ok(observation) => match observation.as_ref().map(|o| o.digest()).transpose() {
                Ok(digest) => {
                    serde_json::json!({"observation":observation,"observation_digest":digest})
                        .to_string()
                }
                Err(e) => json_error(&e.to_string()),
            },
            Err(e) => json_error(&e),
        }
    })
}

/// Read-only view of the pending window. The host must keep the digest with
/// the answer. A second read checks freshness without moving the simulation.
fn strategy_window(
    handle: u32,
    answer: Option<(String, String)>,
) -> Result<serde_json::Value, String> {
    SESSIONS.with(|sessions| {
        let sessions=sessions.borrow();
        let session=sessions.get(&handle).ok_or("unknown control handle")?;
        if let Some((auth, _)) = &session.signed_service
            && auth.decision_envelope.control_policy != service_control::five_era_control_policy_identity()
            && auth.decision_envelope.control_policy != service_control::power_units_control_policy_identity() {
            return Err("Unsupported signed strategy policy".into());
        }
        let Some(observation)=session.engine.local_strategy_window()? else {
            return if answer.is_none(){Ok(serde_json::Value::Null)}else{Err("Closed strategy window".into())};
        };
        let digest=observation.digest().map_err(|e|e.to_string())?;
        let projection=crate::control_prototype::StrategyProjection::new(&observation)?;
        if let Some((expected,raw))=answer {
            if digest.to_string()!=expected {return Err("Stale strategy response".into());}
            let (output,action)=projection.resolve(&raw)?;
            return Ok(serde_json::json!({"output":output,"action":action,"observation_digest":digest}));
        }
        Ok(serde_json::json!({"observation":observation,"observation_digest":digest,"projection":projection}))
    })
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn read_experimental_controlled_racing_strategy_json(handle: u32) -> String {
    strategy_window(handle, None).map_or_else(|e| json_error(&e), |v| v.to_string())
}

/// Resolves keys only. Submission, deadlines, idempotency and replay remain
/// the responsibility of the existing native proposal path.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn resolve_experimental_controlled_racing_strategy_json(
    handle: u32,
    expected: String,
    raw: String,
) -> String {
    strategy_window(handle, Some((expected, raw)))
        .map_or_else(|e| json_error(&e), |v| v.to_string())
}

/// Serialize the borrowed native batch directly. A serde_json::Value would
/// materialize every telemetry scalar again before encoding the same JSON.
#[derive(Serialize)]
struct PresentationBatchResponse<'a, B> {
    schema_version: &'static str,
    handle: u32,
    kind: &'static str,
    complete: bool,
    batch: &'a B,
    #[serde(skip_serializing_if = "Option::is_none")]
    control_prefix: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    energy_gate_v5: Option<EnergyGate>,
}

struct PresentationJsonFormatter;

impl serde_json::ser::Formatter for PresentationJsonFormatter {
    fn write_f32<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f32,
    ) -> std::io::Result<()> {
        // Match serde_json::to_value's exact f32 -> f64 widening. Compact
        // f32 formatting would change JS-visible distances/sample values.
        self.write_f64(writer, f64::from(value))
    }
}

fn serialize_presentation<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut bytes = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes,
        PresentationJsonFormatter,
    ))?;
    // serde_json emits valid UTF-8 for every successful serialization.
    Ok(String::from_utf8(bytes).expect("JSON serializer emitted invalid UTF-8"))
}

thread_local! {
    static SESSIONS: RefCell<BTreeMap<u32, Session>> = const { RefCell::new(BTreeMap::new()) };
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

fn bounded<T: serde::de::DeserializeOwned>(raw: &str, limit: usize) -> Result<T, String> {
    if raw.len() > limit {
        return Err(format!("control JSON exceeds {limit} bytes"));
    }
    serde_json::from_str(raw).map_err(|e| e.to_string())
}

/// Pins an experimental fuel-contract session. No lap is calculated here.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn start_experimental_controlled_racing_session_json(
    request_json: String,
    catalog_bundle_json: String,
    timeline_json: String,
    config_json: String,
) -> String {
    let create = || -> Result<Session, String> {
        let request: RunRaceRequest = bounded(&request_json, MAX_CONTROL_REQUEST_BYTES)?;
        let mut config_value: serde_json::Value = bounded(&config_json, 16 * 1024)?;
        let service_metadata = config_value
            .as_object_mut()
            .ok_or("control config must be an object")?
            .remove("signed_service");
        if (crate::qualified_career::LOCAL_HYBRID_PREVIEW
            || cfg!(feature = "career-power-units-v1"))
            && !cfg!(feature = "signed-power-units-v1")
            && service_metadata.is_some()
        {
            return Err("local hybrid preview does not accept signed sessions".into());
        }
        let config: LocalControlConfig =
            serde_json::from_value(config_value).map_err(|e| e.to_string())?;
        let timeline: RacingDriverInstructionTimelineV1 = bounded(&timeline_json, 64 * 1024)?;
        if catalog_bundle_json.len() > 16 * 1024 * 1024 {
            return Err("control catalog exceeds 16 MiB".into());
        }
        if request.input.race.laps > 128
            || request.input.race.competitors.len() > 16
            || !within_window_budget(
                request.input.race.laps,
                &config.decision_laps,
                service_metadata.is_some(),
            )
            || config.allowed_tire_ids.len() > 16
            || !(1.0..=20.0).contains(&request.hz.unwrap_or(request.input.hz))
        {
            return Err("experimental control limits: 128 laps, 16 competitors, 64 windows or unsigned full actionable schedule, 16 tires, 1..20 Hz".into());
        }
        let snapshot = RacingCatalogSnapshot::from_bundle_json(&catalog_bundle_json)
            .map_err(|e| e.to_string())?;
        let signed_service = if let Some(mut metadata) = service_metadata {
            if metadata.as_object().map(|v| v.len()) != Some(3)
                || metadata.get("canonical_input").is_some()
            {
                return Err("invalid signed service sidecar".into());
            }
            metadata
                .as_object_mut()
                .ok_or("invalid signed service metadata")?
                .insert(
                    "canonical_input".into(),
                    serde_json::to_value(&request.input).map_err(|e| e.to_string())?,
                );
            let response: service_control::RacingServiceAuthorizationResponseV1 =
                serde_json::from_value(metadata).map_err(|e| e.to_string())?;
            let expected = service_control::validate_service_start(&response, &snapshot)?;
            // The browser artifact has a single release. Native tools also
            // verify retained sessions with their own catalog and policy.
            if cfg!(all(target_arch = "wasm32", feature = "signed-power-units-v1"))
                && !crate::qualified_career::is_power_units_model(
                    &response.signed.authorization.initial_contract.model,
                )
            {
                return Err("incompatible signed power unit runtime".into());
            }
            if canonical_json_digest(&config).map_err(|e| e.to_string())?
                != canonical_json_digest(&expected).map_err(|e| e.to_string())?
                || request.seed
                    != response
                        .signed
                        .authorization
                        .initial_contract
                        .random
                        .seed
                        .get()
                || request.era != Some(request.input.era)
                || request.hz != Some(request.input.hz)
                || !timeline.events.is_empty()
            {
                return Err("signed service request/config/timeline mismatch".into());
            }
            Some((response, snapshot.clone()))
        } else {
            None
        };
        let mut engine = LocalControlledRacingSession::start_with_runtime(
            request,
            &snapshot,
            timeline,
            config,
            if signed_service.is_some() {
                crate::qualified_career::CareerRuntime::for_catalog(&snapshot)
            } else {
                crate::qualified_career::CareerRuntime::client()
            },
        )?;
        if let Some((auth, _)) = &signed_service
            && (auth.decision_envelope.control_policy
                == service_control::five_era_control_policy_identity()
                || auth.decision_envelope.control_policy
                    == service_control::power_units_control_policy_identity())
        {
            engine.enable_service_advice();
        }
        Ok(Session {
            engine,
            energy_orders: Vec::new(),
            output: None,
            replay_evidence: None,
            transport: None,
            submissions: 0,
            signed_service,
            terminal: None,
        })
    };
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        if sessions.len() >= MAX_SESSIONS {
            return json_error("experimental control session limit reached");
        }
        let engine = match create() {
            Ok(engine) => engine,
            Err(error) => return json_error(&error),
        };
        NEXT.with(|next| {
            let mut handle = next.get().max(1);
            while sessions.contains_key(&handle) {
                handle = handle.wrapping_add(1).max(1);
            }
            sessions.insert(handle, engine);
            next.set(handle.wrapping_add(1).max(1));
            serde_json::json!({"schema_version":"pitgun.racing-control-start/v1", "handle":handle})
                .to_string()
        })
    })
}

/// A waiting result is stable: pulling it again does not advance the solver.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn pull_experimental_controlled_racing_session_json(handle: u32) -> String {
    pull_controlled_session(handle, OutputTransport::Presentation)
}

/// Opt-in presentation transport. Final canonical telemetry crosses the ABI in
/// bounded pages, without changing the underlying result or sampling grid.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn pull_experimental_controlled_racing_chunked_session_json(handle: u32) -> String {
    pull_controlled_session(handle, OutputTransport::Chunked)
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn read_experimental_controlled_racing_terminal_chunk_json(handle: u32, part: u32) -> String {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let Some(session) = sessions.get_mut(&handle) else {
            return json_error("unknown control handle");
        };
        match terminal_transport::read(session, handle, part as usize) {
            Ok(raw) => raw,
            Err(e) => json_error(&e),
        }
    })
}

/// Same engine/observations/proposal validation, without presentation batches
/// crossing the ABI. Experimental; does not replace a distributed artifact.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn pull_experimental_controlled_racing_replay_json(handle: u32) -> String {
    pull_controlled_session(handle, OutputTransport::Replay)
}

fn pull_controlled_session(handle: u32, transport: OutputTransport) -> String {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let Some(session) = sessions.get_mut(&handle) else { return json_error("unknown control handle"); };
        if session.transport.is_some_and(|chosen| chosen != transport) {
            return json_error("cannot mix presentation and replay transports");
        }
        if session.output.is_some() || session.replay_evidence.is_some() { return json_error("control session already complete"); }
        session.transport = Some(transport);
        let step = match session.engine.advance() { Ok(step) => step, Err(error) => return json_error(&error) };
        match step {
            ControlStep::AwaitingDecision(observation) => {
                let digest = match observation.digest() { Ok(d) => d, Err(e) => return json_error(&e) };
                serde_json::json!({"schema_version":"pitgun.racing-control-pull/v1", "handle":handle,
                    "kind":"decision", "observation":observation, "observation_digest":digest}).to_string()
            }
            ControlStep::Batch(batch) => {
                if transport == OutputTransport::Chunked && batch.records().iter().any(|r| matches!(r.event(), IncrementalExecutionStreamEventV1::Complete(_))) {
                    return match terminal_transport::prepare(session,handle,batch) { Ok(raw)=>raw,Err(e)=>json_error(&e) };
                }
                if transport == OutputTransport::Replay {
                    // Borrow the terminal result once to project governed evidence.
                    // Avoid its full clone and the presentation JSON Value/tree.
                    for record in batch.records() {
                        if let IncrementalExecutionStreamEventV1::Complete(output) = record.event() {
                            let projected = match evidence::RacingRunEvidenceV1::from_race_output(output) {
                                Ok(e) => e, Err(e) => return json_error(&e.to_string()),
                            };
                            session.replay_evidence = Some(projected);
                            break;
                        }
                    }
                    let mut response = serde_json::json!({"schema_version":"pitgun.racing-control-replay-pull/v1",
                        "handle":handle,"kind":"batch","complete":session.replay_evidence.is_some(),
                        "energy_gate_v5":session.engine.energy_gate()});
                    if session.engine.has_window_prefix() { response["control_prefix"] = serde_json::json!(true); }
                    return response.to_string();
                }
                let complete = batch.records().iter().any(|record| matches!(record.event(), IncrementalExecutionStreamEventV1::Complete(_)));
                let response = match serialize_presentation(&PresentationBatchResponse {
                    schema_version: "pitgun.racing-control-pull/v1", handle, kind: "batch", complete, batch: &batch,
                    control_prefix: (session.engine.has_window_prefix() || session.engine.energy_prefix()).then_some(true),
                    energy_gate_v5: session.engine.energy_gate(),
                }) { Ok(raw) => raw, Err(e) => return json_error(&e.to_string()) };
                // Encoding is finished. Move the terminal result into the live
                // handle instead of cloning its complete telemetry history.
                session.output = batch.into_records().into_iter().find_map(|record| match record.into_event() {
                    IncrementalExecutionStreamEventV1::Complete(output) => Some(output), _ => None,
                });
                response
            }
        }
    })
}

/// Accept/reject is a domain verdict, not permission for the host to pull again.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn propose_experimental_controlled_racing_session_json(
    handle: u32,
    proposal_json: String,
) -> String {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let Some(session) = sessions.get_mut(&handle) else { return json_error("unknown control handle"); };
        // The local V5 build shares the existing transport but has a separate,
        // explicitly tagged command. Never spend the pit review budget here.
        let energy_allowed = cfg!(feature = "signed-power-units-v1") ||
            (session.signed_service.is_none() && session.transport != Some(OutputTransport::Replay));
        if energy_allowed && session.engine.energy_gate().is_some() {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Command { energy_v5: EnergyOrder }
            if let Ok(command) = bounded::<Command>(&proposal_json, 512) {
                let order=command.energy_v5;
                if let Err(error)=session.engine.apply_energy(order){return json_error(&error);}
                if session.energy_orders.last()!=Some(&order){session.energy_orders.push(order);}
                return serde_json::json!({"schema_version":"pitgun.local-energy-receipt/v1","handle":handle,"energy_v5":order}).to_string();
            }
        }
        if session.submissions >= MAX_SUBMISSIONS { return json_error("control submission budget exhausted"); }
        session.submissions += 1;
        let proposal: Proposal = match bounded(&proposal_json, 4096) { Ok(p) => p, Err(e) => return json_error(&e) };
        // Identical retries may return their original receipt even after finish.
        match session.engine.propose(proposal) {
            Ok(receipt) => serde_json::json!({"schema_version":"pitgun.racing-control-receipt/v1", "handle":handle,"receipt":receipt}).to_string(),
            Err(e) => json_error(&e),
        }
    })
}

/// Consumes the terminal handle. Journal and canonical digest are generated by
/// the same runtime that applied the instructions, not by JavaScript physics.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn complete_experimental_controlled_racing_session_json(handle: u32) -> String {
    complete_presentation_session(handle, true)
}

/// Opt-in browser completion: the terminal presentation batch already carries
/// the exact result. Retain its native digest, journal and evidence without
/// materializing/serializing that result a second time. Consumes the same handle.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn complete_experimental_controlled_racing_metadata_json(handle: u32) -> String {
    complete_presentation_session(handle, false)
}

fn complete_presentation_session(handle: u32, include_result: bool) -> String {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let Some(session) = sessions.get_mut(&handle) else { return json_error("unknown control handle"); };
        if session.transport == Some(OutputTransport::Replay) {
            return json_error("cannot mix presentation and replay transports");
        }
        if session.transport == Some(OutputTransport::Chunked) {
            if include_result { return json_error("chunked presentation requires metadata completion"); }
            if let Err(e)=terminal_transport::restore(session) {return json_error(&e);}
        }
        let Some(output) = &session.output else { return json_error("control session is not complete"); };
        // Stream derived envelope fields only on the experimental paged path.
        // Keep the retained presentation path as an independent digest oracle.
        let digest = if session.transport == Some(OutputTransport::Chunked) {
            pitgun_contract::determinism::canonical_struct_digest(output, &["player_batches"])
        } else {
            canonical_json_digest(output)
        };
        let digest = match digest { Ok(d) => d, Err(e) => return json_error(&e.to_string()) };
        let evidence=match evidence::RacingRunEvidenceV1::from_race_output(output){Ok(v)=>v,Err(e)=>return json_error(&e.to_string())};
        let schema = if include_result { "pitgun.racing-control-completion/v1" } else { "pitgun.racing-control-metadata/v1" };
        let mut response = serde_json::json!({"schema_version":schema, "handle":handle,
            "canonical_result_digest":digest, "journal":session.engine.journal(),
            "native_evidence":{"output":evidence.output,"telemetry_summary":evidence.telemetry_summary}});
        if include_result { response["result"] = serde_json::json!(output); }
        if !session.energy_orders.is_empty(){response["energy_orders_v5"]=serde_json::json!(session.energy_orders);}
        if let Some((authorization,catalog)) = &session.signed_service {
            let history = session.engine.journal().iter().filter_map(|entry| {
                if let control_prototype::JournalEntry::Applied(applied) = entry {
                    Some(service_control::RacingServiceDecisionV1 {observation_digest:applied.proposal.observation_digest,applied:applied.clone()})
                } else { None }
            }).collect();
            match service_control::service_evidence_with_energy(authorization.clone(),catalog,history,session.energy_orders.clone(),output) {
                Ok(e) => response["service_evidence"] = serde_json::json!(e),
                Err(e) => return json_error(&e),
            }
        }
        let response=response.to_string();
        sessions.remove(&handle);
        response
    })
}

/// Consumes a terminal replay handle. Only the canonical domain output and
/// telemetry summary are returned; the presentation digest/journal are omitted.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn complete_experimental_controlled_racing_replay_json(handle: u32) -> String {
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let Some(session) = sessions.get(&handle) else { return json_error("unknown control handle"); };
        if matches!(session.transport, Some(OutputTransport::Presentation | OutputTransport::Chunked)) {
            return json_error("cannot mix presentation and replay transports");
        }
        let Some(evidence) = &session.replay_evidence else { return json_error("control session is not complete"); };
        let response = serde_json::json!({"schema_version":"pitgun.racing-control-replay-completion/v1", "handle":handle,
            "native_evidence":{"output":evidence.output,"telemetry_summary":evidence.telemetry_summary}}).to_string();
        sessions.remove(&handle);
        response
    })
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn release_experimental_controlled_racing_session_json(handle: u32) -> String {
    SESSIONS.with(|sessions| {
        if sessions.borrow_mut().remove(&handle).is_none() { return json_error("unknown control handle"); }
        serde_json::json!({"schema_version":"pitgun.racing-control-release/v1", "handle":handle, "released":true}).to_string()
    })
}

#[cfg(test)]
mod tests;
