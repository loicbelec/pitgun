//! Explicit I/II bridge from the frozen native candidate to incremental Racing.
//! Catalog resources select the physics. No coefficient, seed or pace fitting here.
use crate::thermal_career::{ThermalCareerPolicyV1, resolve_thermal_career_v1};
use crate::thermal_driver::{
    ThermalDriverPolicyV1, apply_thermal_driver_v1, resolve_thermal_driver_resource_v1,
};
use crate::tire_performance::{TirePerformanceProfileV1, compile_tire_performance_v1};
use crate::*;
use pitgun_contract::Digest;
#[cfg(feature = "local-stint-windows-v1")]
mod rival_windows;
use pitgun_racing_solver::lap_boundary::{
    BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1,
};

const VALIDATED_BYTES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../catalogs/racing/v1.10.3/simulation/qualified-career/profile-v1.json"
));

// Several modules read this profile. Keep one data segment in the WASM.
pub(crate) static FIVE_ERA_BYTES: &[u8] = include_bytes!(concat!(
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
#[cfg(feature = "signed-power-units-v1")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineProgramme {
    pub route: EngineRoute,
    pub bonus: Option<ProgrammeBonus>,
}

#[cfg(feature = "signed-power-units-v1")]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineRoute {
    Supplier,
    Internal,
}

#[cfg(feature = "signed-power-units-v1")]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgrammeBonus {
    Engine,
    Cooling,
}

/// Validate the declared offset without awarding it a second time. This
/// competition verifies simulation inputs, not ownership of a career save.
#[cfg(feature = "signed-power-units-v1")]
fn check_programme(
    input: &crate::RunRaceInput,
    snapshot: &RacingCatalogSnapshot,
) -> Result<(), String> {
    let player = input.competitor_vehicle_components.get("player");
    let works = player.and_then(|car| car.chassis_id.as_deref())
        == Some(crate::works_engines::preview::CARBON_ID);
    let signed = CareerRuntime::for_catalog(snapshot) == CareerRuntime::PowerUnits;
    let Some(programme) = input.engine_programme_v1.as_ref() else {
        return if signed && works {
            Err("missing works engine programme".into())
        } else {
            Ok(())
        };
    };
    if !signed
        || !(input.era == 4 && works || input.era == 5)
        || (programme.route == EngineRoute::Supplier
            && programme.bonus != Some(ProgrammeBonus::Engine))
    {
        return Err("engine programme does not match the admitted car".into());
    }
    let player = input
        .race
        .competitors
        .iter()
        .find(|c| c.is_player)
        .ok_or("missing player")?;
    match programme.bonus {
        Some(ProgrammeBonus::Engine) if player.tuning.engine_points < 1. => {
            Err("engine bonus missing from preparation".into())
        }
        Some(ProgrammeBonus::Cooling) if player.tuning.cooling_points < 1. => {
            Err("cooling bonus missing from preparation".into())
        }
        _ => Ok(()),
    }
}

/// Bind the new service to an immutable release, even though its resource
/// bytes are shared with the previous career. No global migration of old runs.
pub fn is_power_units_model(model: &ArtifactIdentity) -> bool {
    #[cfg(feature = "signed-power-units-v1")]
    {
        *model == power_units_model_identity()
    }
    #[cfg(not(feature = "signed-power-units-v1"))]
    {
        let _ = model;
        false
    }
}

#[cfg(feature = "signed-power-units-v1")]
pub fn power_units_model_identity() -> ArtifactIdentity {
    let candidate = CareerRuntime::PowerUnits.preview_identity();
    ArtifactIdentity {
        id: candidate.id,
        version: "0.17.0".parse().unwrap(),
        digest: canonical_json_digest(&(
            "pitgun.racing.signed-power-units/v1",
            candidate.digest,
            POWER_RELEASE,
        ))
        .unwrap(),
    }
}

const POWER_RELEASE: &str = include_str!("../../../catalogs/racing/v1.11.0/release.json");

pub fn model_identity_for(snapshot: &RacingCatalogSnapshot) -> Result<ArtifactIdentity, String> {
    profile(snapshot)?;
    if snapshot.release_identity().version.to_string() == "1.11.0" {
        if snapshot.qualified_career_profile_bytes() != Some(FIVE_ERA_BYTES)
            || snapshot.release_identity()
                != &serde_json::from_str::<pitgun_contract::CatalogReleaseIdentityV1>(POWER_RELEASE)
                    .unwrap()
        {
            return Err("unrecognized power units release".into());
        }
        #[cfg(feature = "signed-power-units-v1")]
        return Ok(power_units_model_identity());
        #[cfg(not(feature = "signed-power-units-v1"))]
        return Err("signed power units support not compiled".into());
    }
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
        || is_power_units_model(model)
}

/// Normalize only the two governed Era IV overlays to their base car for
/// catalog capability validation. The signed input retains the real IDs.
/// start_with_runtime repeats the grid and compound checks before admission.
pub fn base_components_for_validation(
    snapshot: &RacingCatalogSnapshot,
    era: i32,
    actor: &str,
    selection: &pitgun_racing_contract::VehicleComponentSelectionV1,
) -> Result<pitgun_racing_contract::VehicleComponentSelectionV1, String> {
    #[cfg(feature = "signed-power-units-v1")]
    if era == 4
        && CareerRuntime::for_catalog(snapshot) == CareerRuntime::PowerUnits
        && selection.chassis_id.as_deref() == Some(crate::works_engines::preview::CARBON_ID)
    {
        let architecture =
            crate::works_engines::preview::architecture(actor, selection.engine_id.as_deref())?;
        if selection.engine_id.as_deref() != Some(architecture.component()) {
            return Err("unrecognized works engine for actor".into());
        }
        let mut baseline = selection.clone();
        baseline.chassis_id = None;
        baseline.engine_id = Some("v6t".into());
        return Ok(baseline);
    }
    let _ = (snapshot, era, actor);
    Ok(selection.clone())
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
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<RunRaceRequest, String> {
    prepare_for_runtime(request, snapshot, CareerRuntime::for_catalog(snapshot))
}

fn prepare_for_runtime(
    mut request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    runtime: CareerRuntime,
) -> Result<RunRaceRequest, String> {
    #[cfg(feature = "local-stint-windows-v1")]
    let stagger_stops = runtime == CareerRuntime::PowerUnits;
    #[cfg(feature = "signed-power-units-v1")]
    check_programme(&request.input, snapshot)?;
    let runtime = runtime.for_request(&request, snapshot)?;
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
        #[cfg(feature = "local-works-v5")]
        let allocation = if runtime == CareerRuntime::WorksGrid && runtime.preview(snapshot, era) {
            crate::works_engines::preview::reallocate(&case.actor, allocation)?
        } else {
            allocation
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
        let downforce = case.downforce;
        #[cfg(feature = "local-works-v7")]
        let downforce = if runtime == CareerRuntime::WorksGrid && runtime.preview(snapshot, era) {
            crate::works_engines::preview::RIVAL_WING.setting(&context.circuit, downforce)?
        } else {
            downforce
        };
        let competitor: CompetitorSpec = serde_json::from_value(serde_json::json!({
            "id":case.actor,"name":person.name,"team_id":format!("FIXED_{}",case.actor),"is_player":false,
            "driver_id":"balanced_reference","budget_cap":points.iter().sum::<f64>(),
            "tuning":{"aero_points":points[0],"chassis_points":points[1],"engine_points":points[2],"cooling_points":points[3],"gear_ratio_slider":case.gear,"downforce_slider":downforce},"stint_strategy":strategy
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
    #[cfg(feature = "local-hybrid-v8")]
    if runtime == CareerRuntime::ModernGrid && runtime.preview(snapshot, era) {
        // Bind the chassis explicitly for every entrant before replay checks.
        // The engine, aero, tire and hybrid entitlement remain independent.
        let components = &mut request.input.competitor_vehicle_components;
        components
            .entry("player".into())
            .or_insert_with(|| VehicleComponentSelectionV1 {
                schema_version: pitgun_racing_contract::VehicleComponentSelectionVersion::V1,
                engine_id: None,
                aero_id: None,
                chassis_id: None,
                tire_id: None,
            });
        for car in components.values_mut() {
            car.chassis_id = Some(MODERN_CHASSIS.into());
        }
    }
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
                initial_charge(bindings, engine, runtime.mixed_grid(snapshot, era))?
            } else {
                *energy
                    .initial_fuel_kg_by_era
                    .get(&era_key)
                    .ok_or("missing early common charge")?
            }
        }
        None => p.initial_fuel_mass_kg,
    });
    #[cfg(feature = "local-works-v2")]
    if runtime == CareerRuntime::WorksGrid && runtime.preview(snapshot, era) {
        use crate::works_engines::preview::{CARBON_ID, architecture};
        if request.input.hybrid_deployment_mode_v1.is_some() {
            return Err("the local works class has no electrical controls".into());
        }
        #[cfg(feature = "local-works-v4")]
        if laps == full_laps {
            for car in request
                .input
                .race
                .competitors
                .iter_mut()
                .filter(|c| !c.is_player)
            {
                if let Some(plan) = crate::works_engines::preview::rival_plan(&car.id, laps) {
                    car.stint_strategy = Some(plan);
                }
            }
        }
        let components = &mut request.input.competitor_vehicle_components;
        if components.len() != 10 || !components.contains_key("player") {
            return Err("incomplete local works field".into());
        }
        for (actor, car) in components {
            let engine = architecture(actor, car.engine_id.as_deref())?;
            car.engine_id = Some(engine.component().into());
            if cfg!(feature = "local-works-v3") {
                // The game selects the player's chassis from the admitted
                // weekend. Opponents always get the identical class hardware.
                if actor == "player" && car.chassis_id.as_deref() != Some(CARBON_ID) {
                    return Err("the Era IV carbon grid requires Carbon Monocoque".into());
                }
                car.chassis_id = Some(CARBON_ID.into());
            }
            if actor == "player" {
                request.input.initial_fuel_mass_kg = Some(engine.fuel());
            }
        }
    }
    // Apply after the Works overrides, strictly to the unsigned client.
    #[cfg(feature = "local-stint-windows-v1")]
    if stagger_stops && laps == full_laps {
        rival_windows::apply(&p, &context.circuit, &mut request.input.race.competitors)?;
    }
    Ok(request)
}

// In the local mixed-grid preview the top-level field is the PLAYER's
// charge. Each resolved opponent gets its own, from its installed hardware.
// Previous binaries, signed evidence and catalog bytes retain common charge.
const RETAINED_TURBO_KG: f64 = 120.;

#[cfg(feature = "local-hybrid-v8")]
const MODERN_CHASSIS: &str = "f1_2026";

fn initial_charge(
    bindings: &BTreeMap<String, f64>,
    engine: &str,
    mixed: bool,
) -> Result<f64, String> {
    let installed = *bindings
        .get(engine)
        .ok_or("missing installed-engine charge")?;
    Ok(if mixed && engine == "v6t" {
        RETAINED_TURBO_KG
    } else {
        installed
    })
}

#[cfg(feature = "local-hybrid-v7")]
mod efficiency;

#[cfg(feature = "local-hybrid-v6")]
fn works_flow_limit_w(p: &QualifiedCareerProfile) -> Result<f64, String> {
    p.hybrid_bindings_by_engine
        .get("v6t_hybrid")
        .and_then(|id| p.hybrid_hardware.as_ref()?.hardware.get(id))
        .and_then(|hardware| hardware.fuel_energy_flow_limit_w)
        .ok_or_else(|| "missing works fuel energy flow".into())
}

#[cfg(feature = "local-hybrid-v6")]
fn apply_grid_supply(
    input: &mut ResolvedSimulationRequestV3,
    engine: &str,
    p: &QualifiedCareerProfile,
) -> Result<(), String> {
    let policy = p
        .energy_hardware
        .as_ref()
        .ok_or("mixed grid requires energy policy")?;
    let bindings = policy
        .initial_fuel_kg_by_player_engine_by_era
        .get("5")
        .ok_or("missing era V charges")?;
    input.state.fuel_mass = initial_charge(bindings, engine, true)?;
    if engine != "v6t" {
        return Ok(());
    }

    // At gross efficiency, 120 kg * 42.8 MJ/kg * 34% is within 0.2% of
    // 100 kg * 41.5 MJ/kg * 42%. Give both the same full-flow duration.
    // This is an era V game rule, not a reconstruction of an FIA formula.
    let works = "v6t_hybrid";
    let flow = works_flow_limit_w(p)?;
    let binding = policy
        .engines
        .get(works)
        .ok_or("missing works energy binding")?;
    let revision = policy
        .energy
        .engine_revisions
        .get(&binding.energy_revision)
        .ok_or("missing works energy revision")?;
    let lhv = policy
        .energy
        .fuels
        .get(&revision.fuel_id)
        .ok_or("missing works fuel")?
        .lower_heating_value_j_per_kg;
    let duration = initial_charge(bindings, works, true)? * lhv / flow;
    let fuel = input
        .fuel_mass
        .as_mut()
        .ok_or("missing combustion parameters")?;
    let max_mass_flow = input.state.fuel_mass / duration;
    let limit = (max_mass_flow - fuel.idle_fuel_flow_kg_per_s) * 3_600_000.
        / fuel.brake_specific_fuel_consumption_kg_per_kwh;
    fuel.maximum_ice_shaft_power_w = Some(limit);
    fuel.validate()
}

/// Per-car input before running a lap.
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
    resolve_for_runtime(request, snapshot, CareerRuntime::for_catalog(snapshot))
}

