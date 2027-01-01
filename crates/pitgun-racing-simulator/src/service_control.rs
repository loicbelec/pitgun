//! Signed service-control adapter. Reuses the existing V9 thermal Solver and
//! generic signed-attempt lifecycle, without authorizing provider identities.
pub use crate::control_prototype::energy::EnergyOrder;
use crate::control_prototype::{
    AppliedDecision, LocalControlConfig, LocalControlledRacingSession, replay_history_with_energy,
};
use crate::evidence::{RacingExecutionResolutionV1, RacingOutputV1, RacingRunEvidenceV1};
use crate::{
    EmbeddedCatalog, RaceOutput, RacingCatalogSnapshot, RunRaceInput, RunRaceRequest,
    racing_model_v3_component_candidate_identity,
};
use pitgun_contract::{
    ArtifactIdentity, CatalogReleaseIdentityV1, DeterministicRunContractV1, Digest,
    RunBundleReceiptV1, RunBundleReceiptVersion, RuntimeIdentity, SignedRunAttemptAuthorizationV1,
    canonical_json_digest,
};
use pitgun_racing_contract::{
    RacingCompletedServiceInputV1, RacingDriverInstructionTimelineV1,
    RacingDriverInstructionTimelineVersion, RacingServiceAuthorizationV1,
    RacingServiceAuthorizationVersion,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingServiceAuthorizationResponseV1 {
    pub signed: SignedRunAttemptAuthorizationV1,
    pub canonical_input: RunRaceInput,
    pub decision_envelope: RacingServiceAuthorizationV1,
    pub catalog_release: CatalogReleaseIdentityV1,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingServiceDecisionV1 {
    pub observation_digest: Digest,
    pub applied: AppliedDecision,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RacingServiceSubmissionVersion {
    #[serde(rename = "pitgun.racing-service-verification-submission/v1")]
    V1,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingServiceVerificationSubmissionV1 {
    pub schema_version: RacingServiceSubmissionVersion,
    pub signed_authorization: SignedRunAttemptAuthorizationV1,
    pub decision_envelope: RacingServiceAuthorizationV1,
    pub catalog_release: CatalogReleaseIdentityV1,
    pub input: RunRaceInput,
    pub completed_input: RacingCompletedServiceInputV1,
    pub applied_history: Vec<RacingServiceDecisionV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub energy_orders_v5: Vec<EnergyOrder>,
    pub receipt: RunBundleReceiptV1,
    pub output: RacingOutputV1,
    pub telemetry_summary: pitgun_contract::TelemetrySummaryV1,
    pub execution_resolution: RacingExecutionResolutionV1,
}

/// This exact template is the content-addressed policy. Run-specific fields
/// (execution/runtime/tyres) are separately bound in the signed envelope.
pub(crate) fn policy_template() -> serde_json::Value {
    serde_json::json!({
        "physics":"pitgun.local-career-power-unit-thermal/v1",
        "decision_laps":[],
        "service_windows":{"schema_version":"pitgun.racing-service-window/v1","closing_margin_us":5000000},
        "event_policy":{"schema_version":"pitgun.racing-rival-pit-policy/v1","max_pre_stop_gap_us":8000000,
            "max_event_age_us":120000000,"planned_stop_within_laps":2,"cooldown_laps":2,"max_windows":3},
        "planned_stop_reviews":{"schema_version":"pitgun.racing-planned-stop-review/v1"},
        "strategy_observation":{"schema_version":"pitgun.racing-strategy-observation/v1"}
    })
}
pub fn service_control_policy_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "1.0.0".parse().unwrap(),
        digest: canonical_json_digest(&policy_template()).expect("finite static policy"),
    }
}

pub fn power_service_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-career-power-unit-thermal/v2");
    let manifest =
        serde_json::json!({"control":control,"telemetry":crate::power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "2.0.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).expect("finite power control policy"),
    }
}

pub fn qualified_service_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::profile_identity(),
        "telemetry":crate::power_stream::energy_power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.0.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

/// Identity for local previews only. Not accepted by signed-service dispatch.
pub fn three_compound_local_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::three_compound_profile_identity(),"telemetry":crate::power_stream::readable_power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.1.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

/// Local-only successor; signed-service dispatch below deliberately rejects it.
pub fn validated_local_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::validated_profile_identity(),"telemetry":crate::power_stream::readable_power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.2.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

/// Early-energy candidate remains local until signed admission is separately qualified.
pub fn early_energy_local_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::early_energy_profile_identity(),"telemetry":crate::power_stream::readable_power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.3.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

/// Four-era preview identity only. Deliberately absent from signed-service dispatch.
pub fn four_era_local_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::four_era_profile_identity(),"telemetry":crate::power_stream::readable_power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.4.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

/// Hybrid-era preview identity only. Deliberately absent from signed-service dispatch.
pub fn hybrid_era_local_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::hybrid_era_profile_identity(),"telemetry":crate::power_stream::readable_power_telemetry_policy_identity()});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.5.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

