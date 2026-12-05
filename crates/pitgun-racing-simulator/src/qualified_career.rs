//! Explicit I/II bridge from the frozen native candidate to incremental Racing.
//! Catalog resources select the physics. No coefficient, seed or pace fitting here.
use crate::thermal_career::{ThermalCareerPolicyV1, resolve_thermal_career_v1};
use crate::thermal_driver::{
    ThermalDriverPolicyV1, apply_thermal_driver_v1, resolve_thermal_driver_resource_v1,
};
use crate::tire_performance::{TirePerformanceProfileV1, compile_tire_performance_v1};
use crate::*;
use pitgun_contract::Digest;
use pitgun_racing_solver::lap_boundary::{
    BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1,
};

const VALIDATED_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.3/simulation/qualified-career/profile-v1.json"
));

const FIVE_ERA_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.7/simulation/qualified-career/profile-v1.json"
));

const HYBRID_ERA_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.6/simulation/qualified-career/profile-v1.json"
));

const FOUR_ERA_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.5/simulation/qualified-career/profile-v1.json"
));

const EARLY_ENERGY_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.4/simulation/qualified-career/profile-v1.json"
));

const THREE_COMPOUND_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.2/simulation/qualified-career/profile-v1.json"
));

const PROFILE_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.1/simulation/qualified-career/profile-v1.json"
));

#[derive(Clone, Deserialize)]
pub struct QualifiedCareerProfile {
    pub schema_version: String,
    pub source_policy_digest: Digest,
    #[serde(default)]
    pub preparation_basis: Option<String>,
    pub supported_eras: Vec<i32>,
    pub base_vehicle_id: String,
    pub initial_fuel_mass_kg: f64,
    #[serde(default)]
    pub energy_hardware: Option<QualifiedEnergyHardwareV1>,
    #[serde(default)]
    pub hybrid_hardware: Option<crate::hybrid_hardware::RacingHybridHardwarePolicyV1>,
    #[serde(default)]
    pub hybrid_bindings_by_engine: BTreeMap<String, String>,
    #[serde(default)]
    pub hybrid_telemetry_v1: bool,
    #[serde(default)]
    pub portable_math_v1: bool,
    pub thermal: ThermalCareerPolicyV1,
    pub tires: TirePerformanceProfileV1,
    #[serde(default)]
    pub tire_operating: Option<crate::tire_operating::TireOperatingPolicyV1>,
    #[serde(default)]
    pub tire_operating_by_era: BTreeMap<String, crate::tire_operating::TireOperatingPolicyV1>,
    pub roster: BTreeMap<String, QualifiedPerson>,
    pub contexts: Vec<QualifiedContext>,
    pub derating_events: physical_events::DeratingEventPolicyV1,
    pub tire_events: tire_events::TireWindowPolicyV2,
    pub installed_component_baseline_by_era: BTreeMap<String, QualifiedComponents>,
}
#[derive(Clone, Deserialize)]
pub struct QualifiedPerson {
    pub name: String,
    pub resource: RacingDriverResourceV2,
    pub mode: RacingDrivingMode,
}
#[derive(Clone, Deserialize)]
pub struct QualifiedContext {
    pub era: i32,
    pub circuit: String,
    pub cases: Vec<QualifiedPreparation>,
    #[serde(default)]
    pub allocation_projection: Option<String>,
}
#[derive(Clone, Deserialize)]
pub struct QualifiedPreparation {
    pub actor: String,
    pub allocation: [u16; 4],
    pub budget: u16,
    pub gear: f64,
    pub downforce: f64,
    pub strategy: CompetitorStintStrategy,
}
#[derive(Clone, Deserialize)]
pub struct QualifiedComponents {
    pub engine_id: String,
    pub offsets: [u16; 4],
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualifiedEngineEnergyV1 {
    pub energy_revision: String,
    pub radiator_revision: String,
}

/// Trusted catalog hardware; no player-supplied efficiency or radiator coefficient.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualifiedEnergyHardwareV1 {
    pub schema_version: String,
    pub energy: crate::energy_supply::RacingEnergySupplyPolicyV1,
    pub cooling: crate::cooling_hardware::RacingCoolingHardwarePolicyV1,
    pub initial_fuel_kg_by_era: BTreeMap<String, f64>,
    #[serde(default)]
    pub initial_fuel_kg_by_player_engine_by_era: BTreeMap<String, BTreeMap<String, f64>>,
    pub engines: BTreeMap<String, QualifiedEngineEnergyV1>,
    #[serde(default)]
    pub engine_bindings_by_era: BTreeMap<String, BTreeMap<String, QualifiedEngineEnergyV1>>,
}

impl QualifiedEnergyHardwareV1 {
    fn validate(&self) -> Result<(), String> {
        self.energy.validate()?;
        self.cooling.validate()?;
        let eras: Vec<_> = self
            .initial_fuel_kg_by_era
            .keys()
            .map(String::as_str)
            .collect();
        let engines: Vec<_> = self.engines.keys().map(String::as_str).collect();
        let hybrid = eras == ["1", "2", "3", "4", "5"];
        let extended = hybrid || eras == ["1", "2", "3", "4"];
        if self.schema_version != "pitgun.racing-qualified-energy/v1"
            || (!extended && eras != ["1", "2"])
            || self
                .initial_fuel_kg_by_era
                .values()
                .any(|x| !x.is_finite() || !(1. ..=500.).contains(x))
            || engines
                != if hybrid {
                    vec!["v6t", "v6t_hybrid", "v8_1960", "v8_1970"]
                } else if extended {
                    vec!["v6t", "v8_1960", "v8_1970"]
                } else {
                    vec!["v8_1960", "v8_1970"]
                }
            || (!extended && !self.engine_bindings_by_era.is_empty())
            || self
                .engine_bindings_by_era
                .keys()
                .any(|e| !self.initial_fuel_kg_by_era.contains_key(e))
        {
            return Err("energy schema/charge/hardware scope mismatch".into());
        }
        for (era, bindings) in &self.initial_fuel_kg_by_player_engine_by_era {
            if !hybrid
                || era != "5"
                || bindings.len() != 4
                || bindings.iter().any(|(id, kg)| {
                    !self.engines.contains_key(id) || !kg.is_finite() || !(1. ..=500.).contains(kg)
                })
            {
                return Err("invalid installed-engine common charge binding".into());
            }
        }
        for (engine, binding) in self
            .engines
            .iter()
            .chain(self.engine_bindings_by_era.values().flat_map(|v| v.iter()))
        {
            if !self.engines.contains_key(engine) {
                return Err("unregistered installed engine overlay".into());
            }

            self.energy.resolve(engine, &binding.energy_revision)?;
            if !self
                .cooling
                .radiators
                .get(&binding.radiator_revision)
                .is_some_and(|r| r.compatible_installed_engine_ids.contains(engine))
            {
                return Err("early energy radiator binding mismatch".into());
            }
        }
        Ok(())
    }
}

pub fn model_identity() -> ArtifactIdentity {
    let manifest = format!(
        "pitgun.racing-v3-candidate:0.16.1:energy-v1:gear-threshold-8eps-v1:thermal-v2:reachable-wear-v1:fixed-nine-v3:accepted-energy-power-v1:causal-export-v1:peak-grip-window-v2:{}",
        Digest::from_bytes(PROFILE_BYTES)
    );
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.1".parse().unwrap(),
        digest: Digest::from_bytes(manifest.as_bytes()),
    }
}
/// Explicit local preview identity. Signed/leaderboard admission is separate.
pub fn three_compound_model_identity() -> ArtifactIdentity {
    let manifest = format!(
        "pitgun.racing-v3-candidate:0.16.2:three-compound-operating-v1:energy-gear-8eps:reachable-wear:readable-power-v3:{}",
        Digest::from_bytes(THREE_COMPOUND_BYTES)
    );
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.2".parse().unwrap(),
        digest: Digest::from_bytes(manifest.as_bytes()),
    }
}
pub fn model_identity_for(snapshot: &RacingCatalogSnapshot) -> Result<ArtifactIdentity, String> {
    profile(snapshot)?;
    Ok(
        if snapshot.qualified_career_profile_bytes() == Some(FIVE_ERA_BYTES) {
            five_era_model_identity()
        } else if snapshot.qualified_career_profile_bytes() == Some(HYBRID_ERA_BYTES) {
            hybrid_era_model_identity()
        } else if snapshot.qualified_career_profile_bytes() == Some(FOUR_ERA_BYTES) {
            four_era_model_identity()
        } else if snapshot.qualified_career_profile_bytes() == Some(EARLY_ENERGY_BYTES) {
            early_energy_model_identity()
        } else if snapshot.qualified_career_profile_bytes() == Some(VALIDATED_BYTES) {
            validated_model_identity()
        } else if snapshot.qualified_career_profile_bytes() == Some(THREE_COMPOUND_BYTES) {
            three_compound_model_identity()
        } else {
            model_identity()
        },
    )
}