#[cfg(all(feature = "local-hybrid-v6", not(target_arch = "wasm32")))]
pub fn preview_mixed_grid(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<BTreeMap<String, QualifiedResolvedCarV1>, String> {
    let prepared = prepare_for_runtime(request, snapshot, CareerRuntime::MixedGrid)?;
    resolve_for_runtime(&prepared, snapshot, CareerRuntime::MixedGrid)
}

#[cfg(all(feature = "local-hybrid-v7", not(target_arch = "wasm32")))]
pub fn preview_efficiency(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<BTreeMap<String, QualifiedResolvedCarV1>, String> {
    let prepared = prepare_for_runtime(request, snapshot, CareerRuntime::Efficiency)?;
    resolve_for_runtime(&prepared, snapshot, CareerRuntime::Efficiency)
}

#[cfg(all(feature = "local-hybrid-v8", not(target_arch = "wasm32")))]
pub fn preview_modern_grid(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
) -> Result<BTreeMap<String, QualifiedResolvedCarV1>, String> {
    let prepared = prepare_for_runtime(request, snapshot, CareerRuntime::ModernGrid)?;
    resolve_for_runtime(&prepared, snapshot, CareerRuntime::ModernGrid)
}

fn resolve_for_runtime(
    request: &RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    _runtime: CareerRuntime,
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
    #[cfg(feature = "local-hybrid-v6")]
    let mixed = _runtime.mixed_grid(snapshot, request.input.era);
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
                #[cfg(feature = "local-hybrid-v6")]
                if mixed {
                    apply_grid_supply(&mut input, &car.engine_id, &p)?;
                }
                let _radiator = crate::cooling_hardware::apply_cooling_hardware_v1(
                    &mut input,
                    &energy.cooling,
                    &car.engine_id,
                    &binding.radiator_revision,
                    car.cooling_development_fraction,
                )?;
                #[cfg(feature = "local-hybrid-v7")]
                if mixed && _runtime != CareerRuntime::MixedGrid {
                    efficiency::apply(&mut input, &p, &_radiator, competitor.tuning.engine_points)?;
                }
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

#[cfg(all(
    target_arch = "wasm32",
    any(
        all(feature = "local-hybrid-v2", feature = "local-hybrid-v3"),
        all(
            feature = "local-hybrid-v4",
            any(feature = "local-hybrid-v2", feature = "local-hybrid-v3")
        )
    )
))]
compile_error!("choose exactly one local hybrid preview");

/// Local WASM builds choose the experiment before any race request.
/// Native services and historical workloads always enter through `start`.
pub(crate) const LOCAL_HYBRID_PREVIEW: bool = cfg!(all(
    target_arch = "wasm32",
    any(
        feature = "local-hybrid-v2",
        feature = "local-hybrid-v3",
        feature = "local-hybrid-v4"
    )
));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CareerRuntime {
    Reference,
    #[cfg(feature = "career-power-units-v1")]
    PowerUnits,
    HybridPreview,
    HybridHorizon,
    HybridTactics,
    HybridLive,
    #[cfg(feature = "local-hybrid-v6")]
    MixedGrid,
    #[cfg(feature = "local-hybrid-v7")]
    Efficiency,
    #[cfg(feature = "local-hybrid-v8")]
    ModernGrid,
    #[cfg(feature = "local-works-v2")]
    WorksGrid,
}

impl CareerRuntime {
    pub(crate) fn for_catalog(snapshot: &RacingCatalogSnapshot) -> Self {
        #[cfg(feature = "signed-power-units-v1")]
        if snapshot.release_identity().version.to_string() == "1.11.0" {
            return Self::PowerUnits;
        }
        let _ = snapshot;
        Self::Reference
    }

    /// The client uses its own compiled policy. Native service entry points
    /// resolve the matching policy from the admitted catalog.
    pub(crate) fn client() -> Self {
        #[cfg(feature = "career-power-units-v1")]
        return Self::PowerUnits;
        #[cfg(not(feature = "career-power-units-v1"))]
        Self::local()
    }

    /// Selection uses the admitted car, never garage display state or a URL.
    /// Keep a normal IV weekend with its V6 until the player chooses a programme.
    fn for_request(
        self,
        _request: &RunRaceRequest,
        _snapshot: &RacingCatalogSnapshot,
    ) -> Result<Self, String> {
        #[cfg(feature = "career-power-units-v1")]
        if self == Self::PowerUnits {
            use crate::works_engines::Architecture::{V10, V12};
            use crate::works_engines::preview::CARBON_ID;
            let input = &_request.input;
            let era = _request.era.unwrap_or(input.era);
            if _snapshot.qualified_career_profile_bytes() != Some(FIVE_ERA_BYTES)
                || !(1..=5).contains(&era)
                || era != input.era
            {
                return Err(
                    "power units require the pinned five-era profile and one consistent era".into(),
                );
            }
            let player = input.competitor_vehicle_components.get("player");
            let engine = player.and_then(|car| car.engine_id.as_deref());
            let carbon = player.and_then(|car| car.chassis_id.as_deref()) == Some(CARBON_ID);
            let works = [V10, V12]
                .iter()
                .any(|unit| Some(unit.component()) == engine);
            if works != carbon || (works && era != 4) {
                return Err("the V10 and V12 require the Era IV carbon car".into());
            }
            if (engine == Some("v6t_hybrid") && era != 5)
                || (input.hybrid_plan_v4.is_some() && engine != Some("v6t_hybrid"))
            {
                return Err("electric assistance requires the Era V hybrid".into());
            }
            return Ok(match era {
                4 if works => Self::WorksGrid,
                5 => Self::ModernGrid,
                _ => Self::Reference,
            });
        }
        Ok(self)
    }

    pub(crate) fn local() -> Self {
        #[cfg(feature = "local-works-v2")]
        if cfg!(target_arch = "wasm32") {
            return Self::WorksGrid;
        }
        #[cfg(feature = "local-hybrid-v8")]
        if cfg!(target_arch = "wasm32") {
            return Self::ModernGrid;
        }
        #[cfg(feature = "local-hybrid-v7")]
        if cfg!(target_arch = "wasm32") {
            return Self::Efficiency;
        }
        #[cfg(feature = "local-hybrid-v6")]
        if cfg!(target_arch = "wasm32") {
            return Self::MixedGrid;
        }
        if cfg!(all(target_arch = "wasm32", feature = "local-hybrid-v5")) {
            Self::HybridLive
        } else if cfg!(all(target_arch = "wasm32", feature = "local-hybrid-v4")) {
            Self::HybridTactics
        } else if cfg!(all(target_arch = "wasm32", feature = "local-hybrid-v3")) {
            Self::HybridHorizon
        } else if LOCAL_HYBRID_PREVIEW {
            Self::HybridPreview
        } else {
            Self::Reference
        }
    }

