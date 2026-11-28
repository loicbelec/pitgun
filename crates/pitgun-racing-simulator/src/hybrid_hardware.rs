//! Opt-in authored electrical hardware. No implied capability from an engine name.
use pitgun_contract::{Digest, canonical_json_digest};
use pitgun_racing_solver::{
    ResolvedSimulationRequestV3, ResolvedSimulationSessionV3,
    hybrid_energy::HybridEnergyInputV1,
    lap_boundary::{BoundaryDiagnosticRequestV1, BoundaryDiagnosticVersionV1, BoundaryForecastV1},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HybridHardwareVersionV1 {
    #[serde(rename = "pitgun.racing-hybrid-hardware/v1")]
    V1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingHybridHardwareV1 {
    pub compatible_installed_engine_ids: BTreeSet<String>,
    pub compatible_energy_revisions: BTreeSet<String>,
    /// Additional mass relative to the explicit supplied chassis, not an inferred tank/era rule.
    pub additional_vehicle_mass_kg: f64,
    pub energy: HybridEnergyInputV1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingHybridHardwarePolicyV1 {
    pub schema_version: HybridHardwareVersionV1,
    pub hardware: BTreeMap<String, RacingHybridHardwareV1>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RacingHybridHardwareReceiptV1 {
    pub schema_version: HybridHardwareVersionV1,
    pub policy_digest: Digest,
    pub hardware_id: String,
    pub installed_engine_id: String,
    pub energy_revision_id: String,
    pub additional_vehicle_mass_kg: f64,
    pub resolved_empty_mass_kg: f64,
    pub energy: HybridEnergyInputV1,
}

pub fn apply_hybrid_hardware_v1(
    input: &mut ResolvedSimulationRequestV3,
    policy: &RacingHybridHardwarePolicyV1,
    installed_engine_id: &str,
    energy_revision: &str,
    hardware_id: &str,
) -> Result<RacingHybridHardwareReceiptV1, String> {
    if policy.hardware.is_empty() {
        return Err("hybrid hardware: empty policy".into());
    }
    for (id, h) in &policy.hardware {
        if id.is_empty()
            || h.compatible_installed_engine_ids.is_empty()
            || h.compatible_energy_revisions.is_empty()
            || h.compatible_installed_engine_ids
                .iter()
                .chain(h.compatible_energy_revisions.iter())
                .any(String::is_empty)
            || !h.additional_vehicle_mass_kg.is_finite()
            || !(0.0..=500.).contains(&h.additional_vehicle_mass_kg)
        {
            return Err("hybrid hardware: invalid identity/mass".into());
        }
        let c = pitgun_racing_solver::hybrid_energy::HybridEnergyControllerV1::new(
            h.energy.parameters,
        )?;
        c.validate_state(&h.energy.initial_state)?;
    }
    let h = policy
        .hardware
        .get(hardware_id)
        .ok_or("hybrid hardware: unknown revision")?;
    if !h
        .compatible_installed_engine_ids
        .contains(installed_engine_id)
        || !h.compatible_energy_revisions.contains(energy_revision)
    {
        return Err("hybrid hardware: incompatible engine/energy revision".into());
    }
    let mut candidate = input.clone();
    candidate.vehicle.chassis.mass_empty += h.additional_vehicle_mass_kg;
    ResolvedSimulationSessionV3::new_hybrid_boundary_diagnostic_v1(
        BoundaryDiagnosticRequestV1 {
            schema_version: BoundaryDiagnosticVersionV1::V1,
            forecast: BoundaryForecastV1::EndStateHeldDiagnostic,
            recompute_invariant: false,
            input: candidate.clone(),
        },
        false,
        h.energy,
    )?;
    let receipt = RacingHybridHardwareReceiptV1 {
        schema_version: policy.schema_version,
        policy_digest: canonical_json_digest(policy).map_err(|e| e.to_string())?,
        hardware_id: hardware_id.into(),
        installed_engine_id: installed_engine_id.into(),
        energy_revision_id: energy_revision.into(),
        additional_vehicle_mass_kg: h.additional_vehicle_mass_kg,
        resolved_empty_mass_kg: candidate.vehicle.chassis.mass_empty,
        energy: h.energy,
    };
    *input = candidate;
    Ok(receipt)
}