/// Compiled service support; an operator must still admit the exact runtime digest.
pub fn is_service_model(model: &ArtifactIdentity) -> bool {
    *model == model_identity()
        || *model == early_energy_model_identity()
        || *model == five_era_model_identity()
}

pub fn service_model_identity_for(
    snapshot: &RacingCatalogSnapshot,
) -> Result<ArtifactIdentity, String> {
    let model = model_identity_for(snapshot)?;
    if !is_service_model(&model) {
        return Err("qualified preview has no compiled signed-service support".into());
    }
    Ok(model)
}

/// Explicit local-only successor. Signed-service dispatch remains closed.
pub fn four_era_model_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.5".parse().unwrap(),
        digest: Digest::from_bytes(
            format!(
                "pitgun.racing:0.16.5:four-era-local:projected-field-v1:{}",
                Digest::from_bytes(FOUR_ERA_BYTES)
            )
            .as_bytes(),
        ),
    }
}
pub fn four_era_profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.4.0".parse().unwrap(),
        digest: canonical_json_digest(&serde_json::from_slice::<Value>(FOUR_ERA_BYTES).unwrap())
            .unwrap(),
    }
}
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn four_era_career_metadata_json() -> String {
    serialize_json(
        &serde_json::json!({"model":four_era_model_identity(),"profile":four_era_profile_identity(),
      "control_policy":crate::service_control::four_era_local_control_policy_identity(),
      "physics":"pitgun.local-qualified-career/v1","signed_service_admitted":false,
      "scope":"I-IV local preview; III/IV projected fixed field, no battery or public admission"}),
    )
}

/// Explicit additive local preview. No public or signed-service admission.
pub fn hybrid_era_model_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.6".parse().unwrap(),
        digest: Digest::from_bytes(
            format!(
                "pitgun.racing:0.16.6:works-hybrid-local:deployment-v1:{}",
                Digest::from_bytes(HYBRID_ERA_BYTES)
            )
            .as_bytes(),
        ),
    }
}
pub fn hybrid_era_profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.5.0".parse().unwrap(),
        digest: canonical_json_digest(&serde_json::from_slice::<Value>(HYBRID_ERA_BYTES).unwrap())
            .unwrap(),
    }
}
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn hybrid_era_career_metadata_json() -> String {
    serialize_json(
        &serde_json::json!({"model":hybrid_era_model_identity(),"profile":hybrid_era_profile_identity(),
        "control_policy":crate::service_control::hybrid_era_local_control_policy_identity(),
        "physics":"pitgun.local-qualified-career/v1","signed_service_admitted":false,
        "scope":"I-V local candidate; explicit works kinetic hybrid and bounded initial deployment mode; qualification pending"}),
    )
}

/// Integer-only highest-quotient allocation; fixed tie order, four capped axes.
/// Budget is the available cap, never the player's spent points or race outcome.
pub fn project_allocation(weights: [u16; 4], budget: u16) -> Result<[u16; 4], String> {
    if weights.contains(&0) || budget > 500 {
        return Err("invalid projected weights/budget".into());
    }
    let mut allocation = [0u16; 4];
    for _ in 0..budget.min(80) {
        let mut best = None;
        for i in 0..4 {
            if allocation[i] == 20 {
                continue;
            }
            if best.is_none_or(|j: usize| {
                u64::from(weights[i]) * u64::from(allocation[j] + 1)
                    > u64::from(weights[j]) * u64::from(allocation[i] + 1)
            }) {
                best = Some(i);
            }
        }
        allocation[best.ok_or("no remaining projected capacity")?] += 1;
    }
    Ok(allocation)
}

pub fn early_energy_model_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.4".parse().unwrap(),
        digest: Digest::from_bytes(
            format!(
                "pitgun.racing:0.16.4:installed-energy-radiator-v1:effective-cap-table-v1:{}",
                Digest::from_bytes(EARLY_ENERGY_BYTES)
            )
            .as_bytes(),
        ),
    }
}

pub fn early_energy_profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.3.0".parse().unwrap(),
        digest: canonical_json_digest(
            &serde_json::from_slice::<Value>(EARLY_ENERGY_BYTES).unwrap(),
        )
        .unwrap(),
    }
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn early_energy_career_metadata_json() -> String {
    serialize_json(
        &serde_json::json!({"model":early_energy_model_identity(),"profile":early_energy_profile_identity(),
        "control_policy":crate::service_control::early_energy_local_control_policy_identity(),
        "physics":"pitgun.local-qualified-career/v1","signed_service_admitted":false,
        "scope":"I/II installed energy and radiator candidate; local qualification"}),
    )
}
pub fn validated_model_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.3".parse().unwrap(),
        digest: Digest::from_bytes(
            format!(
                "pitgun.racing:0.16.3:rolling-heat-065:effective-cap-table-v1:readable-power-v3:{}",
                Digest::from_bytes(VALIDATED_BYTES)
            )
            .as_bytes(),
        ),
    }
}
pub fn validated_profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.2.0".parse().unwrap(),
        digest: canonical_json_digest(&serde_json::from_slice::<Value>(VALIDATED_BYTES).unwrap())
            .unwrap(),
    }
}
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn validated_career_metadata_json() -> String {
    serialize_json(
        &serde_json::json!({"model":validated_model_identity(),"profile":validated_profile_identity(),
        "control_policy":crate::service_control::validated_local_control_policy_identity(),
        "telemetry_policy":crate::power_stream::readable_power_telemetry_policy_identity(),
        "physics":"pitgun.local-qualified-career/v1","scope":"native-reserve-qualified I/II field; local unranked runtime",
        "signed_service_admitted":false}),
    )
}
pub fn three_compound_profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.1.0".parse().unwrap(),
        digest: canonical_json_digest(
            &serde_json::from_slice::<Value>(THREE_COMPOUND_BYTES).unwrap(),
        )
        .unwrap(),
    }
}
pub fn compile_tires(
    snapshot: &RacingCatalogSnapshot,
    p: &QualifiedCareerProfile,
) -> Result<crate::tire_performance::CompiledTirePerformanceV1, String> {
    match &p.tire_operating {
        Some(policy) => Ok(crate::tire_operating::compile_tire_operating_v1(
            snapshot, &p.thermal, policy,
        )?
        .performance),
        None => compile_tire_performance_v1(snapshot, &p.thermal, &p.tires),
    }
}

pub fn profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.0.0".parse().unwrap(),
        digest: canonical_json_digest(&serde_json::from_slice::<Value>(PROFILE_BYTES).unwrap())
            .unwrap(),
    }
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn qualified_career_metadata_json() -> String {
    serialize_json(
        &serde_json::json!({"model":model_identity(),"profile":profile_identity(),
        "control_policy":crate::service_control::qualified_service_control_policy_identity(),
        "telemetry_policy":crate::power_stream::energy_power_telemetry_policy_identity(),
        "physics":"pitgun.local-qualified-career/v1","scope":"local I/II candidate, not deployed"}),
    )
}
/// Local unranked preview metadata. Public signed-service admission stays closed.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn three_compound_career_metadata_json() -> String {
    let control = crate::service_control::three_compound_local_control_policy_identity();
    serialize_json(
        &serde_json::json!({"model":three_compound_model_identity(),"profile":three_compound_profile_identity(),"control_policy":control,
        "telemetry_policy":crate::power_stream::readable_power_telemetry_policy_identity(),"physics":"pitgun.local-qualified-career/v1",
        "scope":"local I/II three-compound preview; provisional AI; not leaderboard admitted","signed_service_admitted":false}),
    )
}