    fn preview(self, snapshot: &RacingCatalogSnapshot, era: i32) -> bool {
        #[cfg(feature = "local-works-v2")]
        if self == Self::WorksGrid {
            return era == 4 && snapshot.qualified_career_profile_bytes() == Some(FIVE_ERA_BYTES);
        }
        self != Self::Reference
            && era == 5
            && snapshot.qualified_career_profile_bytes() == Some(FIVE_ERA_BYTES)
    }

    #[cfg(feature = "local-hybrid-v6")]
    fn per_engine(self) -> bool {
        match self {
            Self::MixedGrid => true,
            #[cfg(feature = "local-hybrid-v7")]
            Self::Efficiency => true,
            #[cfg(feature = "local-hybrid-v8")]
            Self::ModernGrid => true,
            _ => false,
        }
    }

    fn mixed_grid(self, snapshot: &RacingCatalogSnapshot, era: i32) -> bool {
        #[cfg(feature = "local-hybrid-v6")]
        {
            self.per_engine() && self.preview(snapshot, era)
        }
        #[cfg(not(feature = "local-hybrid-v6"))]
        {
            let _ = (snapshot, era);
            false
        }
    }

    pub(crate) fn model(
        self,
        snapshot: &RacingCatalogSnapshot,
        era: i32,
    ) -> Result<ArtifactIdentity, String> {
        let reference = model_identity_for(snapshot)?;
        #[cfg(feature = "signed-power-units-v1")]
        if is_power_units_model(&reference) {
            if self != Self::PowerUnits || !(1..=5).contains(&era) {
                return Err("runtime does not support this power units release".into());
            }
            return Ok(reference);
        }
        #[cfg(feature = "career-power-units-v1")]
        if self == Self::PowerUnits {
            if reference != five_era_model_identity() || !(1..=5).contains(&era) {
                return Err("power units require the five-era model".into());
            }
            return Ok(self.preview_identity());
        }
        Ok(if self.preview(snapshot, era) {
            self.preview_identity()
        } else {
            reference
        })
    }

    fn preview_identity(self) -> ArtifactIdentity {
        let parent = five_era_model_identity();
        let (version, law) = match self {
            Self::Reference => return parent,
            #[cfg(feature = "career-power-units-v1")]
            Self::PowerUnits => {
                let works = Self::WorksGrid.preview_identity();
                let modern = Self::ModernGrid.preview_identity();
                return ArtifactIdentity {
                    id: parent.id,
                    version: if cfg!(feature = "local-stint-windows-v1") {
                        "0.17.0-local.stints.1"
                    } else {
                        "0.17.0-rc.1"
                    }
                    .parse()
                    .unwrap(),
                    digest: canonical_json_digest(&(
                        if cfg!(feature = "local-stint-windows-v1") {
                            "pitgun.racing.power-units/v1+stint-windows/v1"
                        } else {
                            "pitgun.racing.power-units/v1"
                        },
                        parent.digest,
                        works.digest,
                        modern.digest,
                        five_era_profile_identity().digest,
                    ))
                    .unwrap(),
                };
            }
            Self::HybridPreview => ("0.16.8-local.hybrid.2", "local-hybrid-v2:with-coasting"),
            Self::HybridHorizon => ("0.16.8-local.hybrid.3", "local-hybrid-v3:horizon"),
            Self::HybridTactics => ("0.16.8-local.hybrid.4", "local-hybrid-v4:tactics"),
            Self::HybridLive => ("0.16.8-local.hybrid.5", "local-hybrid-v5:live"),
            #[cfg(feature = "local-hybrid-v6")]
            Self::MixedGrid => (
                "0.16.8-local.hybrid.6",
                "local-hybrid-v6:mixed-grid:120kg:equal-flow-duration:peak-attack",
            ),
            #[cfg(feature = "local-hybrid-v7")]
            Self::Efficiency => (
                "0.16.8-local.hybrid.7",
                "local-hybrid-v7:mixed-grid:120kg:equal-flow-duration:peak-attack:eta8:radiator65-55-60-75",
            ),
            #[cfg(feature = "local-hybrid-v8")]
            Self::ModernGrid => (
                "0.16.8-local.hybrid.8",
                "local-hybrid-v8:mixed-grid:120kg:equal-flow-duration:peak-attack:eta8:radiator65-55-60-75:chassis-f1_2026",
            ),
            #[cfg(all(feature = "local-works-v2", not(feature = "local-works-v3")))]
            Self::WorksGrid => (
                "0.16.8-local.works.2",
                "works-iv:v2:3500:525-540:matched-work:grid1",
            ),
            #[cfg(all(feature = "local-works-v3", not(feature = "local-works-v4")))]
            Self::WorksGrid => (
                "0.16.8-local.works.3",
                "works-iv:v3:3500:525-540:matched-work:grid1:carbon-monocoque-v1:784kg",
            ),
            #[cfg(all(feature = "local-works-v4", not(feature = "local-works-v5")))]
            Self::WorksGrid => (
                "0.16.8-local.works.4",
                "works-iv:v4:3500:525-540:matched-work:grid1:carbon-monocoque-v1:784kg:race-roster-v1",
            ),
            #[cfg(all(feature = "local-works-v5", not(feature = "local-works-v6")))]
            Self::WorksGrid => (
                "0.16.8-local.works.5",
                "works-iv:v5:3500:525-540:matched-work:grid1:carbon-monocoque-v1:784kg:race-roster-v1:compact:allocation-v1",
            ),
            #[cfg(all(feature = "local-works-v6", not(feature = "local-works-v7")))]
            Self::WorksGrid => (
                "0.16.8-local.works.6",
                "works-iv:v6:3500:525-540:matched-work:grid1:carbon-monocoque-v1:784kg:race-roster-v1:compact:allocation-v1:final-drive-70-95",
            ),
            #[cfg(feature = "local-works-v7")]
            Self::WorksGrid => (
                "0.16.8-local.works.7",
                "works-iv:v7:3500:525-540:matched-work:grid1:carbon-monocoque-v1:784kg:race-roster-v1:compact:allocation-v1:final-drive-70-95:wing-density-strong-v1",
            ),
        };
        ArtifactIdentity {
            id: parent.id,
            version: version.parse().unwrap(),
            digest: Digest::from_bytes(format!("pitgun.racing:{law}:{}", parent.digest).as_bytes()),
        }
    }
}

pub fn start(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    pit_windows: bool,
) -> Result<IncrementalRacingSession, String> {
    start_with_runtime(
        request,
        snapshot,
        pit_windows,
        CareerRuntime::for_catalog(snapshot),
    )
}

/// The lineage diagnostic and the simulation must describe the same engine,
/// including its fuel, cooling and transmission after the catalog baseline.
fn session_inputs(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    runtime: CareerRuntime,
) -> Result<(RunRaceRequest, BTreeMap<String, QualifiedResolvedCarV1>), String> {
    #[cfg(feature = "local-works-v2")]
    let preview = runtime.preview(snapshot, request.input.era);
    #[cfg(feature = "local-works-v2")]
    let (request, works) = if runtime == CareerRuntime::WorksGrid && preview {
        let mut baseline = request;
        let player = crate::works_engines::preview::baseline(&mut baseline)?;
        (baseline, Some(player))
    } else {
        (request, None)
    };
    let inputs = resolve_for_runtime(&request, snapshot, runtime)?;
    #[cfg(feature = "local-works-v2")]
    let inputs = if let Some(player) = works {
        let mut inputs = inputs;
        crate::works_engines::preview::equip(&request, player, &mut inputs)?;
        inputs
    } else {
        inputs
    };
    Ok((request, inputs))
}

