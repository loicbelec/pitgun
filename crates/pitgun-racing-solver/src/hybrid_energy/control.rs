//! Explicit candidate for the Racing solver. No network, callbacks or driver ids.
//! The caller selects the revision once, before the first lap. No wire default.
use super::{
    Dispatch, HybridDeploymentModeV1, HybridEnergyControllerV1, HybridEnergyInputV1,
    HybridEnergyParamsV1, HybridEnergyStateV1, HybridPlanV4,
};
use crate::ResolvedSimulationRequestV3;

/// Rust-only opt-in. The same choice must be pinned for the whole grid and replay.
/// In both cases Attack and Conserve retain their V1 meaning.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HybridControlV2 {
    /// Isolate the electric split without changing driver effort.
    PowerOnly,
    /// Use the same split and anticipate braking according to fuel demand.
    WithCoasting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    V2(HybridControlV2),
    V3,
    V4(Option<HybridPlanV4>),
    Live {
        plan: Option<HybridPlanV4>,
        peak_attack: bool,
    },
}

pub(crate) struct HybridSession {
    pub preview_mps: Option<f64>,
    pub plan: Option<HybridPlanV4>,
    pub live: Option<super::LiveSlot>,
    pub controller: HybridEnergyControllerV1,
    pub initial_state: HybridEnergyStateV1,
    pub fuel: Option<FuelPlan>,
    pub canonical_brake_zero: bool,
}

impl HybridSession {
    pub fn new(
        input: &ResolvedSimulationRequestV3,
        hybrid: HybridEnergyInputV1,
        control: Option<Control>,
    ) -> Result<Self, String> {
        let mut controller =
            HybridEnergyControllerV1::new(hybrid.parameters)?.with_mode(hybrid.deployment_mode_v1);
        controller.validate_state(&hybrid.initial_state)?;
        if hybrid.initial_state.charged_store_energy_this_lap_j != 0.
            || hybrid.initial_state.discharged_store_energy_this_lap_j != 0.
        {
            return Err(
                "hybrid kernel V1: a new session requires lap-start throughput counters".into(),
            );
        }
        if hybrid.parameters.auxiliary_power_w != 0. {
            return Err("hybrid kernel V1: service auxiliary policy is not yet qualified; require zero explicit auxiliary load".into());
        }
        let mut fuel = None;
        let mut plan = None;
        if let Some(law) = control {
            let mode = hybrid.deployment_mode_v1.ok_or(match law {
                Control::V2(_) => "hybrid V2 requires an explicit deployment mode",
                Control::V3 => "hybrid V3 requires an explicit deployment mode",
                Control::V4(_) | Control::Live { .. } => {
                    "hybrid tactics require an explicit deployment mode"
                }
            })?;
            if let Control::V4(candidate)
            | Control::Live {
                plan: candidate, ..
            } = law
            {
                if mode != HybridDeploymentModeV1::Balanced {
                    return Err("hybrid V4 requires the Balanced baseline".into());
                }
                if let Some(order) = candidate {
                    order.validate(input.lap_count)?;
                }
                plan = candidate;
            }
            if mode == HybridDeploymentModeV1::Balanced {
                let max_ice = controller
                    .ice_power_limit_w()
                    .ok_or("selective hybrid: missing ICE limit")?;
                controller.dispatch = Dispatch::Selective {
                    peak_attack: matches!(
                        law,
                        Control::Live {
                            peak_attack: true,
                            ..
                        }
                    ),
                };
                if law != Control::V2(HybridControlV2::PowerOnly) {
                    fuel = Some(FuelPlan::new(input, max_ice)?);
                }
            }
        }
        Ok(Self {
            preview_mps: fuel
                .as_ref()
                .filter(|_| {
                    matches!(
                        control,
                        Some(Control::V3 | Control::V4(_) | Control::Live { .. })
                    )
                })
                .map(|f| f.equilibrium_mps),
            plan,
            live: matches!(control, Some(Control::Live { .. })).then(super::LiveSlot::default),
            controller,
            initial_state: hybrid.initial_state,
            fuel,
            canonical_brake_zero: control.is_some(),
        })
    }
}

/// Convert the *currently* accessible store to shaft power over six seconds.
/// The step still enforces the hard energy, torque and throughput limits.
pub(super) fn selective_ceiling_w(p: &HybridEnergyParamsV1, s: HybridEnergyStateV1) -> f64 {
    let balanced = p.max_deploy_shaft_power_w * 0.6;
    stock_ceiling_w(p, s).min(balanced)
}

pub(super) fn stock_ceiling_w(p: &HybridEnergyParamsV1, s: HybridEnergyStateV1) -> f64 {
    50_000. + available_shaft_j(p, s) / 6.
}

pub(super) fn available_shaft_j(p: &HybridEnergyParamsV1, s: HybridEnergyStateV1) -> f64 {
    let store_j = (s.stored_energy_j - p.reserve_energy_j).max(0.).min(
        (p.max_discharge_store_energy_per_lap_j - s.discharged_store_energy_this_lap_j).max(0.),
    );
    store_j * p.discharge_efficiency
}

/// One prior lap, replaced progressively by accepted fuel measurements. No
/// reference lap, track table, additional simulation or telemetry history.
pub(crate) struct FuelPlan {
    equilibrium_mps: f64,
    first_estimate_kg: f64,
    start_kg: f64,
    laps: u16,
}

