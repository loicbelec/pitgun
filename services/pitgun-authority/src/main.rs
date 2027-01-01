use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    net::SocketAddr,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use pitgun_contract::{
    ArtifactIdentity, AuthorizationSignatureAlgorithm, AuthorizationValidityV1,
    CatalogReleaseIdentityV1, ContractVersion, DeterministicRunContractV1, Digest, EventOrderingV1,
    ExecutionId, Identifier, InputCanonicalization, InputIdentity, InputMediaType, LogicalClockV1,
    RandomAlgorithm, RandomContractV1, RunAttemptAuthorizationV1, RunAttemptAuthorizationVersion,
    RunAuthorizationV1, RunAuthorizationVersion, RuntimeProfile, ScenarioIdentity, Seed,
    SignedRunAttemptAuthorizationV1, SignedRunAuthorizationV1, StreamDerivation,
    canonical_json_digest,
};
use pitgun_policy::{
    PlayerTuningRequest, TuningEvalContext, TuningPolicyV1, load_tuning_v1_from_str,
};
use pitgun_racing_contract::{
    RacingDriverInstructionAuthorizationV1, RacingDriverInstructionAuthorizationVersion,
    RacingDrivingMode, SignedSimulationContractV1, SimulationContractV1, VehicleComponentKind,
    VehicleComponentSelectionV1,
};
use pitgun_racing_policy::{default_policy_path, normalize_and_validate_race_input_with_policy};
use pitgun_racing_simulator::{
    RacingCatalogSnapshot, RunRaceInput, get_circuit_with_catalog,
    racing_model_identity_for_version,
};
use pitgun_signing::SigningKey;
use rand::{RngCore, rngs::OsRng};
use serde_json::Value as JsonValue;
use sha2::{Digest as ShaDigest, Sha256};
use tokio::net::TcpListener;
use tracing::{error, info, warn};

const DEFAULT_BIND_ADDR: &str = "0.0.0.0:8080";
const DEFAULT_SIM_TTL_SECS: u64 = 300;
const DEFAULT_LATE_SUBMISSION_GRACE_SECS: u64 = 900;
const DEFAULT_SIGNING_KEY_ID: &str = "pitgun-authority-v1";
const DEFAULT_AUDIENCE: &str = "pitgun.verifier";
const DEFAULT_RACING_MODEL_VERSION: &str = "1.0.0";
const RACING_RUN_SCENARIO_ID: &str = "racing.race";
const RACING_ATTEMPT_SCENARIO_ID: &str = "racing.dynamic-session";

// Router clones and State extraction must share this immutable snapshot, not
// duplicate the catalogue's owned resource bytes for each request.
struct AppState {
    signing_key: Option<SigningKey>,
    tuning_policy: TuningPolicyV1,
    policy_hash: String,
    policy_identity: ArtifactIdentity,
    racing_model: ArtifactIdentity,
    racing_catalog: Option<RacingCatalogSnapshot>,
    retained_catalogs: Vec<RacingCatalogSnapshot>,
    config: ServiceConfig,
    service_catalog: Option<RacingCatalogSnapshot>,
    service_runtime: Option<Digest>,
    service_admitted_runtimes: Vec<Digest>,
    service_power_runtime: Option<Digest>,
}

#[derive(Clone)]
struct ServiceConfig {
    simulation_contract_ttl_secs: u64,
    late_submission_grace_secs: u64,
    allow_catalog_free: bool,
    signing_key_id: Identifier,
    audience: Identifier,
}

#[derive(serde::Serialize)]
struct ErrorResponse {
    error: String,
    details: String,
}

#[derive(serde::Deserialize, Clone)]
struct SimulationContractRequest {
    era: u32,
    category_levels: BTreeMap<String, i64>,
    owned_upgrades: Vec<String>,
    parameters: JsonValue,
}

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RacingRunAuthorizationRequestV1 {
    subject: Identifier,
    seed: Seed,
    input: RunRaceInput,
    #[serde(default)]
    catalog_release: Option<CatalogReleaseIdentityV1>,
    #[serde(default)]
    data_pack: Option<ArtifactIdentity>,
}

#[derive(Debug, serde::Serialize)]
struct RacingRunAuthorizationResponseV1 {
    signed: SignedRunAuthorizationV1,
    canonical_input: RunRaceInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    catalog_release: Option<CatalogReleaseIdentityV1>,
}

#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RacingRunAttemptAuthorizationRequestV1 {
    subject: Identifier,
    execution_id: ExecutionId,
    seed: Seed,
    input: RunRaceInput,
    catalog_release: CatalogReleaseIdentityV1,
}

/// HTTP admission selector only. The chosen operator-allowlisted digest is
/// still bound into the original signed decision envelope and native evidence.
#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RacingServiceAuthorizationRequestV1 {
    subject: Identifier,
    execution_id: ExecutionId,
    seed: Seed,
    input: RunRaceInput,
    catalog_release: CatalogReleaseIdentityV1,
    #[serde(default)]
    runtime_digest: Option<Digest>,
}

fn service_admitted_runtimes(
    value: Option<&str>,
    primary: Option<Digest>,
) -> Result<Vec<Digest>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if primary.is_none() {
        return Err("service runtime allowlist needs a primary runtime".into());
    }
    let mut result = Vec::new();
    for item in value.split(',') {
        if result.len() >= 8 {
            return Err("at most eight admitted service runtimes".into());
        }
        let digest = item.trim().parse::<Digest>().map_err(|e| e.to_string())?;
        if Some(digest) == primary || result.contains(&digest) {
            return Err("duplicate admitted service runtime".into());
        }
        result.push(digest);
    }
    Ok(result)
}

#[derive(Debug, serde::Serialize)]
struct RacingRunAttemptAuthorizationResponseV1 {
    signed: SignedRunAttemptAuthorizationV1,
    canonical_input: RunRaceInput,
    decision_envelope: RacingDriverInstructionAuthorizationV1,
    catalog_release: CatalogReleaseIdentityV1,
}

struct PreparedRacingRunV1 {
    canonical_input: RunRaceInput,
    contract: DeterministicRunContractV1,
    catalog_release: Option<CatalogReleaseIdentityV1>,
}

#[derive(Debug)]
enum ContractError {
    BadRequest(String),
    Forbidden(String),
    Unavailable(String),
    Internal(String),
}

impl ContractError {
    fn into_response(self) -> Response {
        match self {
            ContractError::BadRequest(details) => (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    error: "invalid request".to_string(),
                    details,
                }),
            )
                .into_response(),
            ContractError::Forbidden(details) => (
                StatusCode::FORBIDDEN,
                Json(ErrorResponse {
                    error: "forbidden".to_string(),
                    details,
                }),
            )
                .into_response(),
            ContractError::Unavailable(details) => (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(ErrorResponse {
                    error: "unavailable".to_string(),
                    details,
                }),
            )
                .into_response(),
            ContractError::Internal(details) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: "internal error".to_string(),
                    details,
                }),
            )
                .into_response(),
        }
    }
}

async fn healthz() -> StatusCode {
    StatusCode::OK
}

