//! Experimental one- or two-lap intent over the selective controller.
//! No target charge is ever written into the accepted physical state.
use super::{
    HybridEnergyParamsV1, HybridEnergyStateV1,
    control::{available_shaft_j, selective_ceiling_w},
};
use serde::{Deserialize, Serialize};

// Tactical calibration, shared by every layout. Preserve acceleration out
// of slow corners. Up to 20% of the usable window may be set aside above
// 90% of estimated ICE-only cruise, progressively from 50% to 85% distance.
const SAVE_FRACTION: f64 = 0.20;
const ATTACK_CEILING_SCALE: f64 = 1.30;

/// V6 can spend more when the store is full without raising the hardware
/// rating or erasing the pacing, traction or braking constraints.
pub(super) fn peak_attack_w(p: &HybridEnergyParamsV1, stock: HybridEnergyStateV1) -> f64 {
    (super::control::stock_ceiling_w(p, stock) * ATTACK_CEILING_SCALE)
        .min(p.max_deploy_shaft_power_w)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HybridTacticV4 {
    Harvest,
    Attack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HybridPlanV4 {
    /// One-based, inclusive. Absence of an order means V3 Balanced.
    pub first_lap: u16,
    pub mode: HybridTacticV4,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<HybridTacticV4>,
}

impl HybridPlanV4 {
    pub fn validate(self, laps: u16) -> Result<(), String> {
        if self.first_lap == 0
            || self.first_lap > laps
            || (self.next.is_some() && self.first_lap == laps)
        {
            return Err("hybrid V4: tactic outside the session".into());
        }
        Ok(())
    }

    pub fn at(self, lap: u16) -> Option<HybridTacticV4> {
        match lap.checked_sub(self.first_lap) {
            Some(0) => Some(self.mode),
            Some(1) => self.next,
            _ => None,
        }
    }
}

impl HybridTacticV4 {
    /// The returned stock is a *planning view* only. Both the feasibility
    /// solve and the ledger still use the real stock, power and torque limits.
    pub(super) fn ceiling(
        self,
        p: &HybridEnergyParamsV1,
        mut stock: HybridEnergyStateV1,
        distance: f64,
        length: f64,
        speed_ratio: f64,
        exit_scale: f64,
    ) -> (HybridEnergyStateV1, f64) {
        match self {
            Self::Harvest => {
                let ramp = ((distance / length - 0.50) / 0.35).clamp(0., 1.);
                let fast = ((speed_ratio - 0.55) / 0.35).clamp(0., 1.);
                let held = SAVE_FRACTION * ramp * fast * (p.usable_energy_j - p.reserve_energy_j);
                stock.stored_energy_j = (stock.stored_energy_j - held).max(p.reserve_energy_j);
                let limit = selective_ceiling_w(p, stock) * exit_scale;
                (
                    stock,
                    if held > 0. {
                        limit.min(available_shaft_j(p, stock) / 0.5)
                    } else {
                        limit
                    },
                )
            }
            Self::Attack => {
                let limit = selective_ceiling_w(p, stock) * ATTACK_CEILING_SCALE;
                (stock, limit.min(p.max_deploy_shaft_power_w))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HybridTacticV4::{Attack, Harvest};
    use super::*;

    #[test]
    fn timing_is_bounded_and_independent_of_retries() {
        let pair = HybridPlanV4 {
            first_lap: 2,
            mode: Harvest,
            next: Some(Attack),
        };
        assert!(pair.validate(3).is_ok());
        assert!(pair.validate(2).is_err());
        assert!(
            HybridPlanV4 {
                first_lap: 0,
                ..pair
            }
            .validate(3)
            .is_err()
        );
        assert!(
            HybridPlanV4 {
                first_lap: u16::MAX,
                ..pair
            }
            .validate(u16::MAX)
            .is_err()
        );
        assert_eq!(
            [1, 2, 2, 3, 4].map(|l| pair.at(l)),
            [None, Some(Harvest), Some(Harvest), Some(Attack), None]
        );
        let one = HybridPlanV4 { next: None, ..pair };
        assert!(one.validate(2).is_ok());
        assert_eq!(one.at(3), None);
        assert!(
            serde_json::from_str::<HybridPlanV4>(r#"{"first_lap":2,"mode":"attack","boost":2}"#)
                .is_err()
        );
    }

    #[test]
    fn saving_respects_corner_exits_and_attack_respects_the_hardware() {
        let controller = crate::hybrid_energy::tests::selective_controller();
        let p = &controller.parameters;
        let stock = HybridEnergyStateV1 {
            stored_energy_j: p.reserve_energy_j + (p.usable_energy_j - p.reserve_energy_j) * 0.1,
            ..Default::default()
        };
        let base = (stock, selective_ceiling_w(p, stock));
        assert_eq!(Harvest.ceiling(p, stock, 0.4, 1., 1., 1.), base);
        assert_eq!(Harvest.ceiling(p, stock, 0.9, 1., 0.4, 1.), base);
        assert_eq!(Harvest.ceiling(p, stock, 0.9, 1., 1., 1.).1, 0.);
        let (unchanged, limit) = Attack.ceiling(p, stock, 0.9, 1., 1., 1.);
        assert_eq!(unchanged, stock);
        assert!(limit > base.1 && limit <= p.max_deploy_shaft_power_w);
        let full = HybridEnergyStateV1 {
            stored_energy_j: p.usable_energy_j,
            ..stock
        };
        assert_eq!(peak_attack_w(p, full), p.max_deploy_shaft_power_w);
        assert!(peak_attack_w(p, full) > Attack.ceiling(p, full, 0.9, 1., 1., 1.).1);
        assert!(peak_attack_w(p, stock) <= peak_attack_w(p, full));
    }
}