pub fn profile(snapshot: &RacingCatalogSnapshot) -> Result<QualifiedCareerProfile, String> {
    let bytes = snapshot
        .qualified_career_profile_bytes()
        .ok_or("qualified career profile missing")?;
    if bytes != PROFILE_BYTES
        && bytes != THREE_COMPOUND_BYTES
        && bytes != VALIDATED_BYTES
        && bytes != EARLY_ENERGY_BYTES
        && bytes != FOUR_ERA_BYTES
        && bytes != HYBRID_ERA_BYTES
        && bytes != FIVE_ERA_BYTES
    {
        return Err("qualified career profile differs from the compiled candidate".into());
    }
    let p: QualifiedCareerProfile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if p.schema_version != "pitgun.racing-qualified-career/v1"
        || p.supported_eras
            != if bytes == HYBRID_ERA_BYTES || bytes == FIVE_ERA_BYTES {
                vec![1, 2, 3, 4, 5]
            } else if bytes == FOUR_ERA_BYTES {
                vec![1, 2, 3, 4]
            } else {
                vec![1, 2]
            }
        || p.roster.len() != 9
    {
        return Err("qualified career schema/scope/roster mismatch".into());
    }
    if (bytes == HYBRID_ERA_BYTES || bytes == FIVE_ERA_BYTES) != p.hybrid_hardware.is_some()
        || (bytes != HYBRID_ERA_BYTES
            && bytes != FIVE_ERA_BYTES
            && !p.hybrid_bindings_by_engine.is_empty())
    {
        return Err("hybrid hardware requires its own catalog identity".into());
    }
    p.thermal.validate()?;
    p.tires.validate()?;
    if (bytes != PROFILE_BYTES) != p.tire_operating.is_some() {
        return Err("operating policy/profile identity mismatch".into());
    }
    if (bytes == VALIDATED_BYTES
        || bytes == EARLY_ENERGY_BYTES
        || bytes == FOUR_ERA_BYTES
        || bytes == HYBRID_ERA_BYTES
        || bytes == FIVE_ERA_BYTES)
        != (p.preparation_basis.as_deref() == Some("effective-cap-table/v1"))
    {
        return Err("preparation table/profile identity mismatch".into());
    }
    if (bytes == EARLY_ENERGY_BYTES
        || bytes == FOUR_ERA_BYTES
        || bytes == HYBRID_ERA_BYTES
        || bytes == FIVE_ERA_BYTES)
        != p.energy_hardware.is_some()
    {
        return Err("energy hardware/profile identity mismatch".into());
    }
    if let Some(energy) = &p.energy_hardware {
        energy.validate()?;
    }
    if bytes != FOUR_ERA_BYTES
        && bytes != HYBRID_ERA_BYTES
        && bytes != FIVE_ERA_BYTES
        && (!p.tire_operating_by_era.is_empty()
            || p.contexts.iter().any(|c| c.allocation_projection.is_some()))
    {
        return Err("extended fields require the four-era identity".into());
    }
    for (era, operating) in &p.tire_operating_by_era {
        if !["3", "4", "5"].contains(&era.as_str()) {
            return Err("unsupported tire override".into());
        }
        crate::tire_operating::compile_tire_operating_v1(snapshot, &p.thermal, operating)?;
    }
    if p.tire_operating
        .as_ref()
        .is_some_and(|t| t.performance != p.tires)
    {
        return Err("conflicting tire performance policy".into());
    }
    Ok(p)
}

