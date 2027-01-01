//! Bounded causal shaft/store junction. No era, actor or wall-clock decisions.
use serde::{Deserialize, Serialize};

mod control;
mod horizon;
mod tactics;
pub use control::HybridControlV2;
pub(crate) use control::{Control, HybridSession};
pub(crate) use horizon::Horizon;
pub use tactics::{HybridPlanV4, HybridTacticV4};

/// One override. None as its payload explicitly cancels a pre-scheduled order.
/// The handle and the suspended integration future read the same slot.
pub(crate) type LiveSlot = std::rc::Rc<std::cell::Cell<Option<(u16, Option<HybridTacticV4>)>>>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HybridEnergyVersionV1 {
    #[serde(rename = "pitgun.racing-hybrid-energy/v1")]
    #[default]
    V1,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HybridEnergyParamsV1 {
    pub usable_energy_j: f64,
    pub reserve_energy_j: f64,
    /// Optional physical ICE availability, resolved from an explicit fuel-energy envelope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum_ice_shaft_power_w: Option<f64>,
    pub max_regen_shaft_power_w: f64,
    pub max_deploy_shaft_power_w: f64,
    pub maximum_shaft_torque_nm: f64,
    /// Generator/inverter/store combined shaft-to-store efficiency.
    pub charge_efficiency: f64,
    /// Store/inverter/motor combined store-to-shaft efficiency.
    pub discharge_efficiency: f64,
    pub recoverable_brake_fraction: f64,
    pub reverse_driveline_efficiency: f64,
    /// Stored energy, deliberately distinct from a regulatory DC bus quantity.
    pub max_charge_store_energy_per_lap_j: f64,
    pub max_discharge_store_energy_per_lap_j: f64,
    pub auxiliary_power_w: f64,
}

impl HybridEnergyParamsV1 {
    pub fn validate(&self) -> Result<(), String> {
        let positive = [
            self.usable_energy_j,
            self.max_regen_shaft_power_w,
            self.max_deploy_shaft_power_w,
            self.maximum_shaft_torque_nm,
            self.max_charge_store_energy_per_lap_j,
            self.max_discharge_store_energy_per_lap_j,
        ];
        if positive.iter().any(|x| !x.is_finite() || *x <= 0.)
            || !self.reserve_energy_j.is_finite()
            || self.reserve_energy_j < 0.
            || self.reserve_energy_j >= self.usable_energy_j
            || !self.auxiliary_power_w.is_finite()
            || self.auxiliary_power_w < 0.
            || [
                self.charge_efficiency,
                self.discharge_efficiency,
                self.reverse_driveline_efficiency,
            ]
            .iter()
            .any(|x| !x.is_finite() || *x <= 0. || *x > 1.)
            || !self.recoverable_brake_fraction.is_finite()
            || !(0.0..=1.).contains(&self.recoverable_brake_fraction)
            || self
                .maximum_ice_shaft_power_w
                .is_some_and(|p| !p.is_finite() || p <= 0.)
        {
            return Err("hybrid V1: invalid physical parameters".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HybridEnergyStateV1 {
    pub stored_energy_j: f64,
    pub charged_store_energy_this_lap_j: f64,
    pub discharged_store_energy_this_lap_j: f64,
}

/// Bounded request, distinct from physical hardware. Conserve keeps recovered
/// energy and Attack may use the full installed envelope. The V1 Balanced cap
/// is 60%. Opt-in V2 and V3 sessions change how Balanced uses this envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HybridDeploymentModeV1 {
    Conserve,
    Balanced,
    Attack,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HybridEnergyInputV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment_mode_v1: Option<HybridDeploymentModeV1>,
    pub schema_version: HybridEnergyVersionV1,
    pub parameters: HybridEnergyParamsV1,
    pub initial_state: HybridEnergyStateV1,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct HybridEnergyLedgerV1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ice_power_limit_v1: Option<IcePowerLimitLedgerV1>,
    pub recovered_braking_wheel_j: f64,
    pub recovered_shaft_j: f64,
    pub reverse_driveline_loss_j: f64,
    pub charge_loss_j: f64,
    pub charged_store_energy_j: f64,
    pub discharged_store_energy_j: f64,
    pub deployed_shaft_j: f64,
    pub discharge_loss_j: f64,
    pub auxiliary_energy_j: f64,
    pub storage_change_j: f64,
    pub maximum_regen_shaft_power_w: f64,
    pub maximum_deploy_shaft_power_w: f64,
    pub maximum_shaft_torque_nm: f64,
    pub maximum_balance_residual_j: f64,
    pub steps: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IcePowerLimitLedgerV1 {
    pub limit_w: f64,
    pub maximum_delivered_power_w: f64,
    pub time_at_limit_s: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct HybridEnergyAccountingV1 {
    pub schema_version: HybridEnergyVersionV1,
    pub initial_state: HybridEnergyStateV1,
    pub final_state: HybridEnergyStateV1,
    pub ledger: HybridEnergyLedgerV1,
}

impl HybridEnergyAccountingV1 {
    pub fn accumulate(&mut self, other: &Self) {
        self.final_state = other.final_state;
        self.ledger.accumulate(&other.ledger);
    }
}

impl HybridEnergyLedgerV1 {
    pub fn accumulate(&mut self, x: &Self) {
        if let Some(other) = x.ice_power_limit_v1 {
            if let Some(current) = &mut self.ice_power_limit_v1 {
                current.limit_w = current.limit_w.min(other.limit_w);
                current.maximum_delivered_power_w = current
                    .maximum_delivered_power_w
                    .max(other.maximum_delivered_power_w);
                current.time_at_limit_s += other.time_at_limit_s;
            } else {
                self.ice_power_limit_v1 = Some(other);
            }
        }
        self.recovered_braking_wheel_j += x.recovered_braking_wheel_j;
        self.recovered_shaft_j += x.recovered_shaft_j;
        self.reverse_driveline_loss_j += x.reverse_driveline_loss_j;
        self.charge_loss_j += x.charge_loss_j;
        self.charged_store_energy_j += x.charged_store_energy_j;
        self.discharged_store_energy_j += x.discharged_store_energy_j;
        self.deployed_shaft_j += x.deployed_shaft_j;
        self.discharge_loss_j += x.discharge_loss_j;
        self.auxiliary_energy_j += x.auxiliary_energy_j;
        self.storage_change_j += x.storage_change_j;
        self.maximum_regen_shaft_power_w = self
            .maximum_regen_shaft_power_w
            .max(x.maximum_regen_shaft_power_w);
        self.maximum_deploy_shaft_power_w = self
            .maximum_deploy_shaft_power_w
            .max(x.maximum_deploy_shaft_power_w);
        self.maximum_shaft_torque_nm = self.maximum_shaft_torque_nm.max(x.maximum_shaft_torque_nm);
        self.maximum_balance_residual_j = self
            .maximum_balance_residual_j
            .max(x.maximum_balance_residual_j);
        self.steps += x.steps;
    }
    pub fn balance_residual_j(&self) -> f64 {
        self.recovered_braking_wheel_j
            - self.reverse_driveline_loss_j
            - self.charge_loss_j
            - self.deployed_shaft_j
            - self.discharge_loss_j
            - self.auxiliary_energy_j
            - self.storage_change_j
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HybridStepDemandV1 {
    pub duration_s: f64,
    pub requested_propulsion_shaft_j: f64,
    pub requested_braking_wheel_j: f64,
    pub shaft_angular_speed_rad_per_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HybridStepV1 {
    pub state: HybridEnergyStateV1,
    pub ice_shaft_j: f64,
    pub friction_braking_j: f64,
    pub ledger: HybridEnergyLedgerV1,
}

pub struct HybridEnergyControllerV1 {
    dispatch: Dispatch,
    parameters: HybridEnergyParamsV1,
}

enum Dispatch {
    Fixed(f64),
    Selective { peak_attack: bool },
    Planned(f64),
}

impl HybridEnergyControllerV1 {
    pub fn new(parameters: HybridEnergyParamsV1) -> Result<Self, String> {
        parameters.validate()?;
        Ok(Self {
            parameters,
            dispatch: Dispatch::Fixed(1.),
        })
    }
    pub fn with_mode(mut self, mode: Option<HybridDeploymentModeV1>) -> Self {
        self.dispatch = Dispatch::Fixed(match mode {
            Some(HybridDeploymentModeV1::Conserve) => 0.,
            Some(HybridDeploymentModeV1::Balanced) => 0.6,
            Some(HybridDeploymentModeV1::Attack) | None => 1.,
        });
        self
    }
    pub(crate) fn ice_power_limit_w(&self) -> Option<f64> {
        self.parameters.maximum_ice_shaft_power_w
    }

    pub(crate) fn usable_energy_j(&self) -> f64 {
        self.parameters.usable_energy_j
    }

    fn deployment_capacity_j(&self, s: HybridEnergyStateV1, dt: f64, omega: f64) -> f64 {
        let p = &self.parameters;
        let auxiliary = p.auxiliary_power_w * dt;
        let available = s.stored_energy_j - auxiliary;
        let ceiling_w = match self.dispatch {
            Dispatch::Fixed(fraction) => p.max_deploy_shaft_power_w * fraction,
            Dispatch::Selective { .. } => control::selective_ceiling_w(p, s),
            Dispatch::Planned(limit) => limit,
        };
        (ceiling_w * dt)
            .min(p.maximum_shaft_torque_nm * omega * dt)
            .min((available - p.reserve_energy_j).max(0.) * p.discharge_efficiency)
            .min(
                (p.max_discharge_store_energy_per_lap_j
                    - s.discharged_store_energy_this_lap_j
                    - auxiliary)
                    * p.discharge_efficiency,
            )
            .max(0.)
    }
    /// Force-envelope query for already validated segment state, finite dt and demand.
    /// It consumes no energy and does not assume charging later in this segment.
    pub(crate) fn propulsion_work_limit_j(
        &self,
        s: HybridEnergyStateV1,
        dt: f64,
        omega: f64,
        ice_fraction: f64,
    ) -> Option<f64> {
        self.parameters
            .maximum_ice_shaft_power_w
            .map(|limit| limit * ice_fraction * dt + self.deployment_capacity_j(s, dt, omega))
    }
    pub fn validate_state(&self, s: &HybridEnergyStateV1) -> Result<(), String> {
        let p = &self.parameters;
        if [
            s.stored_energy_j,
            s.charged_store_energy_this_lap_j,
            s.discharged_store_energy_this_lap_j,
        ]
        .iter()
        .any(|x| !x.is_finite() || *x < 0.)
            || s.stored_energy_j > p.usable_energy_j
            || s.charged_store_energy_this_lap_j > p.max_charge_store_energy_per_lap_j
            || s.discharged_store_energy_this_lap_j > p.max_discharge_store_energy_per_lap_j
        {
            return Err("hybrid V1: invalid energy state/budget".into());
        }
        Ok(())
    }
    /// A lap resets throughput budgets only. It never refills the store.
    pub fn begin_lap(&self, mut state: HybridEnergyStateV1) -> Result<HybridEnergyStateV1, String> {
        self.validate_state(&state)?;
        state.charged_store_energy_this_lap_j = 0.;
        state.discharged_store_energy_this_lap_j = 0.;
        Ok(state)
    }
    /// Pure transition: rejected coupling iterations cannot consume accepted SOC.
    pub fn step(
        &self,
        s: HybridEnergyStateV1,
        d: HybridStepDemandV1,
    ) -> Result<HybridStepV1, String> {
        self.step_with_ice_fraction(s, d, 1.)
    }

    pub(crate) fn step_with_ice_fraction(
        &self,
        s: HybridEnergyStateV1,
        d: HybridStepDemandV1,
        ice_fraction: f64,
    ) -> Result<HybridStepV1, String> {
        self.validate_state(&s)?;
        let p = &self.parameters;
        if !d.duration_s.is_finite()
            || d.duration_s <= 0.
            || d.duration_s > 3600.
            || [
                d.requested_propulsion_shaft_j,
                d.requested_braking_wheel_j,
                d.shaft_angular_speed_rad_per_s,
            ]
            .iter()
            .any(|x| !x.is_finite() || *x < 0.)
            || (d.requested_propulsion_shaft_j > 0. && d.requested_braking_wheel_j > 0.)
        {
            return Err("hybrid V1: invalid or simultaneous propulsion/braking demand".into());
        }
        let auxiliary = p.auxiliary_power_w * d.duration_s;
        if !auxiliary.is_finite() || auxiliary > s.stored_energy_j {
            return Err("hybrid V1: auxiliary supply exhausted".into());
        }
        if auxiliary > p.max_discharge_store_energy_per_lap_j - s.discharged_store_energy_this_lap_j
        {
            return Err("hybrid V1: auxiliary discharge budget exhausted".into());
        }
        // Supply auxiliaries from energy already present; never borrow future braking.
        let available = s.stored_energy_j - auxiliary;
        let torque_work =
            p.maximum_shaft_torque_nm * d.shaft_angular_speed_rad_per_s * d.duration_s;
        let recovered_shaft = (d.requested_braking_wheel_j
            * p.recoverable_brake_fraction
            * p.reverse_driveline_efficiency)
            .min(p.max_regen_shaft_power_w * d.duration_s)
            .min(torque_work)
            .min((p.usable_energy_j - available) / p.charge_efficiency)
            .min(
                (p.max_charge_store_energy_per_lap_j - s.charged_store_energy_this_lap_j)
                    / p.charge_efficiency,
            )
            .max(0.);
        let charged = recovered_shaft * p.charge_efficiency;
        let available_j = d
            .requested_propulsion_shaft_j
            .min(self.deployment_capacity_j(s, d.duration_s, d.shaft_angular_speed_rad_per_s))
            .max(0.);
        // Debit only accepted work. The thermal limit must be the same as
        // in the speed envelope, including a partial shift and driver lift.
        let mut ice_limit = p.maximum_ice_shaft_power_w;
        let deployed = match self.dispatch {
            Dispatch::Fixed(_) => available_j,
            Dispatch::Selective { .. } | Dispatch::Planned(_) => {
                if !(0. ..=1.).contains(&ice_fraction) {
                    return Err("selective hybrid: invalid available ICE fraction".into());
                }
                let limit = ice_limit.ok_or("selective hybrid: missing ICE limit")? * ice_fraction;
                ice_limit = Some(limit);
                (d.requested_propulsion_shaft_j - limit * d.duration_s)
                    .max(0.)
                    .min(available_j)
            }
        };
        let ice_work = d.requested_propulsion_shaft_j - deployed;
        if ice_limit.is_some_and(|limit| {
            ice_work > limit * d.duration_s + 1e-8 * (limit * d.duration_s).max(1.)
        }) {
            return Err("hybrid V1: ICE demand exceeds explicit shaft power limit".into());
        }
        let discharged = deployed / p.discharge_efficiency;
        let recovered_wheel = recovered_shaft / p.reverse_driveline_efficiency;
        let state = HybridEnergyStateV1 {
            stored_energy_j: available + charged - discharged,
            charged_store_energy_this_lap_j: s.charged_store_energy_this_lap_j + charged,
            discharged_store_energy_this_lap_j: s.discharged_store_energy_this_lap_j
                + discharged
                + auxiliary,
        };
        self.validate_state(&state)?;
        let mut ledger = HybridEnergyLedgerV1 {
            ice_power_limit_v1: p
                .maximum_ice_shaft_power_w
                .map(|limit| IcePowerLimitLedgerV1 {
                    limit_w: limit,
                    maximum_delivered_power_w: ice_work / d.duration_s,
                    time_at_limit_s: if ice_work / d.duration_s >= 0.999 * limit {
                        d.duration_s
                    } else {
                        0.
                    },
                }),
            recovered_braking_wheel_j: recovered_wheel,
            recovered_shaft_j: recovered_shaft,
            reverse_driveline_loss_j: recovered_wheel - recovered_shaft,
            charge_loss_j: recovered_shaft - charged,
            charged_store_energy_j: charged,
            discharged_store_energy_j: discharged,
            deployed_shaft_j: deployed,
            discharge_loss_j: discharged - deployed,
            auxiliary_energy_j: auxiliary,
            storage_change_j: state.stored_energy_j - s.stored_energy_j,
            maximum_regen_shaft_power_w: recovered_shaft / d.duration_s,
            maximum_deploy_shaft_power_w: deployed / d.duration_s,
            maximum_shaft_torque_nm: if d.shaft_angular_speed_rad_per_s > 0. {
                recovered_shaft.max(deployed) / d.duration_s / d.shaft_angular_speed_rad_per_s
            } else {
                0.
            },
            maximum_balance_residual_j: 0.,
            steps: 1,
        };
        ledger.maximum_balance_residual_j = ledger.balance_residual_j().abs();
        if !ledger.maximum_balance_residual_j.is_finite()
            || ledger.maximum_balance_residual_j > 1e-7 * recovered_wheel.max(deployed).max(1.)
        {
            return Err("hybrid V1: invalid energy balance".into());
        }
        Ok(HybridStepV1 {
            state,
            ice_shaft_j: d.requested_propulsion_shaft_j - deployed,
            friction_braking_j: d.requested_braking_wheel_j - recovered_wheel,
            ledger,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn params() -> HybridEnergyParamsV1 {
        HybridEnergyParamsV1 {
            usable_energy_j: 4e6,
            reserve_energy_j: 0.2e6,
            maximum_ice_shaft_power_w: None,
            max_regen_shaft_power_w: 120e3,
            max_deploy_shaft_power_w: 120e3,
            maximum_shaft_torque_nm: 500.,
            charge_efficiency: 0.9,
            discharge_efficiency: 0.9,
            recoverable_brake_fraction: 0.6,
            reverse_driveline_efficiency: 0.95,
            max_charge_store_energy_per_lap_j: 2e6,
            max_discharge_store_energy_per_lap_j: 4e6,
            auxiliary_power_w: 0.,
        }
    }
    fn demand(prop: f64, brake: f64) -> HybridStepDemandV1 {
        HybridStepDemandV1 {
            duration_s: 1.,
            requested_propulsion_shaft_j: prop,
            requested_braking_wheel_j: brake,
            shaft_angular_speed_rad_per_s: 1000.,
        }
    }
    pub(super) fn selective_controller() -> HybridEnergyControllerV1 {
        let mut p = params();
        p.maximum_ice_shaft_power_w = Some(340_000.);
        p.max_deploy_shaft_power_w = 300_000.;
        let mut c = HybridEnergyControllerV1::new(p).unwrap();
        c.dispatch = Dispatch::Selective { peak_attack: false };
        c
    }

    #[test]
    fn selective_spends_only_the_gap_including_a_derated_segment() {
        let c = selective_controller();
        let s = HybridEnergyStateV1 {
            stored_energy_j: 2e6,
            ..Default::default()
        };
        let d = demand(250e3, 0.);
        let nominal = c.step(s, d).unwrap();
        assert_eq!(nominal.state, s);
        assert_eq!(nominal.ice_shaft_j, 250e3);
        let limited = c.step_with_ice_fraction(s, d, 0.5).unwrap();
        assert_eq!(limited.ice_shaft_j, 170e3);
        assert_eq!(limited.ledger.deployed_shaft_j, 80e3);
        assert!((limited.state.stored_energy_j - (2e6 - 80e3 / 0.9)).abs() < 1e-8);
        assert_eq!(limited, c.step_with_ice_fraction(s, d, 0.5).unwrap());
        assert!(c.step_with_ice_fraction(s, d, 0.).is_err());
        for invalid in [f64::NAN, -0.01, 1.01] {
            assert!(c.step_with_ice_fraction(s, d, invalid).is_err());
        }
    }

    #[test]
    fn selective_debit_uses_the_same_limits_as_the_speed_envelope() {
        let c = selective_controller();
        for (stored, spent, expected) in [
            (2e6, 0., 180e3),
            (0.4e6, 0., 80e3),
            (2e6, 3.98e6, 18e3),
            (2e6, 4e6, 0.),
            (0., 0., 0.),
        ] {
            let s = HybridEnergyStateV1 {
                stored_energy_j: stored,
                discharged_store_energy_this_lap_j: spent,
                ..Default::default()
            };
            let work = c.propulsion_work_limit_j(s, 1., 1000., 0.5).unwrap();
            assert!((work - 170e3 - expected).abs() < 1e-7);
            let step = c.step_with_ice_fraction(s, demand(work, 0.), 0.5).unwrap();
            assert!((step.ledger.deployed_shaft_j - expected).abs() < 1e-7);
            assert!(step.ledger.balance_residual_j().abs() < 1e-7);
            assert!(
                c.step_with_ice_fraction(s, demand(work + 1., 0.), 0.5)
                    .is_err()
            );
        }
    }

    #[test]
    fn empty_store_cannot_deploy_or_borrow_later_braking() {
        let c = HybridEnergyControllerV1::new(params()).unwrap();
        let empty = HybridEnergyStateV1::default();
        let r = c.step(empty, demand(200e3, 0.)).unwrap();
        assert_eq!(r.ice_shaft_j, 200e3);
        assert_eq!(r.state.stored_energy_j, 0.);
        assert!(c.step(empty, demand(1., 1.)).is_err());
    }
    #[test]
    fn regeneration_obeys_axle_power_and_energy_conservation() {
        let c = HybridEnergyControllerV1::new(params()).unwrap();
        let r = c
            .step(HybridEnergyStateV1::default(), demand(0., 1e6))
            .unwrap();
        assert_eq!(r.ledger.recovered_shaft_j, 120e3);
        assert_eq!(r.state.stored_energy_j, 108e3);
        assert!(r.ledger.recovered_braking_wheel_j <= 600e3);
        assert!(r.ledger.balance_residual_j().abs() < 1e-8);
        assert_eq!(
            r.friction_braking_j + r.ledger.recovered_braking_wheel_j,
            1e6
        );
    }
    #[test]
    fn full_store_uses_friction_and_reserve_survives_deployment() {
        let c = HybridEnergyControllerV1::new(params()).unwrap();
        let full = HybridEnergyStateV1 {
            stored_energy_j: 4e6,
            ..Default::default()
        };
        let r = c.step(full, demand(0., 1e6)).unwrap();
        assert_eq!(r.ledger.recovered_braking_wheel_j, 0.);
        assert_eq!(r.friction_braking_j, 1e6);
        let near = HybridEnergyStateV1 {
            stored_energy_j: 210e3,
            ..Default::default()
        };
        let r = c.step(near, demand(1e6, 0.)).unwrap();
        assert_eq!(r.ledger.deployed_shaft_j, 9e3);
        assert_eq!(r.state.stored_energy_j, 200e3);
    }
    #[test]
    fn lap_budget_resets_without_refilling_battery() {
        let c = HybridEnergyControllerV1::new(params()).unwrap();
        let s = HybridEnergyStateV1 {
            stored_energy_j: 2e6,
            charged_store_energy_this_lap_j: 2e6,
            discharged_store_energy_this_lap_j: 0.,
        };
        assert_eq!(
            c.step(s, demand(0., 1e6))
                .unwrap()
                .ledger
                .recovered_braking_wheel_j,
            0.
        );
        let next = c.begin_lap(s).unwrap();
        assert_eq!(next.stored_energy_j, s.stored_energy_j);
        assert_eq!(next.charged_store_energy_this_lap_j, 0.);
    }
    #[test]
    fn finite_torque_and_causal_serial_round_trip_with_losses() {
        let c = HybridEnergyControllerV1::new(params()).unwrap();
        let mut brake = demand(0., 1e6);
        brake.shaft_angular_speed_rad_per_s = 1.;
        let r = c.step(HybridEnergyStateV1::default(), brake).unwrap();
        assert_eq!(r.ledger.recovered_shaft_j, 500.);
        let charged = c
            .step(HybridEnergyStateV1::default(), demand(0., 1e6))
            .unwrap();
        let mut p = params();
        p.reserve_energy_j = 0.;
        let c = HybridEnergyControllerV1::new(p).unwrap();
        let deployed = c.step(charged.state, demand(1e6, 0.)).unwrap();
        assert!(deployed.ledger.deployed_shaft_j < charged.ledger.recovered_braking_wheel_j);
        let mut total = charged.ledger;
        total.accumulate(&deployed.ledger);
        assert!(total.balance_residual_j().abs() < 1e-8);
        assert_eq!(deployed.state.stored_energy_j, 0.);
    }
    #[test]
    fn impossible_values_and_exhausted_auxiliary_supply_fail_atomically() {
        let mut p = params();
        p.charge_efficiency = 1.1;
        assert!(HybridEnergyControllerV1::new(p).is_err());
        p = params();
        p.auxiliary_power_w = 10.;
        let c = HybridEnergyControllerV1::new(p).unwrap();
        let empty = HybridEnergyStateV1::default();
        assert!(c.step(empty, demand(0., 1e6)).is_err());
        assert_eq!(empty.stored_energy_j, 0.);
        assert!(
            c.step(
                empty,
                HybridStepDemandV1 {
                    duration_s: f64::NAN,
                    ..demand(0., 0.)
                }
            )
            .is_err()
        );
    }
    #[test]
    fn serial_variable_steps_preserve_bounds_without_free_lap_charge() {
        let p = params();
        let c = HybridEnergyControllerV1::new(p).unwrap();
        let mut state = HybridEnergyStateV1 {
            stored_energy_j: 2e6,
            ..Default::default()
        };
        let mut counter = 17_u64;
        let mut ledger = HybridEnergyLedgerV1::default();
        for i in 0..20_000 {
            if i % 100 == 0 {
                state = c.begin_lap(state).unwrap();
            }
            counter = counter.wrapping_mul(6364136223846793005).wrapping_add(1);
            let a = (counter >> 32) as f64 / u32::MAX as f64;
            let dt = 0.01 + a;
            let d = HybridStepDemandV1 {
                duration_s: dt,
                requested_propulsion_shaft_j: if i % 3 == 0 { 0. } else { 500e3 * dt },
                requested_braking_wheel_j: if i % 3 == 0 { 2e6 * dt } else { 0. },
                shaft_angular_speed_rad_per_s: 1200. * a,
            };
            let step = c.step(state, d).unwrap();
            state = step.state;
            ledger.accumulate(&step.ledger);
            assert!(state.stored_energy_j >= 0. && state.stored_energy_j <= p.usable_energy_j);
        }
        assert!(ledger.balance_residual_j().abs() < 1e-4);
        assert!((state.stored_energy_j - 2e6 - ledger.storage_change_j).abs() < 1e-5);
    }
    #[test]
    fn controller_modes_limit_deployment_without_rewriting_state_or_hardware() {
        let state = HybridEnergyStateV1 {
            stored_energy_j: 3e6,
            ..Default::default()
        };
        let mut previous = -1.;
        for mode in [
            HybridDeploymentModeV1::Conserve,
            HybridDeploymentModeV1::Balanced,
            HybridDeploymentModeV1::Attack,
        ] {
            let controller = HybridEnergyControllerV1::new(params())
                .unwrap()
                .with_mode(Some(mode));
            let step = controller.step(state, demand(1e6, 0.)).unwrap();
            assert!(step.ledger.deployed_shaft_j > previous);
            assert_eq!(state.stored_energy_j, 3e6);
            assert!((step.ice_shaft_j + step.ledger.deployed_shaft_j - 1e6).abs() < 1e-8);
            assert!(step.ledger.balance_residual_j().abs() < 1e-8);
            previous = step.ledger.deployed_shaft_j;
        }
    }
}

/// Accepted segment sidecar. Does not change control, integration or result hashes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HybridTelemetryPointV1 {
    pub stored_energy_j: f64,
    pub state_of_charge_pct: f64,
    pub recovered_store_power_w: f64,
    pub deployed_shaft_power_w: f64,
}