impl FuelPlan {
    fn new(input: &ResolvedSimulationRequestV3, max_ice_w: f64) -> Result<Self, String> {
        let fuel = input
            .fuel_mass
            .ok_or("selective hybrid requires work-based fuel consumption")?;
        let chassis = &input.vehicle.chassis;
        let rolling =
            chassis.c_rr * (chassis.mass_empty + input.state.total_mass_delta()) * chassis.g;
        let drag = 0.5 * chassis.rho * input.mechanical.fixed_drag_area_m2;
        let wheel_w = max_ice_w * input.mechanical.driveline_efficiency;
        let stations = &input.track.s;
        let length_m = stations.last().ok_or("empty track")? - stations[0];
        if ![length_m, drag, wheel_w]
            .iter()
            .all(|x| x.is_finite() && *x > 0.)
            || !rolling.is_finite()
            || rolling < 0.
        {
            return Err("invalid fuel forecast inputs".into());
        }
        // Steady, flat, ICE-only equilibrium. This is a consumption prior,
        // not an estimate of lap time. Fixed work per session, even in WASM.
        let (mut low, mut high) = (0., 200.);
        if (rolling + drag * high * high) * high < wheel_w {
            return Err("fuel forecast: equilibrium outside supported speed range".into());
        }
        for _ in 0..28 {
            let v = 0.5 * (low + high);
            if (rolling + drag * v * v) * v < wheel_w {
                low = v;
            } else {
                high = v;
            }
        }
        let kg_s = max_ice_w * fuel.brake_specific_fuel_consumption_kg_per_kwh / 3.6e6
            + fuel.idle_fuel_flow_kg_per_s;
        let estimate = length_m * kg_s / high;
        if !estimate.is_finite() || estimate <= 0. {
            return Err("invalid initial fuel projection".into());
        }
        Ok(Self {
            equilibrium_mps: high,
            first_estimate_kg: estimate,
            start_kg: input.state.fuel_mass,
            laps: input.lap_count.max(1),
        })
    }

    /// The start estimate counts as one lap. Project each remaining lap,
    /// keeping the measured burn of completed laps (including any service).
    fn projected_kg(&self, completed: u16, left_kg: f64) -> f64 {
        let used = (self.start_kg - left_kg).max(0.);
        let kg_lap = (self.first_estimate_kg + used) / (1. + f64::from(completed));
        used + f64::from(self.laps - completed) * kg_lap
    }

    pub fn approach(&self, completed: u16, left_kg: f64) -> Approach {
        // Aim to retain 2% of the starting mass. Saturate at a 103% forecast.
        // This is a bounded demand control, not a guarantee of finishing.
        let pressure =
            ((self.projected_kg(completed, left_kg) / self.start_kg - 0.98) / 0.05).clamp(0., 1.);
        Approach {
            seconds: 1.5 + pressure,
            limit_m: 100. + 50. * pressure,
        }
    }
}

pub(crate) struct Approach {
    seconds: f64,
    limit_m: f64,
}

/// Estimate distance until the current speed meets the braking envelope
/// under the local deceleration. Flat and gently falling limits are ignored.
pub(super) fn distance_to_braking_m(speed: f64, bound: f64, next: f64, ds: f64) -> Option<f64> {
    let drop = (bound - next) * (bound + next);
    if drop <= 10. * ds {
        return None;
    }
    Some(((bound - speed) * (bound + speed)).max(0.) * ds / drop)
}

impl Approach {
    /// The braking envelope is already available in the solver. No lookahead
    /// into future driver commands, lap states, or future energy recovery.
    pub fn effort(&self, speed: f64, bound: f64, next: f64, ds: f64) -> f64 {
        if speed <= 30. {
            return 1.;
        }
        let Some(distance) = distance_to_braking_m(speed, bound, next, ds) else {
            return 1.;
        };
        let length_m = (self.seconds * speed).min(self.limit_m);
        let proximity = (1. - distance / length_m).clamp(0., 1.);
        1. - ((speed - 30.) / 10.).clamp(0., 1.) * proximity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_fuel_changes_the_next_approach_without_accumulating_on_retry() {
        let plan = FuelPlan {
            equilibrium_mps: 70.,
            first_estimate_kg: 1.9,
            start_kg: 100.,
            laps: 50,
        };
        assert_eq!(plan.projected_kg(0, 100.), 95.);
        assert_eq!(plan.projected_kg(50, 13.), 87.);
        let normal = plan.approach(25, 53.);
        let under_pressure = plan.approach(25, 50.);
        let saturated = plan.approach(25, 40.);
        assert_eq!(normal.seconds, 1.5);
        assert!(
            under_pressure.seconds > normal.seconds && under_pressure.seconds < saturated.seconds
        );
        assert_eq!(saturated.seconds, 2.5);
        assert_eq!(normal.seconds, plan.approach(25, 53.).seconds);
        assert!(under_pressure.effort(60., 70., 69.8, 1.) < normal.effort(60., 70., 69.8, 1.));
    }

    #[test]
    fn approach_only_tapers_high_speed_demand_near_braking() {
        let a = Approach {
            seconds: 1.5,
            limit_m: 100.,
        };
        assert_eq!(a.effort(60., 60., 60., 1.), 1.);
        assert_eq!(a.effort(60., 60., 61., 1.), 1.);
        assert_eq!(a.effort(25., 25., 24., 1.), 1.);
        assert_eq!(a.effort(60., 60., 59., 1.), 0.);
        assert_eq!(a.effort(35., 35., 34., 1.), 0.5);
        assert_eq!(a.effort(60., 90., 89.9, 1.), 1.);
    }
}