/// Resolve exact public inputs. The player's setup/components remain their own.
/// Short practices retain each rival's opening compound, with no mandatory stop.
pub fn prepare_request(
    mut request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<RunRaceRequest, String> {
    let p = profile(snapshot)?;
    // The qualified field was measured on the catalog's physical geometry and
    // service loss. Presentation-path reconstruction must not replace either.
    if request.input.track_profile.is_some()
        || request
            .input
            .pit_strategy
            .as_ref()
            .is_some_and(|plan| plan.pit_loss_ms.is_some())
    {
        return Err("qualified career requires catalog geometry and pit loss".into());
    }
    let era = request.era.unwrap_or(request.input.era);
    let context = p
        .contexts
        .iter()
        .find(|c| {
            c.era == era
                && normalize_track_id(&c.circuit)
                    == normalize_track_id(&request.input.race.track_id)
        })
        .ok_or("qualified career supports only its recorded circuit contexts")?;
    if request.input.vehicle_id.as_deref() != Some(p.base_vehicle_id.as_str()) {
        return Err("qualified career baseline vehicle mismatch".into());
    }
    let players: Vec<_> = request
        .input
        .race
        .competitors
        .iter()
        .filter(|c| c.is_player)
        .cloned()
        .collect();
    if players.len() != 1 || players[0].id != "player" {
        return Err("qualified career requires the explicit player identity".into());
    }
    let full_laps: u16 = context.cases[0]
        .strategy
        .stints
        .iter()
        .map(|s| s.laps)
        .sum();
    let laps = request.input.race.laps;
    if laps == 0 || laps > full_laps || (laps != full_laps && laps > 5) {
        return Err("qualified career requires a complete GP or1..5practice laps".into());
    }
    let mut player = players[0].clone();
    player.driver_id = Some("balanced_reference".into());
    let mut cars = vec![player];
    request
        .input
        .competitor_vehicle_components
        .retain(|id, _| id == "player");
    // Available cap is fixed before the session. Unspent points and player tuning
    // never lower, strengthen or otherwise adapt the frozen field.
    let available = if p.preparation_basis.is_some() {
        let cap = cars[0].budget_cap;
        let maximum = if context.allocation_projection.is_some() {
            500.
        } else {
            80.
        };
        if !cap.is_finite() || cap.fract() != 0. || !(0. ..=maximum).contains(&cap) {
            return Err("qualified field requires an integer available effective cap".into());
        }
        Some(cap as u16)
    } else {
        None
    };
    let cases: Vec<_> = context
        .cases
        .iter()
        .filter(|c| {
            context.allocation_projection.is_some() || available.is_none_or(|b| c.budget == b)
        })
        .collect();
    if cases.len() != 9
        || cases
            .iter()
            .map(|c| &c.actor)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != 9
    {
        return Err("available effective budget is outside the qualified I/II field table".into());
    }
    for case in cases {
        let person = &p.roster[&case.actor];
        let base = &p.installed_component_baseline_by_era[&era.to_string()];
        let allocation = if let Some(kind) = &context.allocation_projection {
            if kind != "capped-weighted-integer/v1" {
                return Err("unknown field projection".into());
            }
            project_allocation(case.allocation, available.ok_or("projection needs cap")?)?
        } else {
            case.allocation
        };
        let points: Vec<f64> = allocation
            .iter()
            .zip(base.offsets)
            .map(|(a, b)| f64::from(if available.is_some() { *a } else { a + b }))
            .collect();
        let strategy = if laps == full_laps {
            case.strategy.clone()
        } else {
            serde_json::from_value(serde_json::json!({"stints":[{"tire_id":case.strategy.stints[0].tire_id,"laps":laps}],"pit_laps":[]})).map_err(|e|e.to_string())?
        };
        let competitor: CompetitorSpec = serde_json::from_value(serde_json::json!({
            "id":case.actor,"name":person.name,"team_id":format!("FIXED_{}",case.actor),"is_player":false,
            "driver_id":"balanced_reference","budget_cap":points.iter().sum::<f64>(),
            "tuning":{"aero_points":points[0],"chassis_points":points[1],"engine_points":points[2],"cooling_points":points[3],"gear_ratio_slider":case.gear,"downforce_slider":case.downforce},"stint_strategy":strategy
        })).map_err(|e| e.to_string())?;
        if era >= 2 {
            let selection = serde_json::from_value(serde_json::json!({"schema_version":"pitgun.racing-vehicle-components/v1","engine_id":base.engine_id,"aero_id":"basic"})).map_err(|e|e.to_string())?;
            request
                .input
                .competitor_vehicle_components
                .insert(case.actor.clone(), selection);
        }
        cars.push(competitor);
    }
    request.input.race.competitors = cars;
    request.input.competitor_profiles.clear();
    request.input.era = era;
    request.input.initial_fuel_mass_kg = Some(match &p.energy_hardware {
        Some(energy) => {
            let era_key = era.to_string();
            if let Some(bindings) = energy.initial_fuel_kg_by_player_engine_by_era.get(&era_key) {
                let engine = request
                    .input
                    .competitor_vehicle_components
                    .get("player")
                    .and_then(|c| c.engine_id.as_deref())
                    .unwrap_or("v8_1960");
                *bindings
                    .get(engine)
                    .ok_or("missing installed-engine common charge")?
            } else {
                *energy
                    .initial_fuel_kg_by_era
                    .get(&era_key)
                    .ok_or("missing early common charge")?
            }
        }
        None => p.initial_fuel_mass_kg,
    });
    Ok(request)
}

/// Starts the already qualified resolved inputs inside the ordinary stream host.
/// No race is run during preparation, and no accepted prefix is rewritten.
#[derive(Debug, Clone, Serialize)]
pub struct QualifiedResolvedCarV1 {
    pub input: ResolvedSimulationRequestV3,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hybrid: Option<crate::hybrid_hardware::RacingHybridHardwareReceiptV1>,
}

pub fn resolve_inputs(
    request: &RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<BTreeMap<String, ResolvedSimulationRequestV3>, String> {
    Ok(resolve_cars(request, snapshot)?
        .into_iter()
        .map(|(id, car)| (id, car.input))
        .collect())
}

pub fn resolve_cars(
    request: &RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<BTreeMap<String, QualifiedResolvedCarV1>, String> {
    let p = profile(snapshot)?;
    if request.input.hybrid_deployment_mode_v1.is_some() && p.hybrid_hardware.is_none() {
        return Err("deployment command requires the hybrid catalog identity".into());
    }
    let driver_policy = ThermalDriverPolicyV1::from_catalog(snapshot)?;
    let field = resolve_thermal_career_v1(
        request,
        snapshot,
        &p.thermal,
        &driver_policy,
        &BTreeMap::new(),
    )?;
    let tires = match p.tire_operating_by_era.get(&request.input.era.to_string()) {
        Some(operating) => {
            crate::tire_operating::compile_tire_operating_v1(snapshot, &p.thermal, operating)?
                .performance
        }
        None => compile_tires(snapshot, &p)?,
    };
    field
        .competitors
        .into_iter()
        .map(|(id, car)| {
            let mut input = car.input;
            if id != "player" {
                let person = p.roster.get(&id).ok_or("unknown fixed driver")?;
                let driver = resolve_thermal_driver_resource_v1(
                    &person.resource,
                    person.mode,
                    &driver_policy,
                    &format!("fixed-field:{id}"),
                )?;
                apply_thermal_driver_v1(&mut input, &driver)?;
            }
            let competitor = request
                .input
                .race
                .competitors
                .iter()
                .find(|c| c.id == id)
                .ok_or("missing competitor")?;
            let strategy = competitor
                .stint_strategy
                .as_ref()
                .ok_or("qualified career requires explicit stint identities")?;
            let ids: Vec<_> = strategy.stints.iter().map(|s| s.tire_id.clone()).collect();
            tires.apply_initial_to_input(&mut input, &ids)?;
            let mut hybrid = None;
            if let Some(energy) = &p.energy_hardware {
                let binding = energy
                    .engine_bindings_by_era
                    .get(&request.input.era.to_string())
                    .and_then(|engines| engines.get(&car.engine_id))
                    .or_else(|| energy.engines.get(&car.engine_id))
                    .ok_or("unsupported installed early engine")?;
                crate::energy_supply::apply_energy_supply_v1(
                    &mut input,
                    &energy.energy,
                    &car.engine_id,
                    &binding.energy_revision,
                )?;
                crate::cooling_hardware::apply_cooling_hardware_v1(
                    &mut input,
                    &energy.cooling,
                    &car.engine_id,
                    &binding.radiator_revision,
                    car.cooling_development_fraction,
                )?;
                if let Some(hardware_id) = p.hybrid_bindings_by_engine.get(&car.engine_id) {
                    if request.input.era != 5 {
                        return Err("hybrid engine is not admitted before era V".into());
                    }
                    let mut receipt = crate::hybrid_hardware::apply_hybrid_hardware_v1(
                        &mut input,
                        p.hybrid_hardware.as_ref().ok_or("missing hybrid policy")?,
                        &car.engine_id,
                        &binding.energy_revision,
                        hardware_id,
                    )?;
                    receipt.energy.deployment_mode_v1 = Some(if id == "player" {
                        request.input.hybrid_deployment_mode_v1.unwrap_or(
                            pitgun_racing_solver::hybrid_energy::HybridDeploymentModeV1::Balanced,
                        )
                    } else {
                        pitgun_racing_solver::hybrid_energy::HybridDeploymentModeV1::Balanced
                    });
                    hybrid = Some(receipt);
                } else if id == "player" && request.input.hybrid_deployment_mode_v1.is_some() {
                    return Err("deployment requires installed works hybrid hardware".into());
                }
            }
            if p.portable_math_v1 {
                let semantics = Some(pitgun_racing_solver::PortableMathV1::SoftwareLibm);
                input.vehicle.tire.math_semantics = semantics;
                input.tire_contact.math_semantics = semantics;
                if let Some(lapses) = &mut input.driver_lapses_v1 {
                    lapses.math_semantics = semantics;
                }
                for stop in &mut input.pit_plan.stops {
                    stop.tire.math_semantics = semantics;
                }
                if let Some(thermal) = &mut input.thermal_physics_v2 {
                    thermal.engine.math_semantics = semantics;
                    for compound in &mut thermal.compounds {
                        compound.tire.math_semantics = semantics;
                    }
                }
            }
            Ok((id, QualifiedResolvedCarV1 { input, hybrid }))
        })
        .collect()
}

pub fn start(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    service: bool,
) -> Result<IncrementalRacingSession, String> {
    let p = profile(snapshot)?;
    // Canonical input must already contain the fixed field before signing/replay.
    let prepared = prepare_request(request.clone(), snapshot)?;
    if canonical_json_digest(&prepared.input).map_err(|e| e.to_string())?
        != canonical_json_digest(&request.input).map_err(|e| e.to_string())?
    {
        return Err("qualified career input must be prepared before execution".into());
    }
    let mut inputs = resolve_cars(&request, snapshot)?;
    let baseline_profile = V3CandidateExperimentProfile {
        schema_version: V3CandidateExperimentProfileVersion::V9,
        engine_thermal_resolution: None,
        ..Default::default()
    };
    let mut session = start_incremental_race_with_catalog_and_v3_component_profile(
        request,
        snapshot,
        &baseline_profile,
        snapshot
            .power_unit_thermal_profile()
            .ok_or("missing baseline power unit profile")?,
        None,
        service,
    )?;
    for car in &mut session.competitors {
        let resolved = inputs
            .remove(&car.competitor_id)
            .ok_or("missing qualified physical input")?;
        let input = resolved.input;
        car.physical_vehicle = input.vehicle.clone();
        car.engine_thermal = input.engine_thermal;
        car.power_projection_mechanical = input.mechanical;
        car.power_projection_fuel = input.fuel_mass;
        car.physics_audit_context = None;
        car.request.vehicle = input.vehicle.clone();
        car.request.state = input.state.clone();
        car.request.config = input.config.clone();
        car.request.pit_plan = input.pit_plan.clone();
        car.request.driver = input.driver.clone();
        let boundary = BoundaryDiagnosticRequestV1 {
            schema_version: BoundaryDiagnosticVersionV1::V1,
            forecast: BoundaryForecastV1::ReachableWearV1,
            recompute_invariant: false,
            input,
        };
        car.solver = if let Some(hybrid) = resolved.hybrid {
            ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(
                boundary,
                service && car.is_player,
                hybrid.energy,
            )?
        } else {
            ResolvedSimulationSessionV3::new_boundary_diagnostic(
                boundary,
                service && car.is_player,
            )?
        };
        car.physical_event_detector = Some(physical_events::NativeDeratingEventDetector::new(
            car.competitor_id.clone(),
            p.derating_events.clone(),
        )?);
        car.tire_event_detector = Some(
            tire_events::NativeTireWindowEventDetector::new_with_peak_grip_window(
                car.competitor_id.clone(),
                p.tire_events.clone(),
            )?,
        );
    }
    session.player_power_unit_thermal_resolution_v3 = None;
    session.competitor_power_unit_thermal_resolutions_v3.clear();
    session.align_player_horizon = true;
    session.enable_power_telemetry_v1()?;
    session.readable_power_telemetry = p.tire_operating.is_some();
    session.hybrid_telemetry_v1 = p.hybrid_telemetry_v1;
    Ok(session)
}

pub fn run(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<RaceOutput, String> {
    start(request, snapshot, false)?.collect()
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn run_qualified_career_with_catalog_json(input_json: String, catalog_json: String) -> String {
    let result = (|| {
        let snapshot =
            RacingCatalogSnapshot::from_bundle_json(&catalog_json).map_err(|e| e.to_string())?;
        run(parse_run_race_request(&input_json)?, &snapshot)
    })();
    match result {
        Ok(output) => serialize_json(&output),
        Err(e) => json_error(&e),
    }
}

#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn prepare_qualified_career_request_json(input_json: String, catalog_json: String) -> String {
    let result = (|| {
        let snapshot =
            RacingCatalogSnapshot::from_bundle_json(&catalog_json).map_err(|e| e.to_string())?;
        prepare_request(parse_run_race_request(&input_json)?, &snapshot)
    })();
    match result {
        Ok(request) => serialize_json(&request),
        Err(e) => json_error(&e),
    }
}

/// Read-only lineage diagnostic. Never materializes lap histories or runs a lap.
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn resolved_qualified_career_inputs_json(
    input_json: String,
    catalog_json: String,
    include_values: bool,
) -> String {
    let result = (|| -> Result<Value, String> {
        let catalog =
            RacingCatalogSnapshot::from_bundle_json(&catalog_json).map_err(|e| e.to_string())?;
        let request = prepare_request(parse_run_race_request(&input_json)?, &catalog)?;
        let inputs = resolve_inputs(&request, &catalog)?;
        let digests: BTreeMap<_, _> = inputs
            .iter()
            .map(|(id, input)| {
                Ok((
                    id.clone(),
                    canonical_json_digest(input).map_err(|e| e.to_string())?,
                ))
            })
            .collect::<Result<_, String>>()?;
        let mut result = serde_json::json!({"physical_inputs":digests});
        if profile(&catalog)?.hybrid_hardware.is_some() {
            let cars = resolve_cars(&request, &catalog)?;
            let car_digests: BTreeMap<_, _> = cars
                .iter()
                .map(|(id, car)| {
                    Ok((
                        id.clone(),
                        canonical_json_digest(car).map_err(|e| e.to_string())?,
                    ))
                })
                .collect::<Result<_, String>>()?;
            result["resolved_car_digests"] =
                serde_json::to_value(car_digests).map_err(|e| e.to_string())?;
            if include_values {
                result["resolved_car_values"] =
                    serde_json::to_value(cars).map_err(|e| e.to_string())?;
            }
        }
        if include_values {
            result["physical_values"] = serde_json::to_value(inputs).map_err(|e| e.to_string())?;
        }
        Ok(result)
    })();
    match result {
        Ok(v) => serialize_json(&v),
        Err(e) => json_error(&e),
    }
}

/// Candidate identity: old models retain their original math and telemetry.
pub fn five_era_model_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing-v3-candidate".parse().unwrap(),
        version: "0.16.7".parse().unwrap(),
        digest: Digest::from_bytes(
            format!(
                "pitgun.racing:0.16.7:five-era:software-libm-0.2.16:hybrid-telemetry-v1:{}",
                Digest::from_bytes(FIVE_ERA_BYTES)
            )
            .as_bytes(),
        ),
    }
}
pub fn five_era_profile_identity() -> ArtifactIdentity {
    ArtifactIdentity {
        id: "pitgun.racing.qualified-career.profile-v1".parse().unwrap(),
        version: "1.6.0".parse().unwrap(),
        digest: canonical_json_digest(&serde_json::from_slice::<Value>(FIVE_ERA_BYTES).unwrap())
            .unwrap(),
    }
}
#[cfg_attr(feature = "wasm", wasm_bindgen)]
pub fn five_era_career_metadata_json() -> String {
    serialize_json(
        &serde_json::json!({"model":five_era_model_identity(),"profile":five_era_profile_identity(),
        "control_policy":crate::service_control::five_era_control_policy_identity(),
        "physics":"pitgun.local-qualified-career/v1","signed_service_admitted":false,
        "scope":"I-V candidate; explicit portable arithmetic, common IV160kg and native hybrid telemetry; qualification/admission separate"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_era_candidate_retains_old_bytes_and_governs_the_new_arithmetic() {
        let old = RacingCatalogSnapshot::embedded_hybrid_era().unwrap();
        let candidate = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let a = profile(&old).unwrap();
        let b = profile(&candidate).unwrap();
        assert!(!a.portable_math_v1 && !a.hybrid_telemetry_v1);
        assert!(b.portable_math_v1 && b.hybrid_telemetry_v1);
        assert_eq!(
            a.energy_hardware.as_ref().unwrap().initial_fuel_kg_by_era["4"],
            170.
        );
        assert_eq!(
            b.energy_hardware.as_ref().unwrap().initial_fuel_kg_by_era["4"],
            160.
        );
        assert_eq!(
            model_identity_for(&old).unwrap(),
            hybrid_era_model_identity()
        );
        assert_eq!(
            model_identity_for(&candidate).unwrap(),
            five_era_model_identity()
        );
        assert!(is_service_model(&five_era_model_identity()));
    }
    #[test]
    fn five_era_hybrid_channels_come_from_accepted_segments_and_leave_result_identity_intact() {
        let fixtures: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../experiments/era5_hybrid_v1/results/career-fixtures-v1.json"
        )))
        .unwrap();
        let fixture = fixtures["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == "craft_engineering:era5-developed")
            .unwrap();
        let mut input: RunRaceRequest =
            serde_json::from_value(fixture["preparedRequests"][0]["request"].clone()).unwrap();
        input.input.race.laps = 2;
        input.input.pit_strategy = None;
        input
            .input
            .race
            .competitors
            .iter_mut()
            .find(|c| c.is_player)
            .unwrap()
            .stint_strategy = Some(
            serde_json::from_value(
                serde_json::json!({"stints":[{"tire_id":"medium","laps":2}],"pit_laps":[]}),
            )
            .unwrap(),
        );
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let prepared = prepare_request(input, &catalog).unwrap();
        let cars = resolve_cars(&prepared, &catalog).unwrap();
        assert!(
            cars.values()
                .all(|c| c.input.tire_contact.math_semantics.is_some())
        );
        assert!(cars.values().all(|c| c.input.state.fuel_mass == 100.));
        let mut session = start(prepared, &catalog, false).unwrap();
        session.advance().unwrap();
        let solution = &session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .unwrap()
            .latest_lap
            .as_ref()
            .unwrap()
            .solution;
        assert_eq!(solution.hybrid_telemetry_v1.len(), solution.t.len());
        assert_eq!(solution.hybrid_telemetry_v1[0].state_of_charge_pct, 50.);
        let digest = canonical_json_digest(solution).unwrap();
        let mut copy = solution.clone();
        copy.hybrid_telemetry_v1.clear();
        assert_eq!(digest, canonical_json_digest(&copy).unwrap());
        let output = session.collect().unwrap();
        let frames: Vec<_> = output
            .player_batches
            .iter()
            .flat_map(|b| &b.frames)
            .collect();
        let soc: Vec<_> = frames
            .iter()
            .flat_map(|f| &f.samples)
            .filter(|s| s.parameter_id == 5120)
            .map(|s| {
                serde_json::to_value(&s.value).unwrap()["value"]
                    .as_f64()
                    .unwrap()
            })
            .collect();
        assert!(!soc.is_empty());
        assert_eq!(soc[0], 50.);
        assert!(soc.iter().all(|v| (0.0..=100.0).contains(v)));
        for id in [5121, 5122, 5123] {
            assert!(
                frames
                    .iter()
                    .any(|f| f.samples.iter().any(|s| s.parameter_id == id))
            );
        }
        assert_eq!(output.standings.len(), 10);
    }
    #[test]
    fn four_era_projection_conserves_caps_and_has_no_negative_budget_feedback() {
        for weights in [[3, 4, 5, 4], [4, 4, 5, 3], [1, 1, 1, 1]] {
            let mut previous = [0; 4];
            for cap in 0..=109 {
                let actual = project_allocation(weights, cap).unwrap();
                assert_eq!(actual.iter().sum::<u16>(), cap.min(80));
                assert!(
                    actual
                        .iter()
                        .zip(previous)
                        .all(|(a, b)| *a <= 20 && *a >= b)
                );
                previous = actual;
            }
        }
        assert_eq!(project_allocation([1; 4], 3).unwrap(), [1, 1, 1, 0]);
        assert!(project_allocation([0, 1, 1, 1], 10).is_err());
        assert!(project_allocation([1; 4], 501).is_err());
    }
    #[test]
    fn four_era_resources_are_explicit_and_not_signed_service_admitted() {
        let catalog = RacingCatalogSnapshot::embedded_four_era().unwrap();
        let p = profile(&catalog).unwrap();
        assert_eq!(p.supported_eras, [1, 2, 3, 4]);
        assert_eq!(p.contexts.len(), 38);
        assert_eq!(
            p.contexts
                .iter()
                .filter(|c| c.allocation_projection.is_some())
                .count(),
            28
        );
        assert!(!is_service_model(&four_era_model_identity()));
        assert!(service_model_identity_for(&catalog).is_err());
        let energy = p.energy_hardware.unwrap();
        assert_eq!(energy.initial_fuel_kg_by_era["3"], 180.);
        assert_eq!(energy.initial_fuel_kg_by_era["4"], 170.);
        assert_eq!(
            energy.engines["v8_1970"].energy_revision,
            "classic_v8_developed"
        );
        assert_eq!(energy.engines["v6t"].energy_revision, "turbo_initial");
        assert_eq!(
            energy.engine_bindings_by_era["4"]["v6t"].energy_revision,
            "turbo_optimized"
        );
    }
    #[test]
    fn early_energy_preserves_installed_hardware_and_matches_explicit_native_properties() {
        let old = RacingCatalogSnapshot::embedded_validated_career().unwrap();
        let new = RacingCatalogSnapshot::embedded_early_energy().unwrap();
        let embedded = EmbeddedCatalog::from_snapshot(&new).unwrap();
        let config = profile(&new).unwrap();
        let base_vehicle = config.base_vehicle_id;
        let hardware = config.energy_hardware.unwrap();
        assert!(profile(&old).unwrap().energy_hardware.is_none());
        assert_eq!(
            model_identity_for(&old).unwrap(),
            validated_model_identity()
        );
        assert_eq!(
            model_identity_for(&new).unwrap(),
            early_energy_model_identity()
        );
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../../experiments/opponent_physics_v2/results/career-fixtures-v1.json"
        ))
        .unwrap();
        let mut checked = 0;
        for fixture in fixtures["fixtures"].as_array().unwrap() {
            let era = fixture["era"].as_i64().unwrap();
            let wire: RunRaceRequest =
                serde_json::from_value(fixture["preparedRequests"][0]["request"].clone()).unwrap();
            let old_wire = prepare_request(wire.clone(), &old).unwrap();
            let new_wire = prepare_request(wire, &new).unwrap();
            let actual = resolve_inputs(&new_wire, &new).unwrap();
            let mut expected = resolve_inputs(&old_wire, &old).unwrap();
            for (id, input) in &mut expected {
                let selection = new_wire.input.competitor_vehicle_components.get(id);
                let engine = embedded
                    .resolve_engine_id_with_components(&base_vehicle, selection)
                    .unwrap();
                let binding = &hardware.engines[engine];
                input.state.fuel_mass = hardware.initial_fuel_kg_by_era[&era.to_string()];
                let car = new_wire
                    .input
                    .race
                    .competitors
                    .iter()
                    .find(|c| &c.id == id)
                    .unwrap();
                crate::energy_supply::apply_energy_supply_v1(
                    input,
                    &hardware.energy,
                    engine,
                    &binding.energy_revision,
                )
                .unwrap();
                crate::cooling_hardware::apply_cooling_hardware_v1(
                    input,
                    &hardware.cooling,
                    engine,
                    &binding.radiator_revision,
                    car.tuning.cooling_points.round().clamp(0., 20.) / 20.,
                )
                .unwrap();
                assert_eq!(
                    canonical_json_digest(input).unwrap(),
                    canonical_json_digest(&actual[id]).unwrap(),
                    "{}/{id}",
                    fixture["id"]
                );
                checked += 1;
            }
            let installed = embedded
                .resolve_engine_id_with_components(
                    &base_vehicle,
                    new_wire.input.competitor_vehicle_components.get("player"),
                )
                .unwrap();
            if era == 2 && fixture["id"].as_str().unwrap().ends_with("entry") {
                assert_eq!(installed, "v8_1960");
                assert_eq!(
                    actual["player"]
                        .fuel_mass
                        .unwrap()
                        .brake_specific_fuel_consumption_kg_per_kwh,
                    3_600_000. / (0.26 * 43e6)
                );
            }
        }
        assert_eq!(checked, 120);
    }

    #[test]
    fn early_common_charge_is_idempotent_and_not_controlled_by_player_spending() {
        let catalog = RacingCatalogSnapshot::embedded_early_energy().unwrap();
        for era in [1, 2] {
            let prepared = prepare_request(request(era, true), &catalog).unwrap();
            let original = resolve_inputs(&prepared, &catalog).unwrap();
            let mut changed = prepared.clone();
            changed.input.initial_fuel_mass_kg = Some(1.);
            let player = changed
                .input
                .race
                .competitors
                .iter_mut()
                .find(|c| c.is_player)
                .unwrap();
            player.tuning.engine_points = 0.;
            player.tuning.chassis_points = 0.;
            let changed = prepare_request(changed, &catalog).unwrap();
            assert_eq!(
                changed.input.initial_fuel_mass_kg,
                Some(if era == 1 { 100. } else { 105. })
            );
            assert_eq!(
                canonical_json_digest(&changed).unwrap(),
                canonical_json_digest(&prepare_request(changed.clone(), &catalog).unwrap())
                    .unwrap()
            );
            let resolved = resolve_inputs(&changed, &catalog).unwrap();
            for (id, input) in &original {
                if id != "player" {
                    assert_eq!(
                        canonical_json_digest(input).unwrap(),
                        canonical_json_digest(&resolved[id]).unwrap()
                    );
                }
            }
        }
        let metadata: Value = serde_json::from_str(&early_energy_career_metadata_json()).unwrap();
        assert_eq!(metadata["signed_service_admitted"], false);
        assert_eq!(metadata["model"]["version"], "0.16.4");
    }
    #[test]
    fn optional_hq_developments_have_equal_budget_rows_without_changing_frozen_recipes() {
        let snapshot = RacingCatalogSnapshot::embedded_validated_career().unwrap();
        let p = profile(&snapshot).unwrap();
        for context in &p.contexts {
            let max = context.cases.iter().map(|c| c.budget).max().unwrap();
            assert_eq!(max, if context.era == 1 { 27 } else { 53 });
            for budget in 8..=max {
                let rows: Vec<_> = context
                    .cases
                    .iter()
                    .filter(|c| c.budget == budget)
                    .collect();
                assert_eq!(rows.len(), 9);
                for row in rows {
                    assert_eq!(row.allocation.iter().sum::<u16>(), budget);
                    assert!(row.allocation.iter().all(|p| *p <= 20));
                    if context.era == 2 {
                        assert!(
                            row.allocation
                                .iter()
                                .zip([2, 1, 4, 1])
                                .all(|(p, f)| *p >= f)
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn all_doctrine_entry_exit_player_inputs_keep_actual_owned_components() {
        let old = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let new = RacingCatalogSnapshot::embedded_validated_career().unwrap();
        let p = profile(&new).unwrap();
        let tires = compile_tires(&new, &p).unwrap();
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../../experiments/opponent_physics_v2/results/career-fixtures-v1.json"
        ))
        .unwrap();
        for fixture in fixtures["fixtures"].as_array().unwrap() {
            let request: RunRaceRequest =
                serde_json::from_value(fixture["preparedRequests"][0]["request"].clone()).unwrap();
            let legacy = prepare_request(request.clone(), &old).unwrap();
            let mut expected = resolve_inputs(&legacy, &old)
                .unwrap()
                .remove("player")
                .unwrap();
            let ids: Vec<_> = legacy
                .input
                .race
                .competitors
                .iter()
                .find(|c| c.is_player)
                .unwrap()
                .stint_strategy
                .as_ref()
                .unwrap()
                .stints
                .iter()
                .map(|s| s.tire_id.clone())
                .collect();
            tires.apply_initial_to_input(&mut expected, &ids).unwrap();
            let prepared = prepare_request(request, &new).unwrap();
            let actual = resolve_inputs(&prepared, &new)
                .unwrap()
                .remove("player")
                .unwrap();
            assert_eq!(
                canonical_json_digest(&expected).unwrap(),
                canonical_json_digest(&actual).unwrap(),
                "{}",
                fixture["id"]
            );
        }
    }

    #[test]
    fn retained_native_gear_spacing_is_exact_and_invalid_explicit_ratios_fail() {
        let original: Value = serde_json::from_str(include_str!(
            "../../../catalogs/racing/v1.10.2/simulation/engines/v8_1970.json"
        ))
        .unwrap();
        let mut explicit: Value = serde_json::from_str(include_str!(
            "../../../catalogs/racing/v1.10.3/simulation/engines/v8_1970.json"
        ))
        .unwrap();
        assert_eq!(
            parse_engine(&original).unwrap().gear_ratios,
            parse_engine(&explicit).unwrap().gear_ratios
        );
        explicit["gearbox"]["ratios"] = serde_json::json!([13., 13., 7., 5., 4.5]);
        assert!(parse_engine(&explicit).is_err());
    }
    #[test]
    fn validated_field_resolves_every_retained_reserve_input_exactly() {
        let snapshot = RacingCatalogSnapshot::embedded_validated_career().unwrap();
        let proof: Value = serde_json::from_str(include_str!(
            "../../../experiments/validated_runtime_v1/bridge-inputs-v1.json"
        ))
        .unwrap();
        let mut checked = 0;
        for vector in proof["vectors"].as_array().unwrap() {
            let request: RunRaceRequest =
                serde_json::from_value(vector["request"].clone()).unwrap();
            let prepared = prepare_request(request, &snapshot).unwrap();
            assert_eq!(
                canonical_json_digest(&prepared).unwrap(),
                canonical_json_digest(&prepare_request(prepared.clone(), &snapshot).unwrap())
                    .unwrap()
            );
            let inputs = resolve_inputs(&prepared, &snapshot).unwrap();
            for (id, expected) in vector["expected"].as_object().unwrap() {
                assert_eq!(
                    canonical_json_digest(&inputs[id]).unwrap().to_string(),
                    expected["physical_input_digest"].as_str().unwrap(),
                    "{} {id}",
                    vector["id"]
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 327);
    }

    #[test]
    fn available_cap_field_is_independent_of_player_spending_and_rejects_extrapolation() {
        let snapshot = RacingCatalogSnapshot::embedded_validated_career().unwrap();
        let proof: Value = serde_json::from_str(include_str!(
            "../../../experiments/validated_runtime_v1/bridge-inputs-v1.json"
        ))
        .unwrap();
        let request: RunRaceRequest =
            serde_json::from_value(proof["vectors"][0]["request"].clone()).unwrap();
        let base = prepare_request(request.clone(), &snapshot).unwrap();
        let mut unspent = request.clone();
        unspent.input.race.competitors.iter_mut().find(|c|c.is_player).unwrap().tuning=serde_json::from_value(serde_json::json!({"aero_points":0,"chassis_points":1,"engine_points":1,"cooling_points":0,"downforce_slider":0.5,"gear_ratio_slider":0.9})).unwrap();
        let other = prepare_request(unspent, &snapshot).unwrap();
        for (a, b) in base
            .input
            .race
            .competitors
            .iter()
            .zip(other.input.race.competitors.iter())
            .filter(|(a, _)| !a.is_player)
        {
            assert_eq!(
                serde_json::to_value(a).unwrap(),
                serde_json::to_value(b).unwrap()
            );
        }
        let mut invalid = request;
        invalid
            .input
            .race
            .competitors
            .iter_mut()
            .find(|c| c.is_player)
            .unwrap()
            .budget_cap = 28.;
        assert!(prepare_request(invalid, &snapshot).is_err());
        assert_eq!(
            model_identity_for(&snapshot).unwrap(),
            validated_model_identity()
        );
        assert_ne!(validated_model_identity(), three_compound_model_identity());
    }
    #[test]
    fn operating_catalog_inputs_equal_the_frozen_offline_compilation() {
        let old = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let next = RacingCatalogSnapshot::embedded_three_compound().unwrap();
        assert_eq!(
            model_identity().digest.to_string(),
            "sha256:fcce2427ec1f0d27b5d8a04be8664f1c90ea8be222ba988028b6080cdb2b6abe"
        );
        assert_eq!(model_identity_for(&old).unwrap(), model_identity());
        assert_eq!(
            model_identity_for(&next).unwrap(),
            three_compound_model_identity()
        );
        let candidate = profile(&next).unwrap();
        let compiled = compile_tires(&next, &candidate).unwrap();
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../../experiments/opponent_physics_v2/results/career-fixtures-v1.json"
        ))
        .unwrap();
        for id in [
            "craft_engineering:era1-entry",
            "craft_engineering:era2-entry",
            "craft_engineering:era2-exit",
        ] {
            let f = fixtures["fixtures"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["id"] == id)
                .unwrap();
            let req: RunRaceRequest =
                serde_json::from_value(f["preparedRequests"][0]["request"].clone()).unwrap();
            let req = prepare_request(req, &old).unwrap();
            let mut baseline = resolve_inputs(&req, &old).unwrap();
            let actual = resolve_inputs(&req, &next).unwrap();
            for (actor, input) in &mut baseline {
                let c = req
                    .input
                    .race
                    .competitors
                    .iter()
                    .find(|c| c.id == *actor)
                    .unwrap();
                let ids: Vec<_> = c
                    .stint_strategy
                    .as_ref()
                    .unwrap()
                    .stints
                    .iter()
                    .map(|s| s.tire_id.clone())
                    .collect();
                compiled.apply_initial_to_input(input, &ids).unwrap();
                assert_eq!(
                    canonical_json_digest(input).unwrap(),
                    canonical_json_digest(&actual[actor]).unwrap(),
                    "{id}/{actor}"
                );
            }
        }
    }

    fn request(era: i32, short: bool) -> RunRaceRequest {
        let fixtures: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../experiments/opponent_physics_v2/results/career-fixtures-v1.json"
        )))
        .unwrap();
        let id = format!("craft_engineering:era{era}-exit");
        let fixture = fixtures["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .unwrap();
        let mut request: RunRaceRequest =
            serde_json::from_value(fixture["preparedRequests"][0]["request"].clone()).unwrap();
        if short {
            request.input.race.laps = 2;
            request.input.pit_strategy = None;
            let player = request
                .input
                .race
                .competitors
                .iter_mut()
                .find(|c| c.is_player)
                .unwrap();
            player.stint_strategy = Some(
                serde_json::from_value(
                    serde_json::json!({"stints":[{"tire_id":"medium","laps":2}],"pit_laps":[]}),
                )
                .unwrap(),
            );
        }
        request
    }
    #[test]
    fn fixed_field_is_idempotent_independent_and_fully_compiled() {
        let catalog = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let first = prepare_request(request(1, true), &catalog).unwrap();
        assert_eq!(
            canonical_json_digest(&first).unwrap(),
            canonical_json_digest(&prepare_request(first.clone(), &catalog).unwrap()).unwrap()
        );
        assert_eq!(first.input.race.competitors.len(), 10);
        let initial = resolve_inputs(&first, &catalog).unwrap();
        let mut changed = first;
        let player = changed
            .input
            .race
            .competitors
            .iter_mut()
            .find(|c| c.is_player)
            .unwrap();
        player.tuning.engine_points -= 1.0;
        player.tuning.chassis_points += 1.0;
        let other = resolve_inputs(&changed, &catalog).unwrap();
        for (id, input) in &initial {
            assert!(input.longitudinal_energy.is_some());
            assert_eq!(input.state.tire_temp, 70.0);
            assert_eq!(
                input.thermal_physics_v2.as_ref().unwrap().compounds.len(),
                3
            );
            assert!(input.vehicle.tire.wear_grip_curve.is_some());
            if id != "player" {
                assert_eq!(
                    canonical_json_digest(input).unwrap(),
                    canonical_json_digest(&other[id]).unwrap()
                );
            }
        }
    }
    #[test]
    fn short_incremental_stream_has_real_energy_channels_and_all_ten_cars() {
        let catalog = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let req = prepare_request(request(1, true), &catalog).unwrap();
        let mut session = start(req, &catalog, false).unwrap();
        session.advance().unwrap();
        let lap = session
            .competitors
            .iter()
            .find(|c| c.is_player)
            .unwrap()
            .latest_lap
            .as_ref()
            .unwrap();
        let shaft: f64 = lap
            .solution
            .energy_power_points
            .iter()
            .zip(lap.solution.t.windows(2))
            .map(|(p, t)| p.shaft_w * (t[1] - t[0]))
            .sum();
        assert!(
            (shaft
                - lap
                    .longitudinal_energy_v1
                    .as_ref()
                    .unwrap()
                    .engine_shaft_work_j)
                .abs()
                < 1e-5
        );
        let digest = canonical_json_digest(&lap.solution).unwrap();
        let mut copy = lap.solution.clone();
        copy.energy_power_points.clear();
        assert_eq!(digest, canonical_json_digest(&copy).unwrap());
        let output = session.collect().unwrap();
        assert_eq!(output.standings.len(), 10);
        assert!(output.standings.iter().all(|r| r.laps_completed == 2));
        assert!(
            output
                .player_batches
                .iter()
                .flat_map(|b| &b.frames)
                .all(|f| f
                    .samples
                    .iter()
                    .all(|s| ![5008, 5009].contains(&s.parameter_id)))
        );
    }
    #[test]
    fn pit_instruction_uses_compiled_compound_and_replays_exactly() {
        use crate::control_prototype::{
            ControlStep, LocalControlConfig, LocalControlledRacingSession, reference_proposal,
        };
        for catalog in [
            RacingCatalogSnapshot::embedded_qualified_career().unwrap(),
            RacingCatalogSnapshot::embedded_validated_career().unwrap(),
        ] {
            let mut input = request(1, true);
            input.input.race.laps = 3;
            input
                .input
                .race
                .competitors
                .iter_mut()
                .find(|c| c.is_player)
                .unwrap()
                .stint_strategy
                .as_mut()
                .unwrap()
                .stints[0]
                .laps = 3;
            let input = prepare_request(input, &catalog).unwrap();
            let config:LocalControlConfig=serde_json::from_value(serde_json::json!({"execution_id":"qualified-pit-test","runtime_digest":Digest::from_bytes(b"qualified-test-runtime"),
            "physics":"pitgun.local-qualified-career/v1","decision_laps":[1],"allowed_tire_ids":["hard","medium","soft"]})).unwrap();
            let mut session = LocalControlledRacingSession::start(
                input.clone(),
                &catalog,
                crate::service_control::empty_timeline(),
                config.clone(),
            )
            .unwrap();
            let mut history = Vec::new();
            let output = loop {
                match session.advance().unwrap() {
                    ControlStep::AwaitingDecision(observation) => history.push(
                        session
                            .propose(reference_proposal(&observation, 1, "hard").unwrap())
                            .unwrap(),
                    ),
                    ControlStep::Batch(batch) => {
                        if let Some(out) = batch.records().iter().find_map(|r| match r.event() {
                            IncrementalExecutionStreamEventV1::Complete(out) => Some(out.clone()),
                            _ => None,
                        }) {
                            break out;
                        }
                    }
                }
            };
            assert_eq!(output.player_pit_laps, vec![2]);
            let replay = crate::control_prototype::replay(
                input,
                &catalog,
                crate::service_control::empty_timeline(),
                config,
                &history,
            )
            .unwrap();
            assert_eq!(
                canonical_json_digest(&output).unwrap(),
                canonical_json_digest(&replay).unwrap()
            );
        }
    }
    #[test]
    fn physical_inputs_match_the_sealed_native_campaign_exactly() {
        let catalog = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let vectors: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../experiments/qualified_career_v1/native-reference-v1.json"
        )))
        .unwrap();
        for vector in vectors["vectors"].as_array().unwrap() {
            let request = prepare_request(
                serde_json::from_value(vector["request"].clone()).unwrap(),
                &catalog,
            )
            .unwrap();
            for (actor, input) in resolve_inputs(&request, &catalog).unwrap() {
                assert_eq!(
                    canonical_json_digest(&input).unwrap().to_string(),
                    vector["expected"][&actor]["physical_input_digest"]
                        .as_str()
                        .unwrap(),
                    "{} {actor}",
                    vector["circuit"]
                );
            }
        }
    }
    #[test]
    fn unsupported_era_is_rejected_before_computation() {
        let catalog = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let mut req = request(1, true);
        req.era = Some(3);
        assert!(prepare_request(req, &catalog).is_err());
    }
    #[test]
    fn presentation_geometry_and_service_loss_cannot_override_qualification() {
        let catalog = RacingCatalogSnapshot::embedded_qualified_career().unwrap();
        let mut req = request(1, true);
        req.input.pit_strategy = Some(PitStrategyConfig {
            player_pit_laps: vec![],
            pit_loss_ms: Some(0),
        });
        assert!(
            prepare_request(req, &catalog)
                .unwrap_err()
                .contains("catalog geometry")
        );
        let mut wire = serde_json::to_value(request(1, true)).unwrap();
        wire["input"]["track_profile"] = serde_json::json!({
            "s":[0.,100.],"x":[0.,100.],"y":[0.,0.]
        });
        let req = serde_json::from_value(wire).unwrap();
        assert!(
            prepare_request(req, &catalog)
                .unwrap_err()
                .contains("catalog geometry")
        );
    }
}