async fn readyz(State(state): State<Arc<AppState>>) -> StatusCode {
    if state.signing_key.is_some() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn service_readyz(State(state): State<Arc<AppState>>) -> StatusCode {
    if state.signing_key.is_some()
        && state.service_catalog.is_some()
        && state.service_runtime.is_some()
    {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn deprecated_validate_config() -> (StatusCode, Json<ErrorResponse>) {
    warn!("/v1/config/validate is deprecated");
    (
        StatusCode::GONE,
        Json(ErrorResponse {
            error: "deprecated".to_string(),
            details: "/v1/config/validate has been removed; use /v1/contracts/simulation"
                .to_string(),
        }),
    )
}

async fn create_simulation_contract(
    State(state): State<Arc<AppState>>,
    Json(request): Json<SimulationContractRequest>,
) -> Response {
    match build_signed_simulation_contract(now_ms(), &state, request) {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(err) => err.into_response(),
    }
}

async fn create_racing_run_authorization(
    State(state): State<Arc<AppState>>,
    Json(request): Json<RacingRunAuthorizationRequestV1>,
) -> Response {
    match build_signed_racing_run_authorization(now_ms(), &state, request) {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn create_racing_run_attempt_authorization(
    State(state): State<Arc<AppState>>,
    Json(request): Json<RacingRunAttemptAuthorizationRequestV1>,
) -> Response {
    match build_signed_racing_run_attempt_authorization(now_ms(), &state, request) {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn create_racing_service_authorization(
    State(state): State<Arc<AppState>>,
    Json(request): Json<RacingServiceAuthorizationRequestV1>,
) -> Response {
    match build_signed_racing_service_authorization(now_ms(), &state, request) {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(error) => error.into_response(),
    }
}

fn build_signed_racing_service_authorization(
    now: i64,
    state: &AppState,
    request: RacingServiceAuthorizationRequestV1,
) -> Result<
    pitgun_racing_simulator::service_control::RacingServiceAuthorizationResponseV1,
    ContractError,
> {
    use pitgun_racing_simulator::service_control::{
        RacingServiceAuthorizationResponseV1, resolve_service_authorization_with_power_telemetry,
    };
    let key = state
        .signing_key
        .as_ref()
        .ok_or_else(|| ContractError::Unavailable("signing key unavailable".into()))?;
    let primary_catalog = state.service_catalog.as_ref().ok_or_else(|| {
        ContractError::Unavailable("service-control catalog is not configured".into())
    })?;
    // An unstarted retained weekend still needs its original service contract.
    // Select only operator-loaded, exact manifest identities; never relabel it
    // with the primary service model or accept a request-provided catalog path.
    let catalog = std::iter::once(primary_catalog)
        .chain(&state.retained_catalogs)
        .find(|catalog| catalog.release_identity() == &request.catalog_release)
        .ok_or_else(|| {
            ContractError::BadRequest("service-control catalog is not admitted".into())
        })?;
    let runtime = state.service_runtime.ok_or_else(|| {
        ContractError::Unavailable("service-control runtime is not configured".into())
    })?;
    let runtime = request.runtime_digest.unwrap_or(runtime);
    if Some(runtime) != state.service_runtime && !state.service_admitted_runtimes.contains(&runtime)
    {
        return Err(ContractError::BadRequest(
            "service-control runtime is not admitted".into(),
        ));
    }
    let model = if catalog.qualified_career_profile_bytes().is_some() {
        pitgun_racing_simulator::qualified_career::service_model_identity_for(catalog)
            .map_err(ContractError::BadRequest)?
    } else {
        pitgun_racing_simulator::racing_model_v3_component_candidate_identity()
    };
    if primary_catalog.release_identity().version.to_string() == "1.11.0"
        && (pitgun_racing_simulator::qualified_career::is_power_units_model(&model)
            != (Some(runtime) == state.service_runtime))
    {
        return Err(ContractError::BadRequest(
            "runtime and catalog generation differ".into(),
        ));
    }
    let prepared = prepare_racing_run_with(
        RacingPreparationContext {
            state,
            model: &model,
            catalog: Some(catalog),
        },
        request.seed,
        request.input,
        Some(request.catalog_release),
        None,
        pitgun_racing_contract::SERVICE_CONTROL_SCENARIO,
    )?;
    let envelope = resolve_service_authorization_with_power_telemetry(
        &prepared.contract,
        &prepared.canonical_input,
        catalog,
        runtime,
        state.service_power_runtime == Some(runtime),
    )
    .map_err(ContractError::BadRequest)?;
    // Validate resolved physical setup without advancing a lap before issuing.
    let config = pitgun_racing_simulator::service_control::service_control_config(
        &envelope,
        request.execution_id,
    )
    .map_err(ContractError::BadRequest)?;
    pitgun_racing_simulator::control_prototype::LocalControlledRacingSession::start(
        pitgun_racing_simulator::RunRaceRequest {
            input: prepared.canonical_input.clone(),
            seed: request.seed.get(),
            era: Some(prepared.canonical_input.era),
            hz: Some(prepared.canonical_input.hz),
        },
        catalog,
        pitgun_racing_simulator::service_control::empty_timeline(),
        config,
    )
    .map_err(ContractError::BadRequest)?;
    let mut nonce = [0_u8; 32];
    OsRng.fill_bytes(&mut nonce);
    let authorization = RunAttemptAuthorizationV1 {
        authorization_version: RunAttemptAuthorizationVersion::V1,
        nonce: Digest::from_bytes(&nonce),
        execution_id: request.execution_id,
        subject: request.subject,
        audience: state.config.audience.clone(),
        initial_run_id: prepared
            .contract
            .run_id()
            .map_err(|e| ContractError::BadRequest(e.to_string()))?,
        initial_contract: prepared.contract,
        decision_envelope: envelope
            .artifact_identity()
            .map_err(ContractError::BadRequest)?,
        policy: state.policy_identity.clone(),
        signing_key_id: state.config.signing_key_id.clone(),
        validity: authorization_validity(now, state)?,
    };
    let signature = key.sign(
        &authorization
            .signing_bytes()
            .map_err(|e| ContractError::BadRequest(e.to_string()))?,
    );
    Ok(RacingServiceAuthorizationResponseV1 {
        signed: SignedRunAttemptAuthorizationV1 {
            authorization,
            signature,
            algorithm: AuthorizationSignatureAlgorithm::HmacSha256,
        },
        canonical_input: prepared.canonical_input,
        decision_envelope: envelope,
        catalog_release: catalog.release_identity().clone(),
    })
}

fn build_signed_racing_run_authorization(
    now_ms: i64,
    state: &AppState,
    request: RacingRunAuthorizationRequestV1,
) -> Result<RacingRunAuthorizationResponseV1, ContractError> {
    let signing_key = state.signing_key.as_ref().ok_or_else(|| {
        ContractError::Unavailable("authority signing material is unavailable".to_string())
    })?;
    let prepared = prepare_racing_run(
        state,
        request.seed,
        request.input,
        request.catalog_release,
        request.data_pack,
        RACING_RUN_SCENARIO_ID,
    )?;
    let run_id = prepared.contract.run_id().map_err(|error| {
        error!(?error, "failed to derive deterministic run identity");
        ContractError::Internal("failed to derive deterministic run identity".to_string())
    })?;
    let mut nonce = [0_u8; 32];
    OsRng.fill_bytes(&mut nonce);
    let authorization = RunAuthorizationV1 {
        authorization_version: RunAuthorizationVersion::V1,
        nonce: Digest::from_bytes(&nonce),
        subject: request.subject,
        audience: state.config.audience.clone(),
        contract: prepared.contract,
        run_id,
        policy: state.policy_identity.clone(),
        signing_key_id: state.config.signing_key_id.clone(),
        validity: authorization_validity(now_ms, state)?,
    };
    let signing_bytes = authorization.signing_bytes().map_err(|error| {
        error!(?error, "failed to canonicalize run authorization");
        ContractError::Internal("failed to canonicalize run authorization".to_string())
    })?;
    let signed = SignedRunAuthorizationV1 {
        authorization,
        algorithm: AuthorizationSignatureAlgorithm::HmacSha256,
        signature: signing_key.sign(&signing_bytes),
    };

    Ok(RacingRunAuthorizationResponseV1 {
        signed,
        canonical_input: prepared.canonical_input,
        catalog_release: prepared.catalog_release,
    })
}

fn prepare_racing_run(
    state: &AppState,
    seed: Seed,
    input: RunRaceInput,
    requested_release: Option<CatalogReleaseIdentityV1>,
    requested_data_pack: Option<ArtifactIdentity>,
    scenario_id: &str,
) -> Result<PreparedRacingRunV1, ContractError> {
    let catalog = requested_release
        .as_ref()
        .and_then(|release| {
            state
                .racing_catalog
                .iter()
                .chain(&state.retained_catalogs)
                .find(|catalog| catalog.release_identity() == release)
        })
        .or(state.racing_catalog.as_ref());
    prepare_racing_run_with(
        RacingPreparationContext {
            state,
            model: &state.racing_model,
            catalog,
        },
        seed,
        input,
        requested_release,
        requested_data_pack,
        scenario_id,
    )
}

struct RacingPreparationContext<'a> {
    state: &'a AppState,
    model: &'a ArtifactIdentity,
    catalog: Option<&'a RacingCatalogSnapshot>,
}
fn prepare_racing_run_with(
    context: RacingPreparationContext<'_>,
    seed: Seed,
    input: RunRaceInput,
    requested_release: Option<CatalogReleaseIdentityV1>,
    requested_data_pack: Option<ArtifactIdentity>,
    scenario_id: &str,
) -> Result<PreparedRacingRunV1, ContractError> {
    let state = context.state;
    let era = u32::try_from(input.era)
        .map_err(|_| ContractError::BadRequest("input.era must be non-negative".to_string()))?;
    let hz = input.hz;
    if !hz.is_finite() || hz <= 0.0 || hz.fract() != 0.0 || hz > 1_000_000.0 {
        return Err(ContractError::BadRequest(
            "input.hz must be an integer in the range 1..=1000000".to_string(),
        ));
    }

    let mut canonical_input = input;
    canonical_input.race = normalize_and_validate_race_input_with_policy(
        &canonical_input.race,
        era,
        &state.tuning_policy,
    )
    .map_err(|error| ContractError::BadRequest(error.to_string()))?;
    if context.model == &pitgun_racing_simulator::qualified_career::early_energy_model_identity()
        || context.model == &pitgun_racing_simulator::qualified_career::five_era_model_identity()
        || pitgun_racing_simulator::qualified_career::is_power_units_model(context.model)
    {
        // Generic slider quantization can turn a catalog value such as0.35 into
        // 0.35000000000000003. Resolve the trusted field after normalizing the
        // player's input, before hashing/signing; never quantize its frozen
        // rival preparations a second time. Retained models keep their path.
        let catalog = context.catalog.ok_or_else(|| {
            ContractError::Unavailable("early-energy catalog is not configured".into())
        })?;
        canonical_input = pitgun_racing_simulator::qualified_career::prepare_request(
            pitgun_racing_simulator::RunRaceRequest {
                seed: seed.get(),
                era: Some(canonical_input.era),
                hz: Some(canonical_input.hz),
                input: canonical_input,
            },
            catalog,
        )
        .map_err(ContractError::BadRequest)?
        .input;
    }
    validate_governed_component_selections(context.catalog, &canonical_input)?;
    let input_digest = canonical_json_digest(&canonical_input)
        .map_err(|error| ContractError::BadRequest(format!("invalid canonical input: {error}")))?;

    let (data_pack, catalog_release) = resolve_data_pack(
        context.catalog,
        state.config.allow_catalog_free,
        requested_release,
        requested_data_pack,
    )?;
    let hz = hz as u64;
    let divisor = greatest_common_divisor(1_000_000, hz);
    let contract = DeterministicRunContractV1 {
        contract_version: ContractVersion::V1,
        scenario: ScenarioIdentity {
            id: scenario_id
                .parse()
                .expect("static Racing scenario identifier"),
            version: "1.0.0".parse().expect("static Racing scenario version"),
        },
        model: context.model.clone(),
        data_pack,
        runtime_profile: RuntimeProfile::PortableExactV1,
        random: RandomContractV1 {
            seed,
            algorithm: RandomAlgorithm::PitgunSplitMix64V1,
            stream_derivation: StreamDerivation::Sha256LabelV1,
        },
        clock: LogicalClockV1::new(0, 1_000_000 / divisor, hz / divisor)
            .map_err(|error| ContractError::BadRequest(error.to_string()))?,
        event_ordering: EventOrderingV1::v1(),
        input: InputIdentity {
            media_type: InputMediaType::ApplicationJson,
            canonicalization: InputCanonicalization::JcsRfc8785,
            digest: input_digest,
        },
    };
    if let (Some(catalog), Some(_)) = (context.catalog, &catalog_release) {
        catalog
            .manifest()
            .validate_for_run(&contract)
            .map_err(|error| ContractError::BadRequest(error.to_string()))?;
    }

    Ok(PreparedRacingRunV1 {
        canonical_input,
        catalog_release,
        contract,
    })
}

fn validate_governed_component_selections(
    catalog: Option<&RacingCatalogSnapshot>,
    input: &RunRaceInput,
) -> Result<(), ContractError> {
    if input.competitor_vehicle_components.is_empty() {
        return Ok(());
    }
    let profile = catalog
        .and_then(RacingCatalogSnapshot::component_capability_profile)
        .ok_or_else(|| {
            ContractError::BadRequest(
                "configured Racing model does not support vehicle component selection".to_string(),
            )
        })?;

    for (competitor_id, selection) in &input.competitor_vehicle_components {
        if !input
            .race
            .competitors
            .iter()
            .any(|competitor| competitor.id == *competitor_id)
        {
            return Err(ContractError::BadRequest(format!(
                "vehicle component selection references unknown competitor '{competitor_id}'"
            )));
        }
        let base = pitgun_racing_simulator::qualified_career::base_components_for_validation(
            catalog.expect("capability profile requires catalog"),
            input.era,
            competitor_id,
            selection,
        )
        .map_err(ContractError::BadRequest)?;
        validate_governed_component_selection(profile, competitor_id, &base)?;
    }
    Ok(())
}

fn validate_governed_component_selection(
    profile: &pitgun_racing_contract::ComponentCapabilityProfileV1,
    competitor_id: &str,
    selection: &VehicleComponentSelectionV1,
) -> Result<(), ContractError> {
    let components = [
        (
            VehicleComponentKind::AerodynamicPackage,
            "aero",
            selection.aero_id.as_deref(),
        ),
        (
            VehicleComponentKind::Chassis,
            "chassis",
            selection.chassis_id.as_deref(),
        ),
        (
            VehicleComponentKind::PowerUnit,
            "engine",
            selection.engine_id.as_deref(),
        ),
        (
            VehicleComponentKind::TireSpecification,
            "tire",
            selection.tire_id.as_deref(),
        ),
    ];
    if components.iter().all(|(_, _, value)| value.is_none()) {
        return Err(ContractError::BadRequest(format!(
            "vehicle component selection for competitor '{competitor_id}' must override at least one component"
        )));
    }
    for (kind, label, component_id) in components {
        let Some(component_id) = component_id else {
            continue;
        };
        if component_id.is_empty() || component_id != component_id.trim() {
            return Err(ContractError::BadRequest(format!(
                "vehicle component selection for competitor '{competitor_id}' has non-canonical {label} id '{component_id}'"
            )));
        }
        if !profile
            .components
            .iter()
            .any(|component| component.kind == kind && component.component_id == component_id)
        {
            return Err(ContractError::BadRequest(format!(
                "vehicle component selection for competitor '{competitor_id}' references unknown {label} component '{component_id}'"
            )));
        }
    }
    Ok(())
}

fn build_signed_racing_run_attempt_authorization(
    now_ms: i64,
    state: &AppState,
    request: RacingRunAttemptAuthorizationRequestV1,
) -> Result<RacingRunAttemptAuthorizationResponseV1, ContractError> {
    let signing_key = state.signing_key.as_ref().ok_or_else(|| {
        ContractError::Unavailable("authority signing material is unavailable".to_string())
    })?;
    let prepared = prepare_racing_run(
        state,
        request.seed,
        request.input,
        Some(request.catalog_release),
        None,
        RACING_ATTEMPT_SCENARIO_ID,
    )?;
    let catalog_release = prepared
        .catalog_release
        .clone()
        .expect("dynamic Racing issuance requires a catalog release");
    let catalog = state.racing_catalog.as_ref().ok_or_else(|| {
        ContractError::Unavailable(
            "catalog-backed issuance is unavailable on this authority".to_string(),
        )
    })?;
    let instruction_profile = catalog.driver_instruction_profile().ok_or_else(|| {
        ContractError::Unavailable(
            "configured Racing catalog does not provide a driver-instruction profile".to_string(),
        )
    })?;
    let instruction_profile_identity =
        catalog
            .driver_instruction_profile_identity()
            .ok_or_else(|| {
                ContractError::Internal(
                    "configured Racing instruction profile has no resolved identity".to_string(),
                )
            })?;
    let mut competitor_ids = prepared
        .canonical_input
        .race
        .competitors
        .iter()
        .map(|competitor| competitor.id.clone())
        .collect::<Vec<_>>();
    competitor_ids.sort();
    let segment_count = resolved_segment_count(catalog, &prepared.canonical_input)?;
    let decision_envelope = RacingDriverInstructionAuthorizationV1 {
        schema_version: RacingDriverInstructionAuthorizationVersion::V1,
        authorized_input: prepared.contract.input.clone(),
        instruction_profile: instruction_profile_identity.clone(),
        allowed_modes: vec![
            RacingDrivingMode::Manage,
            RacingDrivingMode::Balanced,
            RacingDrivingMode::Attack,
        ],
        boundary_granularity: instruction_profile.boundary_granularity,
        max_events_per_session: instruction_profile.max_events_per_session,
        competitor_ids,
        lap_count: prepared.canonical_input.race.laps,
        segment_count,
    };
    decision_envelope
        .validate(
            &prepared.contract,
            instruction_profile_identity,
            instruction_profile,
        )
        .map_err(|error| ContractError::BadRequest(error.to_string()))?;
    let initial_run_id = prepared.contract.run_id().map_err(|error| {
        error!(
            ?error,
            "failed to derive initial deterministic run identity"
        );
        ContractError::Internal("failed to derive initial run identity".to_string())
    })?;
    let decision_envelope_identity = decision_envelope.artifact_identity().map_err(|error| {
        error!(?error, "failed to derive Racing decision-envelope identity");
        ContractError::Internal("failed to derive Racing decision-envelope identity".to_string())
    })?;
    let mut nonce = [0_u8; 32];
    OsRng.fill_bytes(&mut nonce);
    let authorization = RunAttemptAuthorizationV1 {
        authorization_version: RunAttemptAuthorizationVersion::V1,
        nonce: Digest::from_bytes(&nonce),
        execution_id: request.execution_id,
        subject: request.subject,
        audience: state.config.audience.clone(),
        initial_contract: prepared.contract,
        initial_run_id,
        decision_envelope: decision_envelope_identity,
        policy: state.policy_identity.clone(),
        signing_key_id: state.config.signing_key_id.clone(),
        validity: authorization_validity(now_ms, state)?,
    };
    let signing_bytes = authorization.signing_bytes().map_err(|error| {
        error!(
            ?error,
            "failed to canonicalize dynamic attempt authorization"
        );
        ContractError::Internal("failed to canonicalize dynamic attempt authorization".to_string())
    })?;
    let signed = SignedRunAttemptAuthorizationV1 {
        authorization,
        algorithm: AuthorizationSignatureAlgorithm::HmacSha256,
        signature: signing_key.sign(&signing_bytes),
    };

    Ok(RacingRunAttemptAuthorizationResponseV1 {
        signed,
        canonical_input: prepared.canonical_input,
        decision_envelope,
        catalog_release,
    })
}

fn resolved_segment_count(
    catalog: &RacingCatalogSnapshot,
    input: &RunRaceInput,
) -> Result<u32, ContractError> {
    let count = if let Some(track_profile) = &input.track_profile {
        track_profile.s.len()
    } else {
        get_circuit_with_catalog(catalog, &input.race.track_id)
            .map_err(ContractError::BadRequest)?
            .s_m
            .len()
    };
    u32::try_from(count)
        .ok()
        .filter(|count| *count > 0)
        .ok_or_else(|| ContractError::BadRequest("resolved track has no segments".to_string()))
}

fn authorization_validity(
    now_ms: i64,
    state: &AppState,
) -> Result<AuthorizationValidityV1, ContractError> {
    Ok(AuthorizationValidityV1 {
        issued_at_ms: now_ms,
        expires_at_ms: add_seconds(now_ms, state.config.simulation_contract_ttl_secs)?,
        late_submission_grace_ms: milliseconds(state.config.late_submission_grace_secs)?,
    })
}

fn resolve_data_pack(
    retained_catalog: Option<&RacingCatalogSnapshot>,
    allow_catalog_free: bool,
    requested_release: Option<CatalogReleaseIdentityV1>,
    requested_data_pack: Option<ArtifactIdentity>,
) -> Result<(ArtifactIdentity, Option<CatalogReleaseIdentityV1>), ContractError> {
    match (requested_release, requested_data_pack) {
        (Some(release), None) => {
            let catalog = retained_catalog.ok_or_else(|| {
                ContractError::Unavailable(
                    "catalog-backed issuance is unavailable on this authority".to_string(),
                )
            })?;
            catalog
                .manifest()
                .verify_release_identity(&release)
                .map_err(|error| ContractError::BadRequest(error.to_string()))?;
            Ok((
                catalog.manifest().simulation_pack.identity.clone(),
                Some(release),
            ))
        }
        (None, Some(data_pack)) if allow_catalog_free => Ok((data_pack, None)),
        (None, Some(_)) => Err(ContractError::Forbidden(
            "catalog-free issuance is disabled by authority policy".to_string(),
        )),
        (Some(_), Some(_)) => Err(ContractError::BadRequest(
            "catalog_release and data_pack are mutually exclusive".to_string(),
        )),
        (None, None) => Err(ContractError::BadRequest(
            "catalog_release or data_pack is required".to_string(),
        )),
    }
}

fn milliseconds(seconds: u64) -> Result<i64, ContractError> {
    seconds
        .checked_mul(1_000)
        .and_then(|value| i64::try_from(value).ok())
        .ok_or_else(|| ContractError::Internal("configured duration is too large".to_string()))
}

fn add_seconds(now_ms: i64, seconds: u64) -> Result<i64, ContractError> {
    now_ms.checked_add(milliseconds(seconds)?).ok_or_else(|| {
        ContractError::Internal("configured validity deadline overflowed".to_string())
    })
}

const fn greatest_common_divisor(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

fn build_signed_simulation_contract(
    now_ms: i64,
    state: &AppState,
    request: SimulationContractRequest,
) -> Result<SignedSimulationContractV1, ContractError> {
    let signing_key = state.signing_key.as_ref().ok_or_else(|| {
        ContractError::Unavailable("authority signing material is unavailable".to_string())
    })?;

    let mut category_levels = BTreeMap::new();
    for (key, value) in request.category_levels {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Err(ContractError::BadRequest(
                "category_levels keys must be non-empty strings".to_string(),
            ));
        }
        category_levels.insert(trimmed.to_string(), value);
    }

    let mut owned_upgrades = BTreeSet::new();
    for upgrade in request.owned_upgrades {
        let trimmed = upgrade.trim();
        if trimmed.is_empty() {
            continue;
        }
        owned_upgrades.insert(trimmed.to_string());
    }

    let ctx = TuningEvalContext {
        era: request.era,
        category_levels: category_levels.clone(),
        owned_upgrades: owned_upgrades.clone(),
    };
    let player_request = PlayerTuningRequest {
        parameters: request.parameters,
    };

    let canonical = state
        .tuning_policy
        .canonicalize(&ctx, &player_request)
        .map_err(|err| ContractError::BadRequest(err.to_string()))?;
    state
        .tuning_policy
        .validate_constraints(&ctx, &canonical)
        .map_err(|err| ContractError::BadRequest(err.to_string()))?;

    let derived_constraints = state
        .tuning_policy
        .derived_constraints
        .as_ref()
        .map(|constraints| {
            let mut names: Vec<String> = constraints.iter().map(|item| item.name.clone()).collect();
            names.sort();
            names
        })
        .filter(|names| !names.is_empty());

    let issued_at_ms = now_ms;
    let ttl_ms = (state
        .config
        .simulation_contract_ttl_secs
        .saturating_mul(1_000)) as i64;
    let contract = SimulationContractV1 {
        version: "SimulationContractV1".to_string(),
        policy_hash: state.policy_hash.clone(),
        issued_at_ms,
        expires_at_ms: issued_at_ms.saturating_add(ttl_ms),
        era: request.era,
        category_levels,
        owned_upgrades: owned_upgrades.into_iter().collect(),
        parameters: canonical.parameters,
        derived_constraints,
    };

    let bytes = contract.signing_bytes().map_err(|err| {
        error!(?err, "failed to serialize simulation contract payload");
        ContractError::Internal("failed to serialize contract payload".to_string())
    })?;
    let signature = signing_key.sign(&bytes);

    Ok(SignedSimulationContractV1 {
        contract,
        signature,
    })
}

fn now_ms() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    now.as_millis() as i64
}

fn load_config() -> ServiceConfig {
    ServiceConfig {
        simulation_contract_ttl_secs: parse_env_u64(
            "PITGUN_SIM_CONTRACT_TTL_SECONDS",
            DEFAULT_SIM_TTL_SECS,
        ),
        late_submission_grace_secs: parse_env_u64(
            "PITGUN_LATE_SUBMISSION_GRACE_SECONDS",
            DEFAULT_LATE_SUBMISSION_GRACE_SECS,
        ),
        allow_catalog_free: parse_env_bool("PITGUN_ALLOW_CATALOG_FREE", false),
        signing_key_id: parse_env_identifier("PITGUN_SIGNING_KEY_ID", DEFAULT_SIGNING_KEY_ID),
        audience: parse_env_identifier("PITGUN_AUTHORITY_AUDIENCE", DEFAULT_AUDIENCE),
    }
}

fn parse_env_bool(var: &str, default: bool) -> bool {
    std::env::var(var)
        .ok()
        .and_then(|value| match value.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        })
        .unwrap_or(default)
}

fn parse_env_identifier(var: &str, default: &str) -> Identifier {
    let value = std::env::var(var).unwrap_or_else(|_| default.to_string());
    value
        .parse()
        .unwrap_or_else(|error| panic!("{var} is invalid: {error}"))
}

fn parse_env_u64(var: &str, default: u64) -> u64 {
    std::env::var(var)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn load_tuning_policy(path: PathBuf) -> Result<(TuningPolicyV1, String), String> {
    let bytes = fs::read(&path).map_err(|err| format!("failed to read policy: {err}"))?;
    let policy_hash = sha256_hex(&bytes);
    let contents =
        String::from_utf8(bytes).map_err(|err| format!("policy must be valid UTF-8: {err}"))?;
    let policy =
        load_tuning_v1_from_str(&contents).map_err(|err| format!("invalid policy: {err}"))?;
    policy
        .validate_static()
        .map_err(|err| format!("policy validation failed: {err}"))?;
    Ok((policy, policy_hash))
}

fn load_racing_catalog() -> Result<Option<RacingCatalogSnapshot>, String> {
    let Some(path) = std::env::var_os("PITGUN_RACING_CATALOG_RELEASE_DIR") else {
        return Ok(None);
    };
    RacingCatalogSnapshot::from_release_dir(PathBuf::from(path))
        .map(Some)
        .map_err(|error| format!("failed to load Racing catalog release: {error}"))
}

fn load_racing_model() -> Result<ArtifactIdentity, String> {
    let version = std::env::var("PITGUN_RACING_MODEL_VERSION")
        .unwrap_or_else(|_| DEFAULT_RACING_MODEL_VERSION.to_owned());
    racing_model_identity_for_version(&version)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex::encode(digest)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let log_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(log_filter).init();

    let config = load_config();
    let signing_key = match SigningKey::from_env_or_file() {
        Ok(key) => Some(key),
        Err(err) => {
            error!(?err, "signing secret unavailable; /readyz will report 503");
            None
        }
    };
    let policy_path = default_policy_path();
    let (tuning_policy, policy_hash) = load_tuning_policy(policy_path.clone()).map_err(|err| {
        format!(
            "failed to load game tuning policy at {}: {err}",
            policy_path.display()
        )
    })?;
    let policy_bytes = fs::read(&policy_path)?;
    let policy_identity = ArtifactIdentity {
        id: "pitgun.racing.tuning"
            .parse()
            .expect("static Racing policy identifier"),
        version: "1.0.0".parse().expect("static Racing policy version"),
        digest: Digest::from_bytes(&policy_bytes),
    };
    let racing_model = load_racing_model()?;
    let racing_catalog = load_racing_catalog()?;
    if let Some(catalog) = &racing_catalog {
        catalog
            .manifest()
            .compatibility
            .validate_for(&racing_model, ContractVersion::V1)
            .map_err(|error| format!("configured Racing model/catalog pair is invalid: {error}"))?;
    }

    // Operator-owned paths only. Keep old defaults and identities; an unknown
    // request still reaches strict manifest validation against the primary.
    let mut retained_catalogs = Vec::new();
    if let Some(paths) = std::env::var_os("PITGUN_RACING_RETAINED_CATALOG_RELEASE_DIRS") {
        for path in std::env::split_paths(&paths) {
            let catalog = RacingCatalogSnapshot::from_release_dir(path)?;
            catalog
                .manifest()
                .compatibility
                .validate_for(&racing_model, ContractVersion::V1)?;
            if racing_catalog.iter().chain(&retained_catalogs).any(
                |existing: &RacingCatalogSnapshot| {
                    existing.release_identity() == catalog.release_identity()
                },
            ) {
                return Err("duplicate configured Racing catalog identity".into());
            }
            retained_catalogs.push(catalog);
        }
    }
    let service_catalog = match std::env::var_os("PITGUN_RACING_SERVICE_CATALOG_RELEASE_DIR") {
        Some(path) => {
            let catalog = RacingCatalogSnapshot::from_release_dir(PathBuf::from(path))?;
            let service_model = if catalog.qualified_career_profile_bytes().is_some() {
                pitgun_racing_simulator::qualified_career::service_model_identity_for(&catalog)?
            } else {
                pitgun_racing_simulator::racing_model_v3_component_candidate_identity()
            };
            catalog
                .manifest()
                .compatibility
                .validate_for(&service_model, ContractVersion::V1)?;
            Some(catalog)
        }
        None => None,
    };
    let service_runtime = std::env::var("PITGUN_RACING_SERVICE_WASM_DIGEST")
        .ok()
        .map(|s| s.parse::<Digest>())
        .transpose()?;

    let service_admitted_runtimes = service_admitted_runtimes(
        std::env::var("PITGUN_RACING_SERVICE_ADMITTED_WASM_DIGESTS")
            .ok()
            .as_deref(),
        service_runtime,
    )?;
    let service_power_runtime = std::env::var("PITGUN_RACING_POWER_TELEMETRY_WASM_DIGEST")
        .ok()
        .map(|s| s.parse::<Digest>())
        .transpose()?;
    if let Some(digest) = service_power_runtime
        && (service_catalog.is_none()
            || (Some(digest) != service_runtime && !service_admitted_runtimes.contains(&digest)))
    {
        return Err(
            "power telemetry runtime must be explicitly admitted with a service catalog".into(),
        );
    }
    let app_state = AppState {
        signing_key,
        tuning_policy,
        policy_hash,
        policy_identity,
        racing_model,
        racing_catalog,
        retained_catalogs,
        config,
        service_catalog,
        service_runtime,
        service_admitted_runtimes,
        service_power_runtime,
    };

    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/v1/config/validate", post(deprecated_validate_config))
        .route("/v1/contracts/simulation", post(create_simulation_contract))
        .route(
            "/v1/authorizations/racing",
            post(create_racing_run_authorization),
        )
        .route(
            "/v1/authorizations/racing/attempts",
            post(create_racing_run_attempt_authorization),
        )
        .route(
            "/v1/authorizations/racing/services",
            post(create_racing_service_authorization).layer(DefaultBodyLimit::max(1024 * 1024)),
        )
        .route(
            "/v1/authorizations/racing/services/readyz",
            get(service_readyz),
        )
        .with_state(Arc::new(app_state));

    let bind_addr =
        std::env::var("PITGUN_AUTHORITY_BIND").unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_string());
    let addr: SocketAddr = bind_addr
        .parse()
        .map_err(|err| format!("invalid PITGUN_CONFIGD_BIND: {err}"))?;

    let listener = TcpListener::bind(addr).await?;

    info!("pitgun-authority listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pitgun_racing_contract::{
        CompetitorSpec, RaceInput, TuningSpec, VehicleComponentSelectionV1,
        VehicleComponentSelectionVersion,
    };
    use pitgun_racing_simulator::PitStrategyConfig;
    use serde_json::json;
    mod service_control;

    fn test_state() -> AppState {
        test_state_for("1.0.0", "v1.0.0")
    }

    fn test_state_for(model_version: &str, catalog_version: &str) -> AppState {
        let policy_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../policies/gametuning.v1.yaml");
        let policy_bytes = fs::read(&policy_path).expect("policy bytes");
        let (tuning_policy, policy_hash) =
            load_tuning_policy(policy_path).expect("policy should load");
        let catalog_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../catalogs/racing")
            .join(catalog_version);

        AppState {
            signing_key: Some(
                SigningKey::from_secret(b"unit-test-secret").expect("secret should be valid"),
            ),
            tuning_policy,
            policy_hash,
            policy_identity: ArtifactIdentity {
                id: "pitgun.racing.tuning".parse().expect("policy id"),
                version: "1.0.0".parse().expect("policy version"),
                digest: Digest::from_bytes(&policy_bytes),
            },
            racing_model: racing_model_identity_for_version(model_version)
                .expect("supported test model"),
            racing_catalog: Some(
                RacingCatalogSnapshot::from_release_dir(catalog_path)
                    .expect("Racing catalog should load"),
            ),
            retained_catalogs: Vec::new(),
            service_catalog: None,
            service_runtime: None,
            service_admitted_runtimes: Vec::new(),
            service_power_runtime: None,
            config: ServiceConfig {
                simulation_contract_ttl_secs: 300,
                late_submission_grace_secs: 900,
                allow_catalog_free: true,
                signing_key_id: "staging-2026-07".parse().expect("key id"),
                audience: "pitgun.verifier".parse().expect("audience"),
            },
        }
    }

    fn base_request(parameters: JsonValue) -> SimulationContractRequest {
        SimulationContractRequest {
            era: 3,
            category_levels: BTreeMap::from([("budget_lvl".to_string(), 100)]),
            owned_upgrades: Vec::new(),
            parameters,
        }
    }

    fn racing_request(state: &AppState) -> RacingRunAuthorizationRequestV1 {
        RacingRunAuthorizationRequestV1 {
            subject: "398105f6-2f4b-4874-9a1f-0f3aa1ee9d05"
                .parse()
                .expect("subject"),
            seed: Seed::new(42),
            input: RunRaceInput {
                vehicle_id: Some("f1_2026".to_string()),
                pit_strategy: Some(PitStrategyConfig {
                    player_pit_laps: vec![25],
                    pit_loss_ms: None,
                }),
                ..RunRaceInput::new(
                    RaceInput {
                        track_id: "LASVEGAS".to_string(),
                        laps: 50,
                        competitors: vec![CompetitorSpec {
                            id: "player".to_string(),
                            driver_id: Some("default".to_string()),
                            name: "Player".to_string(),
                            team_id: "team".to_string(),
                            is_player: true,
                            tuning: TuningSpec {
                                engine_points: 25.0,
                                cooling_points: 25.0,
                                aero_points: 25.0,
                                chassis_points: 25.0,
                                downforce_slider: 0.5,
                                gear_ratio_slider: 0.5,
                            },
                            budget_cap: 100.0,
                            stint_strategy: None,
                        }],
                    },
                    6,
                    20.0,
                )
            },
            catalog_release: Some(
                state
                    .racing_catalog
                    .as_ref()
                    .expect("catalog")
                    .release_identity()
                    .clone(),
            ),
            data_pack: None,
        }
    }

    fn racing_attempt_request(state: &AppState) -> RacingRunAttemptAuthorizationRequestV1 {
        let request = racing_request(state);
        RacingRunAttemptAuthorizationRequestV1 {
            subject: request.subject,
            execution_id: "018f3b78-7e9a-7d20-a5e1-4ed92f02a591"
                .parse()
                .expect("execution id"),
            seed: request.seed,
            input: request.input,
            catalog_release: request.catalog_release.expect("catalog release"),
        }
    }

    #[test]
    fn retained_release_admits_new_fp_and_attempt_without_relabelling_primary() {
        let mut state = test_state_for("0.14.0", "v1.8.0");
        let retained = RacingCatalogSnapshot::from_release_dir(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalogs/racing/v1.8.1"),
        )
        .unwrap();
        let identity = retained.release_identity().clone();
        state.retained_catalogs.push(retained);
        for release in [
            state
                .racing_catalog
                .as_ref()
                .unwrap()
                .release_identity()
                .clone(),
            identity.clone(),
        ] {
            let mut fp = racing_request(&state);
            fp.catalog_release = Some(release.clone());
            let signed = build_signed_racing_run_authorization(1_000, &state, fp).unwrap();
            assert_eq!(signed.catalog_release.as_ref(), Some(&release));
            let mut attempt = racing_attempt_request(&state);
            attempt.catalog_release = release.clone();
            let signed =
                build_signed_racing_run_attempt_authorization(1_000, &state, attempt).unwrap();
            assert_eq!(signed.catalog_release, release);
        }
        let mut wrong = identity;
        wrong.manifest_digest = Digest::from_bytes(b"unknown manifest");
        let mut request = racing_request(&state);
        request.catalog_release = Some(wrong);
        assert!(matches!(
            build_signed_racing_run_authorization(1_000, &state, request),
            Err(ContractError::BadRequest(_))
        ));
        assert_eq!(
            state
                .racing_catalog
                .as_ref()
                .unwrap()
                .release_identity()
                .version
                .to_string(),
            "1.8.0"
        );
    }

    #[test]
    fn service_admission_preserves_primary_and_retained_catalog_models() {
        let mut state = test_state_for("0.14.0", "v1.8.1");
        let load = |version: &str| {
            RacingCatalogSnapshot::from_release_dir(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../catalogs/racing")
                    .join(version),
            )
            .unwrap()
        };
        let old = load("v1.8.1");
        let old_release = old.release_identity().clone();
        state.retained_catalogs.push(old);
        state.service_catalog = Some(load("v1.10.7"));
        let primary_release = state
            .service_catalog
            .as_ref()
            .unwrap()
            .release_identity()
            .clone();
        let new_runtime: Digest =
            "sha256:f22314c7e3f5dde8f8e126cbc76fea3b4f3083c27d8e9b7c0055eefe988e6535"
                .parse()
                .unwrap();
        state.service_runtime = Some(new_runtime);
        let old_runtimes: Vec<Digest> = [
            "sha256:07f5bd5c16502c7b4efc77211957c99dd360e31bf481f8ed0385c6abcf86b92f",
            "sha256:9af4de2faa031c589dea4d1e8a967a287be44ecdc411f97ea8e8c40282925fa5",
        ]
        .into_iter()
        .map(|s| s.parse().unwrap())
        .collect();
        state.service_admitted_runtimes = old_runtimes.clone();
        let fixture: JsonValue = serde_json::from_str(include_str!(
            "../../../crates/pitgun-racing-simulator/fixtures/control/monza-five-laps.json"
        ))
        .unwrap();
        let mut old_input: RunRaceInput = serde_json::from_value(fixture["input"].clone()).unwrap();
        old_input.era = 3;
        old_input.hz = 5.0;
        let make_request = |input, release, runtime| RacingServiceAuthorizationRequestV1 {
            subject: "test.retained-service".parse().unwrap(),
            execution_id: "018f3b78-7e9a-7d20-a5e1-4ed92f02a591".parse().unwrap(),
            seed: Seed::new(7),
            input,
            catalog_release: release,
            runtime_digest: Some(runtime),
        };
        for runtime in old_runtimes {
            let response = build_signed_racing_service_authorization(
                1_000,
                &state,
                make_request(old_input.clone(), old_release.clone(), runtime),
            )
            .unwrap();
            assert_eq!(response.catalog_release, old_release);
            assert_eq!(response.decision_envelope.runtime_digest, runtime);
            assert_eq!(
                response.signed.authorization.initial_contract.model,
                pitgun_racing_simulator::racing_model_v3_component_candidate_identity()
            );
        }
        let mut primary_input = old_input.clone();
        primary_input.race.track_id = "MONZA".into();
        primary_input.vehicle_id = Some("classic_v8_1960".into());
        primary_input.era = 1;
        primary_input.race.competitors[0].driver_id = Some("balanced_reference".into());
        primary_input.race.competitors[0].budget_cap = 10.0;
        primary_input.race.competitors[0].tuning.engine_points = 3.0;
        primary_input.race.competitors[0].tuning.cooling_points = 1.0;
        primary_input.race.competitors[0].tuning.chassis_points = 3.0;
        primary_input.race.competitors[0].tuning.aero_points = 3.0;
        let primary = build_signed_racing_service_authorization(
            1_000,
            &state,
            make_request(primary_input, primary_release.clone(), new_runtime),
        )
        .unwrap();
        assert_eq!(primary.catalog_release, primary_release);
        assert_eq!(
            primary.signed.authorization.initial_contract.model,
            pitgun_racing_simulator::qualified_career::five_era_model_identity()
        );
        let mut unknown = old_release.clone();
        unknown.manifest_digest = Digest::from_bytes(b"unknown manifest");
        assert!(matches!(
            build_signed_racing_service_authorization(
                1_000,
                &state,
                make_request(old_input.clone(), unknown, new_runtime)
            ),
            Err(ContractError::BadRequest(_))
        ));
        assert!(matches!(
            build_signed_racing_service_authorization(
                1_000,
                &state,
                make_request(
                    old_input,
                    old_release,
                    Digest::from_bytes(b"unknown runtime")
                )
            ),
            Err(ContractError::BadRequest(_))
        ));
        assert_eq!(
            state.service_catalog.as_ref().unwrap().release_identity(),
            &primary_release
        );
    }

    #[test]
    fn published_racing_model_rejects_component_selection_before_signing() {
        let state = test_state_for("0.10.0", "v1.5.0");
        let mut request = racing_request(&state);
        request.input.competitor_vehicle_components.insert(
            "player".to_string(),
            VehicleComponentSelectionV1 {
                schema_version: VehicleComponentSelectionVersion::V1,
                aero_id: Some("none".to_string()),
                chassis_id: None,
                engine_id: None,
                tire_id: None,
            },
        );

        let error = build_signed_racing_run_authorization(1_000, &state, request)
            .expect_err("current published model must reject new component semantics");
        assert!(matches!(
            error,
            ContractError::BadRequest(message)
                if message.contains("does not support vehicle component selection")
        ));
    }

    #[test]
    fn component_aware_racing_attempt_authorizes_governed_vehicle_composition() {
        let state = test_state_for("0.14.0", "v1.8.0");
        let mut request = racing_attempt_request(&state);
        request.input.race.competitors[0].driver_id = Some("balanced_reference".to_string());
        request.input.competitor_vehicle_components.insert(
            "player".to_string(),
            VehicleComponentSelectionV1 {
                schema_version: VehicleComponentSelectionVersion::V1,
                aero_id: Some("basic".to_string()),
                chassis_id: Some("default".to_string()),
                engine_id: Some("v8_1970".to_string()),
                tire_id: Some("medium".to_string()),
            },
        );

        let response =
            build_signed_racing_run_attempt_authorization(1_710_000_000_000, &state, request)
                .expect("component-aware catalog must govern the requested composition");

        assert_eq!(
            response
                .canonical_input
                .competitor_vehicle_components
                .get("player")
                .and_then(|selection| selection.aero_id.as_deref()),
            Some("basic")
        );
    }

    #[test]
    fn component_aware_racing_attempt_rejects_unknown_catalog_component() {
        let state = test_state_for("0.14.0", "v1.8.0");
        let mut request = racing_attempt_request(&state);
        request.input.competitor_vehicle_components.insert(
            "player".to_string(),
            VehicleComponentSelectionV1 {
                schema_version: VehicleComponentSelectionVersion::V1,
                aero_id: Some("unpublished-aero".to_string()),
                chassis_id: None,
                engine_id: None,
                tire_id: None,
            },
        );

        let error =
            build_signed_racing_run_attempt_authorization(1_710_000_000_000, &state, request)
                .expect_err("Authority must not sign an unknown catalog component");

        assert!(matches!(
            error,
            ContractError::BadRequest(message)
                if message.contains("unknown aero component 'unpublished-aero'")
        ));
    }

    #[test]
    fn component_aware_racing_attempt_rejects_unknown_competitor_subject() {
        let state = test_state_for("0.14.0", "v1.8.0");
        let mut request = racing_attempt_request(&state);
        request.input.competitor_vehicle_components.insert(
            "ghost".to_string(),
            VehicleComponentSelectionV1 {
                schema_version: VehicleComponentSelectionVersion::V1,
                aero_id: Some("basic".to_string()),
                chassis_id: None,
                engine_id: None,
                tire_id: None,
            },
        );

        let error =
            build_signed_racing_run_attempt_authorization(1_710_000_000_000, &state, request)
                .expect_err(
                    "Authority must not sign a component selection for an unknown competitor",
                );

        assert!(matches!(
            error,
            ContractError::BadRequest(message)
                if message.contains("unknown competitor 'ghost'")
        ));
    }

    #[test]
    fn unlock_rejection_is_bad_request() {
        let state = test_state();
        let mut request = base_request(json!({
            "gameplay": {
                "engine_points": 10.0
            }
        }));
        request.era = 0;

        let err = build_signed_simulation_contract(1_710_000_000_000, &state, request)
            .expect_err("should reject");
        match err {
            ContractError::BadRequest(message) => {
                assert!(message.contains("unlock condition not met"));
            }
            ContractError::Forbidden(message) => panic!("unexpected forbidden error: {message}"),
            ContractError::Unavailable(message) => {
                panic!("unexpected unavailable error: {message}")
            }
            ContractError::Internal(message) => panic!("unexpected internal error: {message}"),
        }
    }

    #[test]
    fn constraint_violation_is_bad_request() {
        let state = test_state();
        let request = base_request(json!({
            "gameplay": {
                "aero_points": 30.0,
                "chassis_points": 30.0,
                "cooling_points": 30.0,
                "engine_points": 30.0
            }
        }));

        let err = build_signed_simulation_contract(1_710_000_000_000, &state, request)
            .expect_err("should reject");
        match err {
            ContractError::BadRequest(message) => {
                assert!(message.contains("Gameplay setup exceeds available budget."));
            }
            ContractError::Forbidden(message) => panic!("unexpected forbidden error: {message}"),
            ContractError::Unavailable(message) => {
                panic!("unexpected unavailable error: {message}")
            }
            ContractError::Internal(message) => panic!("unexpected internal error: {message}"),
        }
    }

    #[test]
    fn happy_path_returns_signature() {
        let state = test_state();
        let request = base_request(json!({
            "gameplay": {
                "aero_points": 25.0,
                "chassis_points": 25.0,
                "cooling_points": 25.0,
                "engine_points": 25.0,
                "downforce_slider": 0.5,
                "gear_ratio_slider": 0.5
            }
        }));

        let response = build_signed_simulation_contract(1_710_000_000_000, &state, request)
            .expect("should succeed");
        assert!(!response.signature.is_empty());
        assert_eq!(response.contract.version, "SimulationContractV1");
        assert_eq!(response.contract.policy_hash, state.policy_hash);
        let bytes = response
            .contract
            .signing_bytes()
            .expect("payload should serialize");
        let key = SigningKey::from_secret(b"unit-test-secret").expect("secret should be valid");
        assert!(key.verify(&bytes, &response.signature));
    }

    #[test]
    fn racing_authorization_binds_catalog_policy_and_canonical_input() {
        let state = test_state();
        let response = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("Racing authorization");
        let authorization = &response.signed.authorization;
        let catalog = state.racing_catalog.as_ref().expect("catalog");

        assert_eq!(
            authorization.contract.data_pack,
            catalog.manifest().simulation_pack.identity
        );
        assert_eq!(authorization.policy, state.policy_identity);
        assert_eq!(
            authorization.contract.input.digest,
            canonical_json_digest(&response.canonical_input).expect("canonical input")
        );
        assert_eq!(
            response.catalog_release.as_ref(),
            Some(catalog.release_identity())
        );
        let bytes = authorization.signing_bytes().expect("signing bytes");
        let key = SigningKey::from_secret(b"unit-test-secret").expect("key");
        assert!(key.verify(&bytes, &response.signed.signature));
    }

    #[test]
    fn dynamic_racing_attempt_is_derived_from_catalog_and_canonical_session() {
        let state = test_state_for("0.11.0", "v1.7.0");
        let mut request = racing_attempt_request(&state);
        request.input.track_profile = Some(pitgun_racing_simulator::SolverTrackProfile {
            s: vec![0.0, 100.0, 200.0, 300.0],
            x: vec![0.0, 100.0, 200.0, 300.0],
            y: vec![0.0, 0.0, 0.0, 0.0],
            z: vec![0.0, 1.0, 2.0, 3.0],
        });
        let response =
            build_signed_racing_run_attempt_authorization(1_710_000_000_000, &state, request)
                .expect("dynamic Racing authorization");
        let catalog = state.racing_catalog.as_ref().expect("catalog");
        let instruction_profile = catalog
            .driver_instruction_profile()
            .expect("instruction profile");
        let instruction_profile_identity = catalog
            .driver_instruction_profile_identity()
            .expect("instruction profile identity");
        let authorization = &response.signed.authorization;

        assert_eq!(response.catalog_release, *catalog.release_identity());
        assert_eq!(
            authorization.initial_contract.input.digest,
            canonical_json_digest(&response.canonical_input).expect("canonical input")
        );
        assert_eq!(
            authorization.initial_contract.scenario.id.as_str(),
            RACING_ATTEMPT_SCENARIO_ID
        );
        assert_eq!(
            authorization.initial_contract.data_pack,
            catalog.manifest().simulation_pack.identity
        );
        assert_eq!(
            authorization.initial_run_id,
            authorization
                .initial_contract
                .run_id()
                .expect("initial run id")
        );
        assert_eq!(response.decision_envelope.competitor_ids, ["player"]);
        assert_eq!(response.decision_envelope.lap_count, 50);
        assert_eq!(response.decision_envelope.segment_count, 4);
        assert_eq!(
            response.decision_envelope.allowed_modes,
            [
                RacingDrivingMode::Manage,
                RacingDrivingMode::Balanced,
                RacingDrivingMode::Attack,
            ]
        );
        assert_eq!(
            response.decision_envelope.max_events_per_session,
            instruction_profile.max_events_per_session
        );
        assert_eq!(
            response.decision_envelope.instruction_profile,
            *instruction_profile_identity
        );
        assert_eq!(
            authorization.decision_envelope,
            response
                .decision_envelope
                .artifact_identity()
                .expect("decision-envelope identity")
        );
        response
            .decision_envelope
            .validate_attempt_authorization(
                authorization,
                instruction_profile_identity,
                instruction_profile,
            )
            .expect("valid Racing dynamic boundary");
        let signing_bytes = authorization.signing_bytes().expect("signing bytes");
        let key = SigningKey::from_secret(b"unit-test-secret").expect("key");
        assert!(key.verify(&signing_bytes, &response.signed.signature));
    }

    #[test]
    fn dynamic_racing_attempt_uses_catalog_track_when_input_has_no_profile() {
        let state = test_state_for("0.11.0", "v1.7.0");
        let response = build_signed_racing_run_attempt_authorization(
            1_710_000_000_000,
            &state,
            racing_attempt_request(&state),
        )
        .expect("dynamic Racing authorization");
        let expected = get_circuit_with_catalog(
            state.racing_catalog.as_ref().expect("catalog"),
            &response.canonical_input.race.track_id,
        )
        .expect("catalog circuit")
        .s_m
        .len();

        assert_eq!(
            usize::try_from(response.decision_envelope.segment_count)
                .expect("portable segment count"),
            expected
        );
    }

    #[test]
    fn dynamic_racing_attempt_fails_closed_without_governed_catalog_profile() {
        let state = test_state_for("0.11.0", "v1.6.0");
        let error = build_signed_racing_run_attempt_authorization(
            1_710_000_000_000,
            &state,
            racing_attempt_request(&state),
        )
        .expect_err("historical catalog must not gain an implicit profile");

        assert!(matches!(
            error,
            ContractError::Unavailable(message)
                if message.contains("does not provide a driver-instruction profile")
        ));
    }

    #[test]
    fn dynamic_racing_attempt_rejects_an_empty_competitor_scope() {
        let state = test_state_for("0.11.0", "v1.7.0");
        let mut request = racing_attempt_request(&state);
        request.input.race.competitors.clear();
        let error =
            build_signed_racing_run_attempt_authorization(1_710_000_000_000, &state, request)
                .expect_err("dynamic attempt needs an explicit competitor scope");

        assert!(matches!(
            error,
            ContractError::BadRequest(message)
                if message.contains("must identify its competitors")
        ));
    }

    #[test]
    fn racing_v2_authorization_binds_the_exact_model_and_catalog() {
        let state = test_state_for("2.0.0", "v1.2.0");
        let response = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("Racing V2 authorization");

        assert_eq!(
            response.signed.authorization.contract.model,
            state.racing_model
        );
        assert_eq!(
            response.signed.authorization.contract.data_pack,
            state
                .racing_catalog
                .as_ref()
                .expect("catalog")
                .manifest()
                .simulation_pack
                .identity
        );
    }

    #[test]
    fn racing_v2_authorization_accepts_catalog_1_3_opponent_policy() {
        let state = test_state_for("2.0.0", "v1.3.0");
        let response = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("Racing Catalog 1.3 authorization");

        assert_eq!(
            response.catalog_release.as_ref(),
            Some(
                state
                    .racing_catalog
                    .as_ref()
                    .expect("catalog")
                    .release_identity()
            )
        );
        assert_eq!(
            response
                .signed
                .authorization
                .contract
                .model
                .version
                .to_string(),
            "2.0.0"
        );
        assert_eq!(
            response
                .signed
                .authorization
                .contract
                .data_pack
                .version
                .to_string(),
            "1.3.0"
        );
    }

    #[test]
    fn racing_v2_authorization_transitively_binds_catalog_1_4_parameters() {
        let state = test_state_for("2.0.0", "v1.4.0");
        let response = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("Racing Catalog 1.4 authorization");
        let catalog = state.racing_catalog.as_ref().expect("catalog");
        let parameters = catalog
            .model_parameters_identity()
            .expect("parameter identity");

        assert_eq!(
            response.signed.authorization.contract.data_pack,
            catalog.manifest().simulation_pack.identity
        );
        assert_eq!(
            response.catalog_release.as_ref(),
            Some(catalog.release_identity())
        );
        assert_eq!(
            parameters.id.as_str(),
            "pitgun.racing.model-parameters.v2-compatibility"
        );
        assert_eq!(
            parameters.digest.to_string(),
            "sha256:89c0da5b058cf51b43953d0d31fe2e0f61f3c7038f9149e2fa59ad92c930ef71"
        );
    }

    #[test]
    fn racing_v3_thermal_authorization_binds_the_exact_candidate_catalog() {
        let state = test_state_for("0.10.0", "v1.5.0");
        let response = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("Racing Model V3 thermal authorization");
        let catalog = state.racing_catalog.as_ref().expect("catalog");

        assert_eq!(
            response.signed.authorization.contract.model,
            state.racing_model
        );
        assert_eq!(
            response.signed.authorization.contract.data_pack,
            catalog.manifest().simulation_pack.identity
        );
        assert_eq!(
            response.catalog_release.as_ref(),
            Some(catalog.release_identity())
        );
        assert_eq!(
            catalog
                .thermal_family_profile_identity()
                .expect("thermal-family profile")
                .digest
                .to_string(),
            "sha256:8aefd230da307e3439eef115fbfcd1117c8a8bbb1128c2c4b00138d6026f2f57"
        );
    }

    #[test]
    fn identical_semantic_requests_share_run_id_but_not_nonce() {
        let state = test_state();
        let first = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("first authorization");
        let second = build_signed_racing_run_authorization(
            1_710_000_000_000,
            &state,
            racing_request(&state),
        )
        .expect("second authorization");

        assert_eq!(
            first.signed.authorization.run_id,
            second.signed.authorization.run_id
        );
        assert_ne!(
            first.signed.authorization.nonce,
            second.signed.authorization.nonce
        );
    }

    #[test]
    fn catalog_free_issuance_uses_the_explicit_data_pack() {
        let state = test_state();
        let mut request = racing_request(&state);
        request.catalog_release = None;
        request.data_pack = Some(ArtifactIdentity {
            id: "customer.private-pack".parse().expect("pack id"),
            version: "2.1.0".parse().expect("pack version"),
            digest: Digest::from_bytes(b"private data pack"),
        });

        let response = build_signed_racing_run_authorization(1_710_000_000_000, &state, request)
            .expect("catalog-free authorization");

        assert_eq!(
            response
                .signed
                .authorization
                .contract
                .data_pack
                .id
                .to_string(),
            "customer.private-pack"
        );
        assert!(response.catalog_release.is_none());
    }

    #[test]
    fn malformed_catalog_selection_fails_closed() {
        let state = test_state();
        let mut request = racing_request(&state);
        request.data_pack = Some(ArtifactIdentity {
            id: "customer.private-pack".parse().expect("pack id"),
            version: "1.0.0".parse().expect("pack version"),
            digest: Digest::from_bytes(b"private data pack"),
        });

        let error = build_signed_racing_run_authorization(1_710_000_000_000, &state, request)
            .expect_err("ambiguous selection must fail");
        assert!(matches!(error, ContractError::BadRequest(_)));
    }

    #[test]
    fn catalog_free_issuance_requires_server_authorization() {
        let mut state = test_state();
        state.config.allow_catalog_free = false;
        let mut request = racing_request(&state);
        request.catalog_release = None;
        request.data_pack = Some(ArtifactIdentity {
            id: "customer.private-pack".parse().expect("pack id"),
            version: "1.0.0".parse().expect("pack version"),
            digest: Digest::from_bytes(b"private data pack"),
        });

        let error = build_signed_racing_run_authorization(1_710_000_000_000, &state, request)
            .expect_err("disabled catalog-free issuance must fail");
        assert!(matches!(error, ContractError::Forbidden(_)));
    }

    #[tokio::test]
    async fn legacy_validate_returns_gone() {
        let (status, Json(body)) = deprecated_validate_config().await;
        assert_eq!(status, StatusCode::GONE);
        assert_eq!(body.error, "deprecated");
        assert_eq!(
            body.details,
            "/v1/config/validate has been removed; use /v1/contracts/simulation"
        );
    }
}