pub(crate) fn start_with_runtime(
    request: RunRaceRequest,
    snapshot: &RacingCatalogSnapshot,
    pit_windows: bool,
    runtime: CareerRuntime,
) -> Result<IncrementalRacingSession, String> {
    use pitgun_racing_solver::hybrid_energy::HybridControlV2;
    let client = runtime;
    let runtime = runtime.for_request(&request, snapshot)?;
    let p = profile(snapshot)?;
    // Canonical input must already contain the fixed field before signing/replay.
    let prepared = prepare_for_runtime(request.clone(), snapshot, client)?;
    if canonical_json_digest(&prepared.input).map_err(|e| e.to_string())?
        != canonical_json_digest(&request.input).map_err(|e| e.to_string())?
    {
        return Err("qualified career input must be prepared before execution".into());
    }
    let preview = runtime.preview(snapshot, request.input.era);
    let (request, mut inputs) = session_inputs(request, snapshot, runtime)?;
    #[cfg(any(
        test,
        feature = "career-power-units-v1",
        all(target_arch = "wasm32", feature = "local-hybrid-v4")
    ))]
    let plan = request.input.hybrid_plan_v4;
    #[cfg(not(any(
        test,
        feature = "career-power-units-v1",
        all(target_arch = "wasm32", feature = "local-hybrid-v4")
    )))]
    let plan: Option<pitgun_racing_solver::hybrid_energy::HybridPlanV4> = None;
    if let Some(order) = plan {
        if !preview
            || !(runtime.mixed_grid(snapshot, request.input.era)
                || matches!(
                    runtime,
                    CareerRuntime::HybridTactics | CareerRuntime::HybridLive
                ))
            || request.input.hybrid_deployment_mode_v1.is_some()
            || !inputs.get("player").is_some_and(|c| c.hybrid.is_some())
        {
            return Err(
                "hybrid plan requires local Works hybrid tactics and no legacy command".into(),
            );
        }
        order.validate(request.input.race.laps)?;
    }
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
        pit_windows,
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
        // Resolve hardware per car. Keep the bounded stream for every rival.
        car.solver = match (car.is_player, resolved.hybrid.map(|h| h.energy)) {
            #[cfg(feature = "local-hybrid-v6")]
            (true, Some(h)) if preview && runtime.per_engine() => {
                ResolvedSimulationSessionV3::new_hybrid_control_v6(boundary, pit_windows, h, plan)
            }
            #[cfg(feature = "local-hybrid-v6")]
            (false, Some(h)) if preview && runtime.per_engine() => {
                ResolvedSimulationSessionV3::new_hybrid_control_lap_stream_v6(boundary, h)
            }
            (true, Some(h)) if preview && runtime == CareerRuntime::HybridLive => {
                ResolvedSimulationSessionV3::new_hybrid_control_v5(boundary, pit_windows, h, plan)
            }
            (false, Some(h)) if preview && runtime == CareerRuntime::HybridLive => {
                ResolvedSimulationSessionV3::new_hybrid_control_lap_stream_v5(boundary, h, None)
            }
            (true, Some(h)) if preview && runtime == CareerRuntime::HybridTactics => {
                ResolvedSimulationSessionV3::new_hybrid_control_v4(boundary, pit_windows, h, plan)
            }
            (false, Some(h)) if preview && runtime == CareerRuntime::HybridTactics => {
                ResolvedSimulationSessionV3::new_hybrid_control_lap_stream_v4(boundary, h, None)
            }
            (true, Some(h)) if preview && runtime == CareerRuntime::HybridHorizon => {
                ResolvedSimulationSessionV3::new_hybrid_control_v3(boundary, pit_windows, h)
            }
            (false, Some(h)) if preview && runtime == CareerRuntime::HybridHorizon => {
                ResolvedSimulationSessionV3::new_hybrid_control_lap_stream_v3(boundary, h)
            }
            (true, Some(h)) if preview => ResolvedSimulationSessionV3::new_hybrid_control_v2(
                boundary,
                pit_windows,
                h,
                HybridControlV2::WithCoasting,
            ),
            (false, Some(h)) if preview => {
                ResolvedSimulationSessionV3::new_hybrid_control_lap_stream_v2(
                    boundary,
                    h,
                    HybridControlV2::WithCoasting,
                )
            }
            (true, Some(h)) => ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(
                boundary,
                pit_windows,
                h,
            ),
            (true, None) => {
                ResolvedSimulationSessionV3::new_boundary_diagnostic(boundary, pit_windows)
            }
            (false, h) => ResolvedSimulationSessionV3::new_boundary_lap_stream(boundary, h),
        }?;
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
        start_with_runtime(
            parse_run_race_request(&input_json)?,
            &snapshot,
            false,
            CareerRuntime::client(),
        )?
        .collect()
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
        prepare_for_runtime(
            parse_run_race_request(&input_json)?,
            &snapshot,
            CareerRuntime::client(),
        )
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
        let client = CareerRuntime::client();
        let request = prepare_for_runtime(parse_run_race_request(&input_json)?, &catalog, client)?;
        let runtime = client.for_request(&request, &catalog)?;
        let (_, cars) = session_inputs(request, &catalog, runtime)?;
        let inputs: BTreeMap<_, _> = cars.iter().map(|(id, car)| (id, &car.input)).collect();
        let digests: BTreeMap<_, _> = inputs
            .iter()
            .map(|(id, input)| {
                Ok((
                    *id,
                    canonical_json_digest(input).map_err(|e| e.to_string())?,
                ))
            })
            .collect::<Result<_, String>>()?;
        let mut result = serde_json::json!({"physical_inputs":digests});
        if profile(&catalog)?.hybrid_hardware.is_some() {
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
                    serde_json::to_value(&cars).map_err(|e| e.to_string())?;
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
    #[cfg(feature = "career-power-units-v1")]
    if CareerRuntime::client() == CareerRuntime::PowerUnits {
        let metadata = serde_json::json!({
            "model":CareerRuntime::PowerUnits.preview_identity(),
            "base_model":five_era_model_identity(), "profile":five_era_profile_identity(),
            "physics":"pitgun.racing.power-units/v1", "signed_service_admitted":false,
            "works_model":CareerRuntime::WorksGrid.preview_identity(),
            "modern_model":CareerRuntime::ModernGrid.preview_identity(),
            "works_grid":crate::works_engines::preview::metadata(),
            "era_v_chassis":MODERN_CHASSIS,"retained_turbo_kg":RETAINED_TURBO_KG,
        });
        #[cfg(feature = "local-stint-windows-v1")]
        let metadata = rival_windows::with_plans(metadata);
        #[cfg(feature = "signed-power-units-v1")]
        let metadata = {
            let mut m = metadata;
            m["model"] = serde_json::json!(power_units_model_identity());
            m["control_policy"] =
                serde_json::json!(crate::service_control::power_units_control_policy_identity());
            m["signed_service_admitted"] = serde_json::json!(true);
            m
        };
        return serialize_json(&metadata);
    }
    if LOCAL_HYBRID_PREVIEW {
        let runtime = CareerRuntime::local();
        #[cfg(feature = "local-works-v2")]
        if runtime == CareerRuntime::WorksGrid {
            return serialize_json(&serde_json::json!({
                "model":runtime.preview_identity(), "base_model":five_era_model_identity(),
                "profile":five_era_profile_identity(),"physics":"pitgun.local-qualified-career/v1",
                "signed_service_admitted":false, "scope":"Local era IV only, naturally aspirated works class",
                "works_grid":crate::works_engines::preview::metadata()
            }));
        }
        #[cfg(feature = "local-hybrid-v6")]
        if runtime.per_engine() {
            let scope = if runtime == CareerRuntime::MixedGrid {
                "Local era V only, per-engine supply and peak Attack"
            } else {
                "Local era V only, mixed grid, engine efficiency and cooling"
            };
            let metadata = serde_json::json!({
                "model":runtime.preview_identity(),"base_model":five_era_model_identity(),
                "profile":five_era_profile_identity(),"physics":"pitgun.local-qualified-career/v1",
                "signed_service_admitted":false,"scope":scope,
                "retained_turbo_kg":RETAINED_TURBO_KG,
            });
            #[cfg(feature = "local-hybrid-v8")]
            if runtime == CareerRuntime::ModernGrid {
                let mut metadata = metadata;
                metadata["era_v_chassis"] = MODERN_CHASSIS.into();
                metadata["scope"] =
                    "Local era V only, modern chassis for every car, V7 power units".into();
                return serialize_json(&metadata);
            }
            return serialize_json(&metadata);
        }
        let scope = if runtime == CareerRuntime::HybridTactics {
            "Local era V only, timed hybrid tactics over Balanced"
        } else if runtime == CareerRuntime::HybridHorizon {
            "Local era V only, Balanced with braking preview and paced deployment"
        } else {
            "Local era V only, Balanced with selective assist and coasting"
        };
        return serialize_json(&serde_json::json!({
            "model":runtime.preview_identity(), "base_model":five_era_model_identity(),
            "profile":five_era_profile_identity(), "physics":"pitgun.local-qualified-career/v1",
            "signed_service_admitted":false, "scope":scope,
        }));
    }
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
    #[cfg(feature = "signed-power-units-v1")]
    #[test]
    fn signed_power_units_pin_model_and_keep_the_previous_service_unchanged() {
        let catalog = RacingCatalogSnapshot::from_release_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalogs/racing/v1.11.0"
        ))
        .unwrap();
        let historical = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let model = service_model_identity_for(&catalog).unwrap();
        let metadata: Value = serde_json::from_str(&five_era_career_metadata_json()).unwrap();
        assert_eq!(metadata["model"], serde_json::to_value(&model).unwrap());
        assert_eq!(
            metadata["control_policy"],
            serde_json::json!(crate::service_control::power_units_control_policy_identity())
        );
        assert_eq!(model.version.to_string(), "0.17.0");
        assert!(
            catalog
                .manifest()
                .compatibility
                .validate_for(
                    &five_era_model_identity(),
                    pitgun_contract::ContractVersion::V1
                )
                .is_err()
        );
        assert_eq!(
            service_model_identity_for(&historical).unwrap(),
            five_era_model_identity()
        );
        assert_eq!(
            CareerRuntime::for_catalog(&historical),
            CareerRuntime::Reference
        );
        let mut r = two_lap_hybrid_request();
        r.input.engine_programme_v1 = Some(EngineProgramme {
            route: EngineRoute::Supplier,
            bonus: Some(ProgrammeBonus::Cooling),
        });
        assert!(prepare_request(r.clone(), &catalog).is_err());
        r.input.engine_programme_v1.as_mut().unwrap().route = EngineRoute::Internal;
        assert!(prepare_request(r.clone(), &historical).is_err());
        let canonical = prepare_request(r, &catalog).unwrap();
        let again = prepare_request(canonical.clone(), &catalog).unwrap();
        assert_eq!(
            canonical_json_digest(&canonical.input).unwrap(),
            canonical_json_digest(&again.input).unwrap()
        );
        assert_eq!(canonical.input.race.competitors.len(), 10);
    }

    fn two_lap_hybrid_request() -> RunRaceRequest {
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
        input
    }

    #[cfg(feature = "career-power-units-v1")]
    #[test]
    fn client_power_units_route_by_pinned_car_and_keep_preview_identity_separate() {
        use crate::works_engines::Architecture::{V10, V12};
        use crate::works_engines::preview::CARBON_ID;
        use pitgun_racing_solver::hybrid_energy::{HybridPlanV4, HybridTacticV4};
        let client = CareerRuntime::client();
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let old = RacingCatalogSnapshot::embedded_four_era().unwrap();
        let model = client.model(&catalog, 5).unwrap();
        #[cfg(not(feature = "local-stint-windows-v1"))]
        assert_eq!(model.version.to_string(), "0.17.0-rc.1");
        #[cfg(feature = "local-stint-windows-v1")]
        assert_eq!(model.version.to_string(), "0.17.0-local.stints.1");
        assert!(!is_service_model(&model));
        assert_eq!(
            model_identity_for(&catalog).unwrap(),
            five_era_model_identity()
        );
        assert_ne!(model, five_era_model_identity());
        assert!(client.model(&old, 4).is_err());
        let metadata: Value = serde_json::from_str(&five_era_career_metadata_json()).unwrap();
        #[cfg(not(feature = "signed-power-units-v1"))]
        assert_eq!(metadata["model"], serde_json::to_value(&model).unwrap());
        assert_eq!(
            metadata["signed_service_admitted"],
            cfg!(feature = "signed-power-units-v1")
        );
        assert_eq!(metadata["era_v_chassis"], MODERN_CHASSIS);
        assert_eq!(
            metadata["works_grid"]["opponents"]
                .as_object()
                .unwrap()
                .len(),
            9
        );
        for era in 1..=5 {
            assert_eq!(client.model(&catalog, era).unwrap(), model);
        }
        let mut r = two_lap_hybrid_request();
        assert_eq!(
            client.for_request(&r, &catalog).unwrap(),
            CareerRuntime::ModernGrid
        );
        assert!(client.for_request(&r, &old).is_err());
        r.era = Some(4);
        assert!(client.for_request(&r, &catalog).is_err());
        r.input.era = 4;
        assert!(client.for_request(&r, &catalog).is_err());
        r.input.race.track_id = "MONZA".into();
        r.input.hybrid_deployment_mode_v1 = None;
        let set = |r: &mut RunRaceRequest, engine: &str, chassis: Option<&str>| {
            let car = r
                .input
                .competitor_vehicle_components
                .get_mut("player")
                .unwrap();
            car.engine_id = Some(engine.into());
            car.chassis_id = chassis.map(String::from);
        };
        set(&mut r, "v6t", None);
        assert_eq!(
            client.for_request(&r, &catalog).unwrap(),
            CareerRuntime::Reference
        );
        let old_iv = prepare_request(r.clone(), &catalog).unwrap();
        let candidate_iv = prepare_for_runtime(r.clone(), &catalog, client).unwrap();
        assert_eq!(
            canonical_json_digest(&old_iv.input).unwrap(),
            canonical_json_digest(&candidate_iv.input).unwrap()
        );
        for unit in [V10, V12] {
            set(&mut r, unit.component(), None);
            assert!(client.for_request(&r, &catalog).is_err());
            set(&mut r, unit.component(), Some(CARBON_ID));
            assert_eq!(
                client.for_request(&r, &catalog).unwrap(),
                CareerRuntime::WorksGrid
            );
            let prepared = prepare_for_runtime(r.clone(), &catalog, client).unwrap();
            let expected =
                prepare_for_runtime(r.clone(), &catalog, CareerRuntime::WorksGrid).unwrap();
            assert_eq!(
                canonical_json_digest(&prepared.input).unwrap(),
                canonical_json_digest(&expected.input).unwrap()
            );
            let (_, resolved) =
                session_inputs(prepared.clone(), &catalog, CareerRuntime::WorksGrid).unwrap();
            assert_eq!(resolved.len(), 10);
            assert!(resolved.values().all(|car| car.hybrid.is_none()));
            let mut altered = prepared;
            altered.input.initial_fuel_mass_kg = Some(1.);
            assert!(start_with_runtime(altered, &catalog, false, client).is_err());
        }
        let mut modern = two_lap_hybrid_request();
        modern.input.hybrid_deployment_mode_v1 = None;
        modern.input.hybrid_plan_v4 = Some(HybridPlanV4 {
            first_lap: 1,
            mode: HybridTacticV4::Harvest,
            next: Some(HybridTacticV4::Attack),
        });
        let prepared = prepare_for_runtime(modern.clone(), &catalog, client).unwrap();
        assert!(
            prepared
                .input
                .competitor_vehicle_components
                .values()
                .all(|c| c.chassis_id.as_deref() == Some(MODERN_CHASSIS))
        );
        let a = start_with_runtime(prepared.clone(), &catalog, false, client)
            .unwrap()
            .collect()
            .unwrap();
        let b = start_with_runtime(prepared, &catalog, false, CareerRuntime::ModernGrid)
            .unwrap()
            .collect()
            .unwrap();
        assert_eq!(a.player_lap_times_ms, b.player_lap_times_ms);
        assert_eq!(a.competitor_hybrid_energy_v1, b.competitor_hybrid_energy_v1);
        set(&mut modern, "v6t", None);
        assert!(prepare_for_runtime(modern.clone(), &catalog, client).is_err());
        modern.input.hybrid_plan_v4 = None;
        let turbo = prepare_for_runtime(modern, &catalog, client).unwrap();
        assert_eq!(turbo.input.initial_fuel_mass_kg, Some(RETAINED_TURBO_KG));
    }

    #[cfg(feature = "local-works-v7")]
    #[test]
    fn wing_preview_matches_the_grid_before_lap_one_and_ignores_player_choices() {
        use crate::works_engines::Architecture::{V10, V12};
        use crate::works_engines::preview::{CARBON_ID, metadata};
        let snapshot = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let profile = profile(&snapshot).unwrap();
        let wings = &metadata()["downforce_by_circuit"];
        assert_eq!(wings.as_object().unwrap().len(), 16);
        let mut template = two_lap_hybrid_request();
        template.era = Some(4);
        template.input.era = 4;
        template.input.hybrid_deployment_mode_v1 = None;
        for context in profile.contexts.iter().filter(|c| c.era == 4) {
            let track = &context.circuit;
            let mut first = None;
            for (unit, wing, cap) in [(V10, 0., 38.), (V12, 1., 38.), (V10, 0.5, 27.)] {
                let mut raw = template.clone();
                raw.input.race.track_id = track.clone();
                let part = raw
                    .input
                    .competitor_vehicle_components
                    .get_mut("player")
                    .unwrap();
                part.engine_id = Some(unit.component().into());
                part.chassis_id = Some(CARBON_ID.into());
                let player = raw
                    .input
                    .race
                    .competitors
                    .iter_mut()
                    .find(|c| c.is_player)
                    .unwrap();
                player.budget_cap = cap;
                player.tuning=serde_json::from_value(serde_json::json!({"aero_points":0,"chassis_points":0,"engine_points":0,"cooling_points":0,"gear_ratio_slider":0.55,"downforce_slider":wing})).unwrap();
                let mut reference = raw.clone();
                reference
                    .input
                    .competitor_vehicle_components
                    .get_mut("player")
                    .unwrap()
                    .engine_id = Some("v6t".into());
                reference
                    .input
                    .competitor_vehicle_components
                    .get_mut("player")
                    .unwrap()
                    .chassis_id = None;
                let stock = prepare_request(reference, &snapshot).unwrap();
                let preview =
                    prepare_for_runtime(raw, &snapshot, CareerRuntime::WorksGrid).unwrap();
                let cars = &preview.input.race.competitors;
                assert_eq!(cars[0].tuning.downforce_slider, wing);
                assert_eq!(cars.len(), 10);
                for ((driver, car), previous) in context
                    .cases
                    .iter()
                    .zip(&cars[1..])
                    .zip(&stock.input.race.competitors[1..])
                {
                    assert_eq!(car.id, driver.actor);
                    assert_eq!(car.budget_cap, cap);
                    assert_eq!(previous.tuning.downforce_slider, driver.downforce);
                    assert_eq!(car.tuning.gear_ratio_slider, driver.gear);
                    assert_eq!(
                        wings[track][&car.id].as_f64(),
                        Some(car.tuning.downforce_slider)
                    );
                }
                if cap == 38. {
                    let rivals = serde_json::to_value(&cars[1..]).unwrap();
                    if let Some(ref expected) = first {
                        assert_eq!(expected, &rivals)
                    }
                    first = Some(rivals);
                }
            }
        }
    }

    #[cfg(feature = "local-works-v2")]
    #[test]
    fn works_grid_keeps_a_fixed_field_and_binds_the_selected_player_engine() {
        use crate::works_engines::Architecture::{V10, V12};
        use crate::works_engines::preview::{CARBON_ID, metadata};
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let runtime = CareerRuntime::WorksGrid;
        let model = runtime.model(&catalog, 4).unwrap();
        let carbon = cfg!(feature = "local-works-v3");
        let chassis = carbon.then_some(CARBON_ID);
        assert_eq!(metadata()["chassis"]["id"].as_str(), chassis);
        assert_eq!(
            metadata()["chassis"]["mass_empty_kg"].as_f64(),
            carbon.then_some(784.)
        );
        assert_eq!(
            model.version.to_string(),
            if cfg!(feature = "local-works-v7") {
                "0.16.8-local.works.7"
            } else if cfg!(feature = "local-works-v6") {
                "0.16.8-local.works.6"
            } else if cfg!(feature = "local-works-v5") {
                "0.16.8-local.works.5"
            } else if cfg!(feature = "local-works-v4") {
                "0.16.8-local.works.4"
            } else if carbon {
                "0.16.8-local.works.3"
            } else {
                "0.16.8-local.works.2"
            }
        );
        assert_ne!(model, five_era_model_identity());
        assert!(!is_service_model(&model));
        for era in [1, 2, 3, 5] {
            assert_eq!(
                runtime.model(&catalog, era).unwrap(),
                five_era_model_identity()
            );
        }
        let create = |unit: &str| {
            let mut r = two_lap_hybrid_request();
            r.era = Some(4);
            r.input.era = 4;
            r.input.race.track_id = "MONZA".into();
            r.input.hybrid_deployment_mode_v1 = None;
            let player = r
                .input
                .competitor_vehicle_components
                .get_mut("player")
                .unwrap();
            player.engine_id = Some(unit.into());
            player.chassis_id = chassis.map(String::from);
            prepare_for_runtime(r, &catalog, runtime)
        };
        assert!(create("v6t").is_err());
        let mut v10 = create(V10.component()).unwrap();
        let v12 = create(V12.component()).unwrap();
        assert!(v10.input.race.competitors.iter().all(|car| {
            let plan = car.stint_strategy.as_ref().unwrap();
            plan.pit_laps.is_empty() && plan.stints.len() == 1
        }));
        let charles = v10
            .input
            .race
            .competitors
            .iter()
            .find(|c| c.id == "charles_leclair")
            .unwrap();
        assert_eq!(
            charles.stint_strategy.as_ref().unwrap().stints[0].tire_id,
            "medium"
        );
        assert_eq!(v10.input.initial_fuel_mass_kg, Some(155.2941176470588));
        assert_eq!(v12.input.initial_fuel_mass_kg, Some(160.));
        assert_eq!(v10.input.competitor_vehicle_components.len(), 10);
        for (actor, entry) in &v10.input.competitor_vehicle_components {
            assert_eq!(entry.chassis_id.as_deref(), chassis);
            assert_eq!(
                v12.input.competitor_vehicle_components[actor]
                    .chassis_id
                    .as_deref(),
                chassis
            );
            if actor != "player" {
                assert_eq!(
                    entry.engine_id,
                    v12.input.competitor_vehicle_components[actor].engine_id
                );
            }
        }
        let first = start_with_runtime(v10.clone(), &catalog, false, runtime).unwrap();
        let second = start_with_runtime(v12.clone(), &catalog, false, runtime).unwrap();
        for a in &first.competitors {
            let b = second
                .competitors
                .iter()
                .find(|c| c.competitor_id == a.competitor_id)
                .unwrap();
            assert_eq!(a.request.vehicle.engine.gear_ratios.len(), 6);
            for entry in [a, b] {
                let car = &entry.request.vehicle;
                let tuning = &v10
                    .input
                    .race
                    .competitors
                    .iter()
                    .find(|c| c.id == entry.competitor_id)
                    .unwrap()
                    .tuning;
                let ratio = *car.engine.gear_ratios.last().unwrap();
                let v98 = car.engine.n_max * 0.98 * std::f64::consts::TAU * car.chassis.r_wheel
                    / (60. * ratio);
                let target = if cfg!(feature = "local-works-v6") {
                    70. + 25. * tuning.gear_ratio_slider
                } else {
                    85. + 20. * tuning.gear_ratio_slider
                };
                assert!((v98 - target).abs() < 1e-10);
                let expected = if carbon { 784. } else { 800. };
                assert_eq!(entry.request.vehicle.chassis.mass_empty, expected);
                assert_eq!(entry.physical_vehicle.chassis.mass_empty, expected);
                assert_eq!(entry.request.vehicle.chassis.mu0, 1.5);
            }
            if a.is_player {
                assert_eq!(a.request.vehicle.engine.n_max, 13500.);
                assert_eq!(b.request.vehicle.engine.n_max, 14000.);
                assert_eq!(a.request.state.fuel_mass, V10.fuel());
                assert_eq!(b.request.state.fuel_mass, V12.fuel());
            } else {
                assert_eq!(a.request.vehicle.engine.trq, b.request.vehicle.engine.trq);
                assert_eq!(a.request.state.fuel_mass, b.request.state.fuel_mass);
            }
        }
        // The GP flag means pit windows. Hosted admission is checked separately
        // in controlled_stream before accepting any signed input.
        for car in [&v10, &v12] {
            assert!(start_with_runtime(car.clone(), &catalog, true, runtime).is_ok());
        }
        assert!(start(v10.clone(), &catalog, false).is_err());
        if carbon {
            for actor in ["player", "franz_hermann"] {
                for id in [None, Some("f1_2026".to_owned())] {
                    let mut tampered = v10.clone();
                    tampered
                        .input
                        .competitor_vehicle_components
                        .get_mut(actor)
                        .unwrap()
                        .chassis_id = id;
                    assert!(start_with_runtime(tampered, &catalog, true, runtime).is_err());
                }
            }
        }
        let mut changed = v10.clone();
        changed.input.initial_fuel_mass_kg = Some(160.);
        assert!(start_with_runtime(changed, &catalog, false, runtime).is_err());
        v10.input
            .competitor_vehicle_components
            .get_mut("franz_hermann")
            .unwrap()
            .engine_id = Some(V12.component().into());
        assert!(start_with_runtime(v10, &catalog, false, runtime).is_err());
    }

    #[cfg(feature = "local-works-v4")]
    #[test]
    fn works_roster_only_replaces_the_three_grand_prix_plans() {
        use crate::works_engines::preview::{CARBON_ID, metadata, rival_plan};
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let runtime = CareerRuntime::WorksGrid;
        let plans = &metadata()["race_plans_by_laps"];
        for context in profile(&catalog)
            .unwrap()
            .contexts
            .into_iter()
            .filter(|c| c.era == 4)
        {
            let laps = context.cases[0]
                .strategy
                .stints
                .iter()
                .map(|s| s.laps)
                .sum::<u16>();
            let exported = plans[laps.to_string()].as_object().unwrap();
            assert_eq!(exported.len(), 3);
            for case in context.cases {
                if let Some(plan) = rival_plan(&case.actor, laps) {
                    assert_eq!(exported[&case.actor], serde_json::to_value(&plan).unwrap());
                    assert_eq!(plan.stints.iter().map(|s| s.laps).sum::<u16>(), laps);
                    assert!(plan.stints.iter().all(|s| s.laps > 0));
                    assert_eq!(plan.pit_laps.len() + 1, plan.stints.len());
                } else {
                    assert!(!exported.contains_key(&case.actor));
                }
            }
        }
        let mut prepared = None;
        for (engine, cap) in [("local_v10_3500_v2", 28.), ("local_v12_3500_v2", 59.)] {
            let mut r = two_lap_hybrid_request();
            r.era = Some(4);
            r.input.era = 4;
            r.input.hybrid_deployment_mode_v1 = None;
            r.input.race.track_id = "MONZA".into();
            r.input.race.laps = 53;
            let driver = r
                .input
                .race
                .competitors
                .iter_mut()
                .find(|c| c.is_player)
                .unwrap();
            driver.budget_cap = cap;
            driver.stint_strategy = Some(rival_plan("daniel_enchantier", 53).unwrap());
            r.input.pit_strategy = Some(PitStrategyConfig {
                player_pit_laps: vec![21],
                pit_loss_ms: None,
            });
            let player = r
                .input
                .competitor_vehicle_components
                .get_mut("player")
                .unwrap();
            player.engine_id = Some(engine.into());
            player.chassis_id = Some(CARBON_ID.into());
            let result = prepare_for_runtime(r, &catalog, runtime).unwrap();
            for c in &result.input.race.competitors {
                assert_eq!(c.budget_cap, cap);
                let expected: &[u16] = match c.id.as_str() {
                    "charles_leclair" => &[32],
                    "isa_kadjar" => &[15, 38],
                    "daniel_enchantier" | "player" => &[21],
                    _ => &[17, 34],
                };
                assert_eq!(c.stint_strategy.as_ref().unwrap().pit_laps, expected);
            }
            prepared = Some(result);
        }
        let mut changed = prepared.unwrap();
        let target = changed
            .input
            .race
            .competitors
            .iter_mut()
            .find(|c| c.id == "charles_leclair")
            .unwrap();
        target.stint_strategy = rival_plan("daniel_enchantier", 53);
        let error = start_with_runtime(changed, &catalog, true, runtime)
            .err()
            .unwrap();
        assert!(error.contains("input must be prepared"), "{error}");
    }

    #[cfg(feature = "local-works-v5")]
    #[test]
    fn works_allocation_table_matches_each_context_and_never_uses_spent_points() {
        use crate::works_engines::preview::{CARBON_ID, metadata, reallocate};
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let rows = &metadata()["allocations_by_actor"];
        assert_eq!(rows.as_object().unwrap().len(), 9);
        for context in profile(&catalog)
            .unwrap()
            .contexts
            .iter()
            .filter(|c| c.era == 4)
        {
            for case in &context.cases {
                for cap in 0..=80 {
                    let stock = project_allocation(case.allocation, cap).unwrap();
                    let tuned = reallocate(&case.actor, stock).unwrap();
                    assert_eq!(tuned.iter().sum::<u16>(), cap);
                    assert!(tuned.iter().all(|&p| p <= 20));
                    assert!(tuned[3] <= stock[3]);
                    assert_eq!(rows[&case.actor][cap as usize], serde_json::json!(tuned));
                }
            }
        }
        assert_eq!(rows["franz_hermann"][38], serde_json::json!([8, 13, 12, 5]));
        assert_eq!(
            rows["charles_leclair"][59],
            serde_json::json!([16, 19, 18, 6])
        );
        assert_eq!(
            rows["pedro_gaseoso"][59],
            serde_json::json!([18, 19, 15, 7])
        );
        assert!(reallocate("player", [0; 4]).is_err());
        let mut r = two_lap_hybrid_request();
        r.era = Some(4);
        r.input.era = 4;
        r.input.race.track_id = "MONZA".into();
        r.input.hybrid_deployment_mode_v1 = None;
        let player = r
            .input
            .competitor_vehicle_components
            .get_mut("player")
            .unwrap();
        player.engine_id = Some("local_v10_3500_v2".into());
        player.chassis_id = Some(CARBON_ID.into());
        let driver = r
            .input
            .race
            .competitors
            .iter_mut()
            .find(|c| c.is_player)
            .unwrap();
        driver.budget_cap = 38.;
        driver.tuning = Default::default();
        let runtime = CareerRuntime::WorksGrid;
        let mut prepared = prepare_for_runtime(r, &catalog, runtime).unwrap();
        let car = prepared
            .input
            .race
            .competitors
            .iter_mut()
            .find(|c| c.id == "franz_hermann")
            .unwrap();
        assert_eq!(car.tuning.chassis_points, 13.);
        car.tuning.chassis_points -= 1.;
        car.tuning.cooling_points += 1.;
        let err = start_with_runtime(prepared, &catalog, false, runtime)
            .err()
            .unwrap();
        assert!(err.contains("input must be prepared"), "{err}");
    }

    #[cfg(feature = "local-hybrid-v8")]
    #[test]
    fn modern_grid_pins_one_chassis_on_both_sides_of_the_engine_unlock() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let runtime = CareerRuntime::ModernGrid;
        let v7 = CareerRuntime::Efficiency;
        let model = runtime.model(&catalog, 5).unwrap();
        assert_ne!(model.digest, v7.model(&catalog, 5).unwrap().digest);
        assert!(!is_service_model(&model));
        for era in 1..=4 {
            assert_eq!(
                runtime.model(&catalog, era).unwrap(),
                five_era_model_identity()
            );
        }
        let works = prepare_for_runtime(two_lap_hybrid_request(), &catalog, runtime).unwrap();
        let grid = resolve_for_runtime(&works, &catalog, runtime).unwrap();
        let mut turbo = two_lap_hybrid_request();
        turbo
            .input
            .competitor_vehicle_components
            .get_mut("player")
            .unwrap()
            .engine_id = Some("v6t".into());
        let retained = prepare_for_runtime(turbo, &catalog, runtime).unwrap();
        let mixed = resolve_for_runtime(&retained, &catalog, runtime).unwrap();
        assert_eq!(grid.len(), 10);
        assert_eq!(mixed.len(), 10);
        for (id, car) in &grid {
            for input in [&works.input, &retained.input] {
                assert_eq!(
                    input.competitor_vehicle_components[id]
                        .chassis_id
                        .as_deref(),
                    Some(MODERN_CHASSIS)
                );
            }
            assert_eq!(car.input.vehicle.chassis.mass_empty, 818.);
            assert_eq!(car.input.vehicle.chassis.mu0, 1.8);
            assert_eq!(car.input.state.fuel_mass, 100.);
            if id == "player" {
                assert_eq!(mixed[id].input.vehicle.chassis.mass_empty, 768.);
                assert_eq!(mixed[id].input.vehicle.chassis.mu0, 1.8);
                assert_eq!(mixed[id].input.state.fuel_mass, 120.);
                assert!(mixed[id].hybrid.is_none());
            } else {
                assert_eq!(
                    canonical_json_digest(car).unwrap(),
                    canonical_json_digest(&mixed[id]).unwrap()
                );
            }
        }
        assert!(start_with_runtime(works.clone(), &catalog, false, runtime).is_ok());
        let mut altered = works;
        let (_, opponent) = altered
            .input
            .competitor_vehicle_components
            .iter_mut()
            .find(|(k, _)| k.as_str() != "player")
            .unwrap();
        opponent.chassis_id = None;
        assert!(start_with_runtime(altered, &catalog, false, runtime).is_err());
    }

    #[cfg(feature = "local-hybrid-v7")]
    #[test]
    fn efficiency_preserves_fuel_flow_and_separates_engine_from_cooling() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let v7 = CareerRuntime::Efficiency;
        let model = v7.model(&catalog, 5).unwrap();
        assert_ne!(
            model.digest,
            CareerRuntime::MixedGrid.model(&catalog, 5).unwrap().digest
        );
        assert!(!is_service_model(&model));
        for era in 1..=4 {
            assert!(!v7.mixed_grid(&catalog, era));
            assert_eq!(v7.model(&catalog, era).unwrap(), five_era_model_identity());
        }
        for (engine, mass, eta) in [("v6t", 120., 0.34), ("v6t_hybrid", 100., 0.42)] {
            let resolve = |e, c| {
                let mut req = two_lap_hybrid_request();
                req.input
                    .competitor_vehicle_components
                    .get_mut("player")
                    .unwrap()
                    .engine_id = Some(engine.into());
                let player = req
                    .input
                    .race
                    .competitors
                    .iter_mut()
                    .find(|c| c.is_player)
                    .unwrap();
                player.tuning.engine_points = e;
                player.tuning.cooling_points = c;
                preview_efficiency(req, &catalog).unwrap()
            };
            let base = resolve(10., 7.);
            let low = resolve(0., 7.);
            let high = resolve(20., 7.);
            let small = resolve(10., 2.);
            let radiator = |car: &QualifiedResolvedCarV1| {
                car.input
                    .thermal_physics_v2
                    .as_ref()
                    .unwrap()
                    .engine
                    .radiator_speed_conductance_w_per_k_mps
            };
            let mut last_power = 0.;
            for (grid, scale) in [(&low, 0.94), (&base, 1.), (&high, 1.02)] {
                let car = &grid["player"];
                assert_eq!(car.input.state.fuel_mass, mass);
                let f = car.input.fuel_mass.as_ref().unwrap();
                let lhv = car
                    .input
                    .thermal_physics_v2
                    .as_ref()
                    .unwrap()
                    .engine
                    .fuel_lower_heating_value_j_per_kg;
                let power = car
                    .hybrid
                    .as_ref()
                    .and_then(|h| h.energy.parameters.maximum_ice_shaft_power_w)
                    .or(f.maximum_ice_shaft_power_w)
                    .unwrap();
                let bsfc = f.brake_specific_fuel_consumption_kg_per_kwh;
                assert!((3_600_000. / (bsfc * lhv) - eta * scale).abs() < 1e-12);
                let flow = f.idle_fuel_flow_kg_per_s + power * bsfc / 3_600_000.;
                assert!((mass / flow - 4980.).abs() < 1e-8);
                assert!(power > last_power);
                last_power = power;
                assert_eq!(radiator(car), radiator(&base["player"]));
                for (id, rival) in grid.iter().filter(|(id, _)| id.as_str() != "player") {
                    assert_eq!(
                        canonical_json_digest(rival).unwrap(),
                        canonical_json_digest(&base[id]).unwrap()
                    );
                }
            }
            assert!(radiator(&small["player"]) < radiator(&base["player"]));
            assert!(
                small["player"].input.mechanical.fixed_drag_area_m2
                    < base["player"].input.mechanical.fixed_drag_area_m2
            );
        }
    }

    #[cfg(feature = "local-hybrid-v6")]
    #[test]
    fn mixed_grid_binds_supply_to_each_installed_engine_and_only_in_era_v() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let v6 = CareerRuntime::MixedGrid;
        let identity = v6.model(&catalog, 5).unwrap();
        assert!(!is_service_model(&identity));
        assert_ne!(
            identity.digest,
            CareerRuntime::HybridLive.model(&catalog, 5).unwrap().digest
        );
        for era in 1..=4 {
            assert_eq!(v6.model(&catalog, era).unwrap(), five_era_model_identity());
            assert!(!v6.mixed_grid(&catalog, era));
        }
        let mut turbo = two_lap_hybrid_request();
        turbo
            .input
            .competitor_vehicle_components
            .get_mut("player")
            .unwrap()
            .engine_id = Some("v6t".into());
        let original = prepare_request(turbo.clone(), &catalog).unwrap();
        assert_eq!(original.input.initial_fuel_mass_kg, Some(170.));
        assert!(start_with_runtime(original, &catalog, false, v6).is_err());
        let prepared = prepare_for_runtime(turbo, &catalog, v6).unwrap();
        assert_eq!(prepared.input.initial_fuel_mass_kg, Some(120.));
        assert!(start(prepared.clone(), &catalog, false).is_err());
        let retained = resolve_for_runtime(&prepared, &catalog, v6).unwrap();
        let works = prepare_for_runtime(two_lap_hybrid_request(), &catalog, v6).unwrap();
        let upgraded = resolve_for_runtime(&works, &catalog, v6).unwrap();
        assert_eq!(retained.len(), 10);
        for (id, car) in &retained {
            if id == "player" {
                assert!(car.hybrid.is_none());
                assert_eq!(car.input.state.fuel_mass, 120.);
                let f = car.input.fuel_mass.unwrap();
                let flow = f.idle_fuel_flow_kg_per_s
                    + f.maximum_ice_shaft_power_w.unwrap()
                        * f.brake_specific_fuel_consumption_kg_per_kwh
                        / 3_600_000.;
                assert!((120. / flow - 4980.).abs() < 1e-8);
            } else {
                assert_eq!(
                    canonical_json_digest(car).unwrap(),
                    canonical_json_digest(&upgraded[id]).unwrap()
                );
            }
            assert!(upgraded[id].hybrid.is_some());
            assert_eq!(upgraded[id].input.state.fuel_mass, 100.);
            assert_eq!(
                upgraded[id]
                    .input
                    .fuel_mass
                    .unwrap()
                    .maximum_ice_shaft_power_w,
                None
            );
        }
        let run = || {
            start_with_runtime(prepared.clone(), &catalog, false, v6)
                .unwrap()
                .collect()
                .unwrap()
        };
        let out = run();
        assert_eq!(out.competitor_hybrid_energy_v1.len(), 9);
        assert_eq!(
            canonical_json_digest(&out).unwrap(),
            canonical_json_digest(&run()).unwrap()
        );
    }

    #[test]
    fn hybrid_preview_is_local_only_and_keeps_reference_physics_for_previous_eras() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let preview = CareerRuntime::HybridPreview;
        let reference = five_era_model_identity();
        for era in 1..=4 {
            assert_eq!(preview.model(&catalog, era).unwrap(), reference);
        }
        let experimental = preview.model(&catalog, 5).unwrap();
        assert_ne!(experimental.digest, reference.digest);
        assert!(!is_service_model(&experimental));
        assert_eq!(service_model_identity_for(&catalog).unwrap(), reference);
        assert_eq!(
            CareerRuntime::Reference.model(&catalog, 5).unwrap(),
            reference
        );
        let older = RacingCatalogSnapshot::embedded_four_era().unwrap();
        assert!(!preview.preview(&older, 5));
        let input = prepare_request(request(1, true), &catalog).unwrap();
        let original = run(input.clone(), &catalog).unwrap();
        let opt_in = start_with_runtime(input, &catalog, false, preview)
            .unwrap()
            .collect()
            .unwrap();
        assert_eq!(
            canonical_json_digest(&original).unwrap(),
            canonical_json_digest(&opt_in).unwrap()
        );
    }

    #[test]
    fn horizon_is_distinct_from_v2_and_excluded_from_signed_or_early_races() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let horizon = CareerRuntime::HybridHorizon;
        let v2 = CareerRuntime::HybridPreview;
        let model = horizon.model(&catalog, 5).unwrap();
        assert_ne!(model.digest, v2.model(&catalog, 5).unwrap().digest);
        assert!(!is_service_model(&model));
        assert_eq!(model.version.to_string(), "0.16.8-local.hybrid.3");
        assert_eq!(
            v2.preview_identity().digest,
            Digest::from_bytes(
                format!(
                    "pitgun.racing:local-hybrid-v2:with-coasting:{}",
                    five_era_model_identity().digest
                )
                .as_bytes()
            )
        );
        for era in 1..=4 {
            assert_eq!(
                horizon.model(&catalog, era).unwrap(),
                five_era_model_identity()
            );
        }
        assert!(!horizon.preview(&RacingCatalogSnapshot::embedded_four_era().unwrap(), 5));
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(CareerRuntime::local(), CareerRuntime::Reference);
    }

    #[test]
    fn hybrid_controller_candidate_runs_on_the_resolved_grid_before_any_lap() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let prepared = prepare_request(two_lap_hybrid_request(), &catalog).unwrap();
        let cars = resolve_cars(&prepared, &catalog).unwrap();
        let expected = cars.values().filter(|c| c.hybrid.is_some()).count();
        assert_eq!(cars.len(), 10);
        assert!(expected > 1 && cars["player"].hybrid.is_some());

        let out = start_with_runtime(
            prepared.clone(),
            &catalog,
            false,
            CareerRuntime::HybridPreview,
        )
        .unwrap()
        .collect()
        .unwrap();
        assert_eq!(out.standings.len(), cars.len());
        assert_eq!(out.player_lap_times_ms.len(), 2);
        assert_eq!(out.competitor_hybrid_energy_v1.len(), expected);
        let horizon = start_with_runtime(
            prepared.clone(),
            &catalog,
            false,
            CareerRuntime::HybridHorizon,
        )
        .unwrap()
        .collect()
        .unwrap();
        assert_eq!(horizon.standings.len(), cars.len());
        assert_eq!(horizon.player_lap_times_ms.len(), 2);
        assert_eq!(horizon.competitor_hybrid_energy_v1.len(), expected);
        let legacy = start(prepared, &catalog, false).unwrap().collect().unwrap();
        for (id, accounting) in &out.competitor_hybrid_energy_v1 {
            let planned = &horizon.competitor_hybrid_energy_v1[id];
            assert_ne!(accounting, planned);
            assert!(planned.ledger.maximum_balance_residual_j < 1e-6);
            assert_ne!(accounting, &legacy.competitor_hybrid_energy_v1[id]);
            assert!(accounting.ledger.maximum_balance_residual_j < 1e-6);
        }
    }

    #[test]
    fn live_energy_overrides_only_the_uncomputed_lap_and_binds_the_run() {
        use crate::control_prototype::{
            ControlStep, LocalControlledRacingSession,
            energy::{EnergyOrder, Mode},
        };
        use pitgun_racing_solver::hybrid_energy::{HybridPlanV4, HybridTacticV4};
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let base = prepare_request(two_lap_hybrid_request(), &catalog).unwrap();
        let play = |schedule: bool, change: Option<Mode>, runtime: CareerRuntime| {
            let mut input = base.clone();
            if schedule {
                input.input.hybrid_plan_v4 = Some(HybridPlanV4 {
                    first_lap: 2,
                    mode: HybridTacticV4::Attack,
                    next: None,
                });
            }
            let config=serde_json::from_value(serde_json::json!({
                "execution_id":"live-test","runtime_digest":Digest::from_bytes(b"live"),
                "physics":"pitgun.local-qualified-career/v1","decision_laps":[],"allowed_tire_ids":[],
                "service_windows":{"schema_version":"pitgun.racing-service-window/v1","closing_margin_us":5000000}
            })).unwrap();
            let mut run = LocalControlledRacingSession::start_with_runtime(
                input,
                &catalog,
                crate::service_control::empty_timeline(),
                config,
                runtime,
            )
            .unwrap();
            assert!(run.energy_gate().is_none());
            assert!(matches!(run.advance().unwrap(), ControlStep::Batch(_)));
            assert!(run.energy_gate().is_none());
            assert!(matches!(run.advance().unwrap(), ControlStep::Batch(_)));
            let gate = run.energy_gate();
            assert_eq!(
                gate.is_some(),
                runtime == CareerRuntime::HybridLive || runtime.mixed_grid(&catalog, 5)
            );
            if let Some(mode) = change {
                let gate = gate.unwrap();
                assert_eq!(gate.lap, 2);
                let cmd = EnergyOrder { gate, mode };
                let mut wrong = cmd;
                wrong.gate.run_digest = Digest::from_bytes(b"other-run");
                assert!(run.apply_energy(wrong).is_err());
                wrong = cmd;
                wrong.gate.lap = 1;
                assert!(run.apply_energy(wrong).is_err());
                run.apply_energy(cmd).unwrap();
                run.apply_energy(cmd).unwrap();
                assert!(
                    run.apply_energy(EnergyOrder {
                        gate,
                        mode: Mode::Harvest
                    })
                    .is_err()
                );
            }
            assert!(matches!(run.advance().unwrap(), ControlStep::Batch(_)));
            assert!(run.energy_gate().is_none());
            if let Some(gate) = gate {
                assert!(
                    run.apply_energy(EnergyOrder {
                        gate,
                        mode: Mode::Balanced
                    })
                    .is_err()
                );
            }
            assert!(matches!(run.advance().unwrap(), ControlStep::Batch(_)));
            assert!(run.energy_gate().is_none());
            assert!(run.journal().is_empty());
            let ControlStep::Batch(end) = run.advance().unwrap() else {
                panic!()
            };
            let IncrementalExecutionStreamEventV1::Complete(out) =
                end.records().last().unwrap().event()
            else {
                panic!()
            };
            (
                out.player_lap_times_ms.clone(),
                canonical_json_digest(out).unwrap(),
            )
        };
        let v5 = CareerRuntime::HybridLive;
        let plain = play(false, None, v5);
        let attack = play(true, None, v5);
        assert_eq!(plain.0[0], attack.0[0]);
        assert_ne!(plain.1, attack.1);
        assert_eq!(attack, play(false, Some(Mode::Attack), v5));
        assert_eq!(plain, play(true, Some(Mode::Balanced), v5));
        #[cfg(feature = "local-hybrid-v6")]
        {
            let v6 = CareerRuntime::MixedGrid;
            let baseline = play(false, None, v6);
            let scheduled = play(true, None, v6);
            assert_eq!(baseline.0, plain.0);
            assert_eq!(baseline.0[0], scheduled.0[0]);
            assert_eq!(scheduled, play(false, Some(Mode::Attack), v6));
            assert_eq!(baseline, play(true, Some(Mode::Balanced), v6));
        }
        #[cfg(feature = "local-hybrid-v7")]
        {
            let v7 = CareerRuntime::Efficiency;
            let baseline = play(false, None, v7);
            let scheduled = play(true, None, v7);
            assert_eq!(baseline.0[0], scheduled.0[0]);
            assert_eq!(scheduled, play(false, Some(Mode::Attack), v7));
            assert_eq!(baseline, play(true, Some(Mode::Balanced), v7));
        }
        play(false, None, CareerRuntime::HybridTactics);
    }

    #[test]
    fn tactics_are_local_pinned_and_apply_only_to_the_equipped_player() {
        use pitgun_racing_solver::hybrid_energy::{HybridPlanV4, HybridTacticV4};
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let v4 = CareerRuntime::HybridTactics;
        let v3 = CareerRuntime::HybridHorizon;
        let model = v4.model(&catalog, 5).unwrap();
        assert_eq!(model.version.to_string(), "0.16.8-local.hybrid.4");
        assert!(!is_service_model(&model));
        assert_ne!(model.digest, v3.model(&catalog, 5).unwrap().digest);
        for era in 1..5 {
            assert_eq!(v4.model(&catalog, era).unwrap(), five_era_model_identity());
        }
        let order = HybridPlanV4 {
            first_lap: 1,
            mode: HybridTacticV4::Harvest,
            next: Some(HybridTacticV4::Attack),
        };
        let mut earlier = prepare_request(request(1, true), &catalog).unwrap();
        earlier.input.hybrid_plan_v4 = Some(order);
        assert!(start_with_runtime(earlier, &catalog, false, v4).is_err());
        let base = prepare_request(two_lap_hybrid_request(), &catalog).unwrap();
        let run = |req, runtime| {
            start_with_runtime(req, &catalog, false, runtime)
                .unwrap()
                .collect()
                .unwrap()
        };
        let control = run(base.clone(), v3);
        let unchanged = run(base.clone(), v4);
        assert_eq!(control.player_lap_times_ms, unchanged.player_lap_times_ms);
        assert_eq!(
            control.competitor_hybrid_energy_v1,
            unchanged.competitor_hybrid_energy_v1
        );
        let mut cmd = base.clone();
        cmd.input.hybrid_plan_v4 = Some(order);
        assert_ne!(
            canonical_json_digest(&cmd.input).unwrap(),
            canonical_json_digest(&base.input).unwrap()
        );
        assert!(start_with_runtime(cmd.clone(), &catalog, false, v3).is_err());
        assert!(start(cmd.clone(), &catalog, false).is_err());
        let result = run(cmd.clone(), v4);
        assert_ne!(control.player_lap_times_ms, result.player_lap_times_ms);
        assert_eq!(
            canonical_json_digest(&result).unwrap(),
            canonical_json_digest(&run(cmd.clone(), v4)).unwrap()
        );
        for (id, accounting) in &control.competitor_hybrid_energy_v1 {
            let actual = &result.competitor_hybrid_energy_v1[id];
            assert_eq!(actual != accounting, id == "player");
            assert!(actual.ledger.maximum_balance_residual_j < 1e-6);
        }
        cmd.input.hybrid_plan_v4 = Some(HybridPlanV4 {
            first_lap: 2,
            ..order
        });
        assert!(start_with_runtime(cmd, &catalog, false, v4).is_err());
    }

    #[test]
    fn five_era_hybrid_channels_come_from_accepted_segments_and_leave_result_identity_intact() {
        let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let prepared = prepare_request(two_lap_hybrid_request(), &catalog).unwrap();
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
