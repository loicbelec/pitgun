//! Opt-in authored radiator hardware; independent from era and actor identity.
use pitgun_contract::{Digest, canonical_json_digest};
use pitgun_racing_solver::{ResolvedSimulationRequestV3, ResolvedSimulationSessionV3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoolingHardwareVersionV1 {
    #[serde(rename = "pitgun.racing-cooling-hardware/v1")]
    V1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingRadiatorV1 {
    pub compatible_installed_engine_ids: BTreeSet<String>,
    pub idle_conductance_w_per_k: f64,
    pub speed_conductance_w_per_k_mps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingCoolingHardwarePolicyV1 {
    pub schema_version: CoolingHardwareVersionV1,
    pub size_without_development: f64,
    pub size_gain_at_cap: f64,
    pub radiators: BTreeMap<String, RacingRadiatorV1>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RacingCoolingHardwareReceiptV1 {
    pub schema_version: CoolingHardwareVersionV1,
    pub policy_digest: Digest,
    pub hardware_id: String,
    pub installed_engine_id: String,
    pub cooling_development_fraction: f64,
    pub size: f64,
    pub resolved_idle_conductance_w_per_k: f64,
    pub resolved_speed_conductance_w_per_k_mps: f64,
}

impl RacingCoolingHardwarePolicyV1 {
    pub fn validate(&self) -> Result<(), String> {
        if !self.size_without_development.is_finite()
            || self.size_without_development <= 0.
            || !self.size_gain_at_cap.is_finite()
            || self.size_gain_at_cap < 0.
            || !(self.size_without_development + self.size_gain_at_cap).is_finite()
            || self.radiators.is_empty()
        {
            return Err("cooling hardware: invalid sizing/resources".into());
        }
        for (id, r) in &self.radiators {
            if id.is_empty()
                || r.compatible_installed_engine_ids.is_empty()
                || r.compatible_installed_engine_ids
                    .iter()
                    .any(String::is_empty)
                || !r.idle_conductance_w_per_k.is_finite()
                || r.idle_conductance_w_per_k < 0.
                || !r.speed_conductance_w_per_k_mps.is_finite()
                || r.speed_conductance_w_per_k_mps <= 0.
            {
                return Err("cooling hardware: invalid radiator identity/conductance".into());
            }
        }
        Ok(())
    }
}

/// Change radiator conductances only, with the already-resolved cooling fraction.
/// Current fuel/efficiency, drag, engine capacity and thermostat stay independent.
pub fn apply_cooling_hardware_v1(
    input: &mut ResolvedSimulationRequestV3,
    policy: &RacingCoolingHardwarePolicyV1,
    installed_engine_id: &str,
    hardware_id: &str,
    cooling_fraction: f64,
) -> Result<RacingCoolingHardwareReceiptV1, String> {
    policy.validate()?;
    if !cooling_fraction.is_finite() || !(0.0..=1.).contains(&cooling_fraction) {
        return Err("cooling hardware: invalid cooling fraction".into());
    }
    let r = policy
        .radiators
        .get(hardware_id)
        .ok_or("cooling hardware: unknown radiator")?;
    if !r
        .compatible_installed_engine_ids
        .contains(installed_engine_id)
    {
        return Err("cooling hardware: incompatible installed engine".into());
    }
    let size = policy.size_without_development + policy.size_gain_at_cap * cooling_fraction;
    let receipt = RacingCoolingHardwareReceiptV1 {
        schema_version: policy.schema_version,
        policy_digest: canonical_json_digest(policy).map_err(|e| e.to_string())?,
        hardware_id: hardware_id.into(),
        installed_engine_id: installed_engine_id.into(),
        cooling_development_fraction: cooling_fraction,
        size,
        resolved_idle_conductance_w_per_k: r.idle_conductance_w_per_k * size,
        resolved_speed_conductance_w_per_k_mps: r.speed_conductance_w_per_k_mps * size,
    };
    let mut candidate = input.clone();
    let heat = &mut candidate
        .thermal_physics_v2
        .as_mut()
        .ok_or("cooling hardware: thermal model required")?
        .engine;
    heat.radiator_idle_conductance_w_per_k = receipt.resolved_idle_conductance_w_per_k;
    heat.radiator_speed_conductance_w_per_k_mps = receipt.resolved_speed_conductance_w_per_k_mps;
    ResolvedSimulationSessionV3::new(candidate.clone())?;
    *input = candidate;
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_hardware_and_nonfinite_sizing_are_rejected() {
        let mut p: RacingCoolingHardwarePolicyV1 = serde_json::from_str(include_str!(
            "../../../experiments/early_cooling_design_v1/candidate-v1.json"
        ))
        .unwrap();
        assert!(p.validate().is_ok());
        p.radiators
            .get_mut("classic_initial_design")
            .unwrap()
            .speed_conductance_w_per_k_mps = -1.;
        assert!(p.validate().is_err());
        p.size_without_development = f64::NAN;
        assert!(p.validate().is_err());
    }
}