pub fn service_control_policy_for_envelope(
    envelope: &RacingServiceAuthorizationV1,
) -> Result<ArtifactIdentity, String> {
    if envelope.control_policy == service_control_policy_identity() {
        Ok(service_control_policy_identity())
    } else if envelope.control_policy == power_service_control_policy_identity() {
        Ok(power_service_control_policy_identity())
    } else if cfg!(feature = "signed-power-units-v1")
        && envelope.control_policy == power_units_control_policy_identity()
    {
        Ok(power_units_control_policy_identity())
    } else if envelope.control_policy == five_era_control_policy_identity() {
        Ok(five_era_control_policy_identity())
    } else if envelope.control_policy == early_energy_local_control_policy_identity() {
        Ok(early_energy_local_control_policy_identity())
    } else if envelope.control_policy == qualified_service_control_policy_identity() {
        Ok(qualified_service_control_policy_identity())
    } else {
        Err("unknown Racing service control policy".into())
    }
}

pub fn service_control_config(
    envelope: &RacingServiceAuthorizationV1,
    execution: pitgun_contract::ExecutionId,
) -> Result<LocalControlConfig, String> {
    let mut value = policy_template();
    if service_control_policy_for_envelope(envelope)? == power_service_control_policy_identity() {
        value["physics"] = serde_json::json!("pitgun.local-career-power-unit-thermal/v2");
    } else if service_control_policy_for_envelope(envelope)?
        == qualified_service_control_policy_identity()
        || service_control_policy_for_envelope(envelope)?
            == early_energy_local_control_policy_identity()
        || service_control_policy_for_envelope(envelope)? == five_era_control_policy_identity()
        || service_control_policy_for_envelope(envelope)? == power_units_control_policy_identity()
    {
        value["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    }
    value["execution_id"] = serde_json::json!(execution.to_string());
    value["runtime_digest"] = serde_json::json!(envelope.runtime_digest);
    value["allowed_tire_ids"] = serde_json::json!(envelope.allowed_tire_ids);
    serde_json::from_value(value).map_err(|e| e.to_string())
}
pub fn empty_timeline() -> RacingDriverInstructionTimelineV1 {
    RacingDriverInstructionTimelineV1 {
        schema_version: RacingDriverInstructionTimelineVersion::V1,
        events: vec![],
    }
}
pub fn service_runtime_identity(runtime_digest: Digest) -> RuntimeIdentity {
    RuntimeIdentity {
        engine: "pitgun-wasm".parse().expect("static runtime id"),
        engine_version: env!("CARGO_PKG_VERSION")
            .parse()
            .expect("static runtime version"),
        target: "wasm32-unknown-unknown"
            .parse()
            .expect("static WASM target"),
        artifact_digest: runtime_digest,
    }
}
pub fn resolve_service_authorization(
    initial: &DeterministicRunContractV1,
    input: &RunRaceInput,
    catalog: &RacingCatalogSnapshot,
    runtime_digest: Digest,
) -> Result<RacingServiceAuthorizationV1, String> {
    resolve_service_authorization_with_power_telemetry(
        initial,
        input,
        catalog,
        runtime_digest,
        false,
    )
}

/// The Authority operator selects this capability for an exact admitted runtime.
pub fn resolve_service_authorization_with_power_telemetry(
    initial: &DeterministicRunContractV1,
    input: &RunRaceInput,
    catalog: &RacingCatalogSnapshot,
    runtime_digest: Digest,
    power: bool,
) -> Result<RacingServiceAuthorizationV1, String> {
    let qualified = crate::qualified_career::is_service_model(&initial.model);
    if initial.model != racing_model_v3_component_candidate_identity() && !qualified {
        return Err("service control requires the exact component/V9 thermal model".into());
    }
    catalog
        .manifest()
        .validate_for_run(initial)
        .map_err(|e| e.to_string())?;
    if canonical_json_digest(input).map_err(|e| e.to_string())? != initial.input.digest
        || input.hz != 5.0
        || input.race.competitors.len() > 16
        || input
            .race
            .competitors
            .iter()
            .any(|c| c.id.is_empty() || c.id.len() > 64)
    {
        return Err("service input mismatch or limits exceeded (16 competitors, 5 Hz)".into());
    }
    let players: Vec<_> = input
        .race
        .competitors
        .iter()
        .filter(|c| c.is_player)
        .collect();
    if players.len() != 1 {
        return Err("service control requires exactly one player".into());
    }
    let mut tires: Vec<_> = EmbeddedCatalog::from_snapshot(catalog)?
        .tires
        .keys()
        .cloned()
        .collect();
    tires.sort();
    let envelope = RacingServiceAuthorizationV1 {
        schema_version: RacingServiceAuthorizationVersion::V1,
        authorized_input: initial.input.clone(),
        control_policy: if crate::qualified_career::is_power_units_model(&initial.model) {
            power_units_control_policy_identity()
        } else if initial.model == crate::qualified_career::five_era_model_identity() {
            five_era_control_policy_identity()
        } else if initial.model == crate::qualified_career::early_energy_model_identity() {
            early_energy_local_control_policy_identity()
        } else if qualified {
            qualified_service_control_policy_identity()
        } else if power {
            power_service_control_policy_identity()
        } else {
            service_control_policy_identity()
        },
        runtime_digest,
        player_id: players[0].id.clone(),
        allowed_tire_ids: tires,
        lap_count: input.race.laps,
        max_decisions: 35,
    };
    envelope.validate(initial, &service_control_policy_for_envelope(&envelope)?)?;
    Ok(envelope)
}
pub fn validate_service_start(
    response: &RacingServiceAuthorizationResponseV1,
    catalog: &RacingCatalogSnapshot,
) -> Result<LocalControlConfig, String> {
    let attempt = &response.signed.authorization;
    crate::validate_attempt_signature_shape(response.signed.algorithm, &response.signed.signature)?;
    response.decision_envelope.validate_attempt(
        attempt,
        &service_control_policy_for_envelope(&response.decision_envelope)?,
    )?;
    if response.catalog_release != *catalog.release_identity() {
        return Err("service catalog release mismatch".into());
    }
    let expected = resolve_service_authorization_with_power_telemetry(
        &attempt.initial_contract,
        &response.canonical_input,
        catalog,
        response.decision_envelope.runtime_digest,
        response.decision_envelope.control_policy == power_service_control_policy_identity(),
    )?;
    if expected != response.decision_envelope {
        return Err("service envelope differs from resolved permissions".into());
    }
    service_control_config(&expected, attempt.execution_id)
}
pub fn start_service_control(
    response: &RacingServiceAuthorizationResponseV1,
    catalog: &RacingCatalogSnapshot,
) -> Result<LocalControlledRacingSession, String> {
    let config = validate_service_start(response, catalog)?;
    LocalControlledRacingSession::start(
        RunRaceRequest {
            input: response.canonical_input.clone(),
            seed: response
                .signed
                .authorization
                .initial_contract
                .random
                .seed
                .get(),
            era: Some(response.canonical_input.era),
            hz: Some(response.canonical_input.hz),
        },
        catalog,
        empty_timeline(),
        config,
    )
}

/// Reconstructs every mandatory window, not only the caller's list of actions.
/// Missing, extra, reordered, altered observations or receipts fail closed.
pub fn replay_service_control(
    response: &RacingServiceAuthorizationResponseV1,
    catalog: &RacingCatalogSnapshot,
    history: &[RacingServiceDecisionV1],
) -> Result<RaceOutput, String> {
    replay_service_with_energy(response, catalog, history, &[])
}

pub fn replay_service_with_energy(
    response: &RacingServiceAuthorizationResponseV1,
    catalog: &RacingCatalogSnapshot,
    history: &[RacingServiceDecisionV1],
    orders: &[EnergyOrder],
) -> Result<RaceOutput, String> {
    check_energy_history(&response.decision_envelope, orders)?;
    if history.len() > usize::from(response.decision_envelope.max_decisions) {
        return Err("service history exceeds signed limit".into());
    }
    replay_history_with_energy(
        start_service_control(response, catalog)?,
        history.iter().map(|d| (d.observation_digest, &d.applied)),
        orders,
    )
}

/// Compact evidence from the actual local output; cryptographic validation and
/// independent re-execution remain mandatory at Verifier, never in the browser.
pub fn service_control_evidence(
    response: RacingServiceAuthorizationResponseV1,
    catalog: &RacingCatalogSnapshot,
    history: Vec<RacingServiceDecisionV1>,
    output: &RaceOutput,
) -> Result<RacingServiceVerificationSubmissionV1, String> {
    service_evidence_with_energy(response, catalog, history, Vec::new(), output)
}

pub(crate) fn service_evidence_with_energy(
    response: RacingServiceAuthorizationResponseV1,
    catalog: &RacingCatalogSnapshot,
    history: Vec<RacingServiceDecisionV1>,
    orders: Vec<EnergyOrder>,
    output: &RaceOutput,
) -> Result<RacingServiceVerificationSubmissionV1, String> {
    validate_service_start(&response, catalog)?;
    if history.len() > usize::from(response.decision_envelope.max_decisions) {
        return Err("service history exceeds signed limit".into());
    }
    let history_digest = service_history_digest(&response.decision_envelope, &history, &orders)?;
    let completed = response.decision_envelope.completed_input(history_digest)?;
    let contract = response.decision_envelope.final_contract(
        &response.signed.authorization,
        &completed,
        history_digest,
        &service_control_policy_for_envelope(&response.decision_envelope)?,
    )?;
    let evidence = RacingRunEvidenceV1::from_race_output(output).map_err(|e| e.to_string())?;
    let runtime = service_runtime_identity(response.decision_envelope.runtime_digest);
    let receipt = evidence
        .execution_receipt(
            &contract,
            response.signed.authorization.execution_id,
            runtime,
        )
        .map_err(|e| e.to_string())?;
    response
        .signed
        .authorization
        .validate_completed_receipt(&contract, &receipt)
        .map_err(|e| e.to_string())?;
    let resolution = RacingExecutionResolutionV1::from_catalog(catalog, &contract.model)
        .ok_or("service catalog lacks explicit resolution")?;
    Ok(RacingServiceVerificationSubmissionV1 {
        schema_version: RacingServiceSubmissionVersion::V1,
        signed_authorization: response.signed,
        decision_envelope: response.decision_envelope,
        catalog_release: response.catalog_release,
        input: response.canonical_input,
        completed_input: completed,
        applied_history: history,
        energy_orders_v5: orders,
        receipt: RunBundleReceiptV1 {
            schema_version: RunBundleReceiptVersion::V1,
            receipt,
        },
        output: evidence.output,
        telemetry_summary: evidence.telemetry_summary,
        execution_resolution: resolution,
    })
}

/// Exact new profile/channel contract, not automatic service/runtime admission.
pub fn five_era_control_policy_identity() -> ArtifactIdentity {
    let mut control = policy_template();
    control["physics"] = serde_json::json!("pitgun.local-qualified-career/v1");
    let manifest = serde_json::json!({"control":control,"profile":crate::qualified_career::five_era_profile_identity(),
        "telemetry":crate::power_stream::readable_power_telemetry_policy_identity(),"hybrid_channels":crate::power_stream::HYBRID_CHANNELS});
    ArtifactIdentity {
        id: "pitgun.racing-service-control-policy".parse().unwrap(),
        version: "3.6.0".parse().unwrap(),
        digest: canonical_json_digest(&manifest).unwrap(),
    }
}

pub fn power_units_control_policy_identity() -> ArtifactIdentity {
    let parent = five_era_control_policy_identity();
    ArtifactIdentity {
        id: parent.id,
        version: "3.7.0".parse().unwrap(),
        digest: canonical_json_digest(&serde_json::json!({
            "parent": parent.digest, "energy_orders_v5":"once-per-player-lap/v1",
            "history":"pitgun.racing.control-history/v2", "max_orders":128
        }))
        .unwrap(),
    }
}

fn check_energy_history(
    envelope: &RacingServiceAuthorizationV1,
    orders: &[EnergyOrder],
) -> Result<(), String> {
    if !orders.is_empty()
        && (!cfg!(feature = "signed-power-units-v1")
            || envelope.control_policy != power_units_control_policy_identity()
            || orders.len() > 128
            || orders[0].gate.lap == 0
            || orders.windows(2).any(|w| {
                w[0].gate.lap >= w[1].gate.lap || w[0].gate.run_digest != w[1].gate.run_digest
            }))
    {
        return Err("unsupported or out-of-order energy history".into());
    }
    Ok(())
}

/// Older policies hash the decision array alone. New runs bind both journals,
/// including an empty energy journal. Replay checks each regenerated gate.
pub fn service_history_digest(
    envelope: &RacingServiceAuthorizationV1,
    history: &[RacingServiceDecisionV1],
    orders: &[EnergyOrder],
) -> Result<Digest, String> {
    check_energy_history(envelope, orders)?;
    if envelope.control_policy == power_units_control_policy_identity() {
        canonical_json_digest(&serde_json::json!({
            "schema_version": "pitgun.racing.control-history/v2",
            "applied_history": history, "energy_orders_v5": orders,
        }))
    } else {
        canonical_json_digest(&history)
    }
    .map_err(|e| e.to_string())
}
