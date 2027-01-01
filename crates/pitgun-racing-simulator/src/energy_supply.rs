//! Opt-in Racing energy properties. Technology revisions, never era-number rules.
//! Ordinary runtime constructors do not select this experimental boundary.
use pitgun_contract::{Digest, canonical_json_digest};
use pitgun_racing_solver::{
    FuelMassParamsV3, ResolvedSimulationRequestV3, ResolvedSimulationSessionV3,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnergySupplyVersionV1 {
    #[serde(rename = "pitgun.racing-energy-supply/v1")]
    V1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingFuelPropertiesV1 {
    pub lower_heating_value_j_per_kg: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingEngineEnergyRevisionV1 {
    pub compatible_installed_engine_ids: BTreeSet<String>,
    pub fuel_id: String,
    /// ICE shaft/chemical efficiency only. No virtual battery recovery credit.
    pub brake_thermal_efficiency: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacingEnergySupplyPolicyV1 {
    pub schema_version: EnergySupplyVersionV1,
    pub idle_fuel_flow_kg_per_s: f64,
    pub fuels: BTreeMap<String, RacingFuelPropertiesV1>,
    pub engine_revisions: BTreeMap<String, RacingEngineEnergyRevisionV1>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RacingEnergySupplyReceiptV1 {
    pub schema_version: EnergySupplyVersionV1,
    pub policy_digest: Digest,
    pub installed_engine_id: String,
    pub engine_revision_id: String,
    pub fuel_id: String,
    pub brake_thermal_efficiency: f64,
    pub lower_heating_value_j_per_kg: f64,
    pub fuel_consumption: FuelMassParamsV3,
}

impl RacingEnergySupplyPolicyV1 {
    pub fn validate(&self) -> Result<(), String> {
        if !self.idle_fuel_flow_kg_per_s.is_finite()
            || !(0.0..=0.01).contains(&self.idle_fuel_flow_kg_per_s)
            || self.fuels.is_empty()
            || self.engine_revisions.is_empty()
        {
            return Err("energy supply: invalid idle flow or empty resources".into());
        }
        for (id, f) in &self.fuels {
            if id.is_empty()
                || !f.lower_heating_value_j_per_kg.is_finite()
                || !(30e6..=50e6).contains(&f.lower_heating_value_j_per_kg)
            {
                return Err("energy supply: invalid fuel identity/LHV".into());
            }
        }
        for (id, e) in &self.engine_revisions {
            if id.is_empty()
                || !e.brake_thermal_efficiency.is_finite()
                || e.brake_thermal_efficiency <= 0.
                || e.brake_thermal_efficiency >= 1.
                || e.compatible_installed_engine_ids.is_empty()
                || e.compatible_installed_engine_ids
                    .iter()
                    .any(String::is_empty)
            {
                return Err("energy supply: invalid efficiency or engine identity".into());
            }
            let f = self
                .fuels
                .get(&e.fuel_id)
                .ok_or("energy supply: unknown compatible fuel")?;
            self.consumption(e, f).validate()?;
        }
        Ok(())
    }

    fn consumption(
        &self,
        engine: &RacingEngineEnergyRevisionV1,
        fuel: &RacingFuelPropertiesV1,
    ) -> FuelMassParamsV3 {
        FuelMassParamsV3 {
            brake_specific_fuel_consumption_kg_per_kwh: 3_600_000.
                / (engine.brake_thermal_efficiency * fuel.lower_heating_value_j_per_kg),
            idle_fuel_flow_kg_per_s: self.idle_fuel_flow_kg_per_s,
            ..Default::default()
        }
    }

    pub fn resolve(
        &self,
        installed_engine_id: &str,
        revision: &str,
    ) -> Result<RacingEnergySupplyReceiptV1, String> {
        self.validate()?;
        let engine = self
            .engine_revisions
            .get(revision)
            .ok_or("energy supply: unknown engine revision")?;
        if !engine
            .compatible_installed_engine_ids
            .contains(installed_engine_id)
        {
            return Err("energy supply: revision incompatible with installed engine".into());
        }
        let fuel = &self.fuels[&engine.fuel_id];
        Ok(RacingEnergySupplyReceiptV1 {
            schema_version: self.schema_version,
            policy_digest: canonical_json_digest(self).map_err(|e| e.to_string())?,
            installed_engine_id: installed_engine_id.into(),
            engine_revision_id: revision.into(),
            fuel_id: engine.fuel_id.clone(),
            brake_thermal_efficiency: engine.brake_thermal_efficiency,
            lower_heating_value_j_per_kg: fuel.lower_heating_value_j_per_kg,
            fuel_consumption: self.consumption(engine, fuel),
        })
    }
}

/// Only chemical properties and derived fuel conversion change. Initial charge,
/// mechanical hardware, cooling parameters and delivered-power curves stay explicit.
/// Validate on a clone so a failed application cannot partially mutate caller state.
pub fn apply_energy_supply_v1(
    input: &mut ResolvedSimulationRequestV3,
    policy: &RacingEnergySupplyPolicyV1,
    installed_engine_id: &str,
    revision: &str,
) -> Result<RacingEnergySupplyReceiptV1, String> {
    let receipt = policy.resolve(installed_engine_id, revision)?;
    let mut candidate = input.clone();
    candidate.fuel_mass = Some(receipt.fuel_consumption);
    candidate
        .thermal_physics_v2
        .as_mut()
        .ok_or("energy supply: thermal model required")?
        .engine
        .fuel_lower_heating_value_j_per_kg = receipt.lower_heating_value_j_per_kg;
    ResolvedSimulationSessionV3::new(candidate.clone())?;
    *input = candidate;
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn policy() -> RacingEnergySupplyPolicyV1 {
        serde_json::from_value(json!({"schema_version":"pitgun.racing-energy-supply/v1",
            "idle_fuel_flow_kg_per_s":0.0004,"fuels":{"petrol":{"lower_heating_value_j_per_kg":43e6}},
            "engine_revisions":{"classic":{"compatible_installed_engine_ids":["v8"],"fuel_id":"petrol","brake_thermal_efficiency":0.26}}})).unwrap()
    }
    #[test]
    fn derived_fuel_obeys_work_and_chemical_energy_identity() {
        let p = policy();
        let r = p.resolve("v8", "classic").unwrap();
        let shaft = 3_600_000.;
        let fuel = r
            .fuel_consumption
            .brake_specific_fuel_consumption_kg_per_kwh;
        assert!(
            (fuel * r.lower_heating_value_j_per_kg * r.brake_thermal_efficiency - shaft).abs()
                < 1e-8
        );
        assert_eq!(r.fuel_consumption.idle_fuel_flow_kg_per_s, 0.0004);
    }
    #[test]
    fn equal_efficiency_different_fuel_changes_mass_not_work_related_chemical_input() {
        let a = policy();
        let mut b = a.clone();
        b.fuels
            .get_mut("petrol")
            .unwrap()
            .lower_heating_value_j_per_kg = 39.5e6;
        let x = a.resolve("v8", "classic").unwrap();
        let y = b.resolve("v8", "classic").unwrap();
        assert!(
            y.fuel_consumption
                .brake_specific_fuel_consumption_kg_per_kwh
                > x.fuel_consumption
                    .brake_specific_fuel_consumption_kg_per_kwh
        );
        let chemical = |r: RacingEnergySupplyReceiptV1| {
            r.fuel_consumption
                .brake_specific_fuel_consumption_kg_per_kwh
                * r.lower_heating_value_j_per_kg
        };
        assert!((chemical(x) - chemical(y)).abs() < 1e-8);
    }
    #[test]
    fn unknown_and_incompatible_resources_are_rejected() {
        let mut p = policy();
        assert!(p.resolve("turbo", "classic").is_err());
        assert!(p.resolve("v8", "missing").is_err());
        p.engine_revisions.get_mut("classic").unwrap().fuel_id = "unknown".into();
        assert!(p.validate().is_err());
    }
    #[test]
    fn impossible_or_nonfinite_efficiency_and_lhv_are_rejected() {
        for eta in [0., -0.1, 1., f64::NAN, f64::INFINITY] {
            let mut p = policy();
            p.engine_revisions
                .get_mut("classic")
                .unwrap()
                .brake_thermal_efficiency = eta;
            assert!(p.validate().is_err());
        }
        for lhv in [0., 29e6, 51e6, f64::NAN] {
            let mut p = policy();
            p.fuels
                .get_mut("petrol")
                .unwrap()
                .lower_heating_value_j_per_kg = lhv;
            assert!(p.validate().is_err());
        }
    }
}
