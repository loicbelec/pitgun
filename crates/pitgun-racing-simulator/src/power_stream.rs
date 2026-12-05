//! Explicit power-channel policy. Legacy frames are never reinterpreted.
use crate::{
    FuelMassParamsV3, MechanicalParamsV3, ResolvedSimulationLapV3, VehicleParams, gateway_sample,
};
use pitgun_contract::{ArtifactIdentity, TelemetryFrame, canonical_json_digest};
use pitgun_racing_solver::power_telemetry::{PowerPointV1, project_lap_power_v1};

pub const POWER_CHANNELS: [(u16, &str, &str); 7] = [
    (5100, "sim.engine_load_pct", "%"),
    (5101, "sim.engine_available_w", "W"),
    (5102, "sim.engine_delivered_w", "W"),
    (5103, "sim.wheel_propulsion_w", "W"),
    (5104, "sim.driveline_loss_w", "W"),
    (5105, "sim.launch_regularization_w", "W"),
    (5106, "sim.drive_budget_w", "W"),
];

/// Native presentation cues, selected only by model0.16.2.
pub const READABLE_POWER_CHANNELS: [(u16, &str, &str); 3] = [
    (5107, "sim.engine_output_pct", "%"),
    (5108, "sim.engine_power_loss_pct", "%"),
    (5109, "sim.brake_force_kn", "kN"),
];
pub fn readable_power_telemetry_policy_identity() -> ArtifactIdentity {
    let policy = serde_json::json!({"schema":"pitgun.racing-readable-power-channel-policy/v1","base":energy_power_telemetry_policy_identity(),"channels":READABLE_POWER_CHANNELS,
        "engine_output":"min(100,100*accepted-shaft-power/accepted-available-thermal-power)*accepted-derating-factor;zero-if-no-capacity",
        "thermal_loss":"100*(1-accepted-segment-derating-factor)","braking":"accepted-native-brake-force-N/1000",
        "sampling":"same-causal-accepted-segment-as-energy-power;driving-only","physics":"unchanged"});
    ArtifactIdentity {
        id: "pitgun.racing-power-channel-policy".parse().unwrap(),
        version: "3.0.0".parse().unwrap(),
        digest: canonical_json_digest(&policy).unwrap(),
    }
}

pub fn power_telemetry_policy_identity() -> ArtifactIdentity {
    let policy = serde_json::json!({
        "schema":"pitgun.racing-power-channel-policy/v1", "channels":POWER_CHANNELS,
        "source":"native-lap-power-telemetry/v1", "sampling":"causal-hold-at-native-export-times",
        "terminal":"causal-hold-of-emitted-power-rows-within-driving-intervals",
        "absent_commands":[5008,5009],"replaced_legacy_power":5014,
    });
    ArtifactIdentity {
        id: "pitgun.racing-power-channel-policy".parse().unwrap(),
        version: "1.0.0".parse().unwrap(),
        digest: canonical_json_digest(&policy).expect("finite static power policy"),
    }
}

pub fn energy_power_telemetry_policy_identity() -> ArtifactIdentity {
    let policy = serde_json::json!({"schema":"pitgun.racing-energy-power-channel-policy/v1",
        "channels":POWER_CHANNELS,"source":"accepted-spatial-segment-work/divided-by-shared-duration",
        "availability":"mean-held-torque-thermal-cap-before-driver-and-shift",
        "sampling":"causal-hold-in-driving-interval-only","pedal_and_brake_commands":"absent",
        "launch_channel":"actual-clutch-slip-loss","full_history":"not-retained"});
    ArtifactIdentity {
        id: "pitgun.racing-power-channel-policy".parse().unwrap(),
        version: "2.0.0".parse().unwrap(),
        digest: canonical_json_digest(&policy).unwrap(),
    }
}

fn readable_cues(
    p: pitgun_racing_solver::longitudinal_energy::EnergyPowerPointV1,
    factor: f64,
    brake_n: f64,
) -> Result<[f64; 3], String> {
    if !factor.is_finite()
        || !(0.0..=1.0).contains(&factor)
        || !brake_n.is_finite()
        || brake_n < 0.0
    {
        return Err("invalid native power/braking cue".into());
    }
    // The accepted power cap is already checked above; min only removes its
    // permitted floating-point residual, not a physical excess.
    let output = if p.available_engine_w > 0.0 {
        (100.0 * p.shaft_w / p.available_engine_w).min(100.0) * factor
    } else {
        0.0
    };
    Ok([output, 100.0 * (1.0 - factor), brake_n / 1000.0])
}

/// Native stock and accepted mean segment powers; emitted by explicit catalog opt-in.
pub const HYBRID_CHANNELS: [(u16, &str, &str); 4] = [
    (5120, "sim.battery_soc_pct", "%"),
    (5121, "sim.battery_energy_j", "J"),
    (5122, "sim.battery_recovery_w", "W"),
    (5123, "sim.battery_deployment_w", "W"),
];
type PowerRowV1 = (i64, PowerPointV1, Option<[f64; 3]>, Option<[f64; 4]>);
/// Compact exported rows, not a second native history or full frame archive.
pub(crate) struct PowerLapCache {
    energy: bool,
    readable: bool,
    start_us: i64,
    end_us: i64,
    rows: Vec<PowerRowV1>,
}
impl PowerLapCache {
    // Explicit borrowed lap/time context and two independent versioned channel
    // switches keep this internal boundary free of extra allocation or builders.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_lap(
        lap: &ResolvedSimulationLapV3,
        vehicle: &VehicleParams,
        mechanical: MechanicalParamsV3,
        fuel: Option<FuelMassParamsV3>,
        times: &[f64],
        offset: f64,
        readable: bool,
        emit_hybrid: bool,
    ) -> Result<Self, String> {
        if lap.solution.longitudinal_model.is_some() {
            let solution = &lap.solution;
            if solution.t.len() < 2
                || solution.energy_power_points.len() != solution.t.len()
                || (readable
                    && (solution.engine_derating_factor.len() != solution.t.len()
                        || solution.brake_force_budget_n.len() != solution.t.len()))
            {
                return Err(
                    "energy power projection requires the accepted native segment powers".into(),
                );
            }
            let mut rows = Vec::with_capacity(times.len());
            for &time in times {
                if !time.is_finite() || time < solution.t[0] || time > *solution.t.last().unwrap() {
                    return Err("energy power sample outside accepted lap".into());
                }
                let i = solution
                    .t
                    .partition_point(|t| *t <= time)
                    .saturating_sub(1)
                    .min(solution.t.len() - 2);
                let p = solution.energy_power_points[i];
                if [
                    p.available_engine_w,
                    p.shaft_w,
                    p.wheel_w,
                    p.driveline_loss_w,
                    p.clutch_loss_w,
                ]
                .iter()
                .any(|x| !x.is_finite() || *x < 0.0)
                    || p.shaft_w > p.available_engine_w + 1e-6 + p.available_engine_w.abs() * 1e-9
                {
                    return Err("accepted energy power exceeds its physical request cap".into());
                }
                let hybrid = if emit_hybrid && !solution.hybrid_telemetry_v1.is_empty() {
                    if solution.hybrid_telemetry_v1.len() != solution.t.len() {
                        return Err(
                            "hybrid telemetry must align with accepted native points".into()
                        );
                    }
                    let h = solution.hybrid_telemetry_v1[i];
                    let values = [
                        h.state_of_charge_pct,
                        h.stored_energy_j,
                        h.recovered_store_power_w,
                        h.deployed_shaft_power_w,
                    ];
                    if values.iter().any(|v| !v.is_finite() || *v < 0.) || values[0] > 100. + 1e-9 {
                        return Err("invalid accepted hybrid telemetry".into());
                    }
                    Some(values)
                } else {
                    None
                };
                rows.push((
                    ((time + offset) * 1e6).round() as i64,
                    PowerPointV1 {
                        time_s: time,
                        engine_available_w: p.available_engine_w,
                        engine_delivered_w: p.shaft_w,
                        drive_budget_w: p.shaft_w * mechanical.driveline_efficiency,
                        wheel_propulsion_w: p.wheel_w,
                        driveline_loss_w: p.driveline_loss_w,
                        launch_regularization_w: p.clutch_loss_w,
                        equivalent_engine_load_pct: if p.available_engine_w > 0.0 {
                            (p.shaft_w / p.available_engine_w).min(1.0) * 100.0
                        } else {
                            0.0
                        },
                        shift_power_fraction: solution.shift_power_fraction[i],
                    },
                    if readable {
                        Some(readable_cues(
                            p,
                            solution.engine_derating_factor[i],
                            solution.brake_force_budget_n[i],
                        )?)
                    } else {
                        None
                    },
                    hybrid,
                ));
            }
            return Ok(Self {
                energy: true,
                readable,
                start_us: ((solution.t[0] + offset) * 1e6).round() as i64,
                end_us: ((solution.t.last().unwrap() + offset) * 1e6).round() as i64,
                rows,
            });
        }
        let projection = project_lap_power_v1(&lap.solution, vehicle, mechanical, fuel)?;
        let us = |t: f64| ((t + offset) * 1e6).round() as i64;
        let start_us = us(*lap.solution.t.first().ok_or("missing power lap start")?);
        let end_us = us(*lap.solution.t.last().ok_or("missing power lap end")?);
        let rows = projection
            .sample_at_times(times)?
            .into_iter()
            .map(|p| (us(p.time_s), p, None, None))
            .collect();
        Ok(Self {
            energy: false,
            readable: false,
            start_us,
            end_us,
            rows,
        })
    }
    fn at(&self, time: i64) -> Option<&PowerRowV1> {
        if time < self.start_us || time >= self.end_us {
            return None;
        }
        let index = self.rows.partition_point(|(t, _, _, _)| *t <= time);
        index.checked_sub(1).map(|i| &self.rows[i])
    }
}

pub(crate) fn apply_power_frames(frames: &mut [TelemetryFrame], caches: &[PowerLapCache]) {
    let energy = caches.first().is_some_and(|c| c.energy);
    let readable = caches.first().is_some_and(|c| c.readable);
    let policy = if readable {
        readable_power_telemetry_policy_identity()
    } else if energy {
        energy_power_telemetry_policy_identity()
    } else {
        power_telemetry_policy_identity()
    };
    for frame in frames {
        frame
            .samples
            .retain(|s| ![5008, 5009, 5014].contains(&s.parameter_id));
        frame
            .metadata
            .insert("power_telemetry_policy".into(), policy.digest.to_string());
        frame.metadata.insert(
            "power_telemetry_version".into(),
            if readable {
                "pitgun.racing-readable-power-channel-policy/v1"
            } else if energy {
                "pitgun.racing-energy-power-channel-policy/v1"
            } else {
                "pitgun.racing-power-channel-policy/v1"
            }
            .into(),
        );
        let index = caches.partition_point(|c| c.start_us <= frame.timestamp_us);
        let point = index
            .checked_sub(1)
            .and_then(|i| caches[i].at(frame.timestamp_us));
        if let Some((_, p, cue, hybrid)) = point {
            let values = [
                p.equivalent_engine_load_pct,
                p.engine_available_w,
                p.engine_delivered_w,
                p.wheel_propulsion_w,
                p.driveline_loss_w,
                p.launch_regularization_w,
                p.drive_budget_w,
            ];
            frame.samples.extend(
                POWER_CHANNELS
                    .iter()
                    .zip(values)
                    .map(|((id, _, _), v)| gateway_sample(*id, v)),
            );
            if let Some(cue) = cue {
                frame.samples.extend(
                    READABLE_POWER_CHANNELS
                        .iter()
                        .zip(cue)
                        .map(|((id, _, _), v)| gateway_sample(*id, *v)),
                );
            }
            if let Some(values) = hybrid {
                frame.samples.extend(
                    HYBRID_CHANNELS
                        .iter()
                        .zip(values)
                        .map(|((id, _, _), value)| gateway_sample(*id, *value)),
                );
                frame.metadata.insert(
                    "hybrid_telemetry_version".into(),
                    "pitgun.racing-hybrid-telemetry/v1".into(),
                );
            }
            frame.samples.sort_by_key(|s| s.parameter_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivered_output_keeps_thermal_loss_visible_and_braking_physical() {
        use pitgun_racing_solver::longitudinal_energy::EnergyPowerPointV1;
        let full = EnergyPowerPointV1 {
            available_engine_w: 80000.0,
            shaft_w: 80000.0,
            ..Default::default()
        };
        let cue = readable_cues(full, 0.8, 2000.0).unwrap();
        assert_eq!(cue[0], 80.0);
        assert!((cue[1] - 20.0).abs() < 1e-12);
        assert_eq!(cue[2], 2.0);
        let part = EnergyPowerPointV1 {
            shaft_w: 40000.0,
            ..full
        };
        assert_eq!(readable_cues(part, 0.8, 0.0).unwrap()[0], 40.0);
        assert_eq!(
            readable_cues(EnergyPowerPointV1::default(), 0.0, 3000.0).unwrap(),
            [0.0, 100.0, 3.0]
        );
        assert!(readable_cues(full, f64::NAN, 0.0).is_err());
        assert!(readable_cues(full, 0.8, -1.0).is_err());
    }
    #[test]
    fn terminal_sampling_does_not_leak_power_into_a_pit_gap_or_a_future_lap() {
        let p = PowerPointV1 {
            time_s: 0.0,
            engine_available_w: 100.0,
            engine_delivered_w: 80.0,
            drive_budget_w: 72.0,
            wheel_propulsion_w: 72.0,
            driveline_loss_w: 8.0,
            launch_regularization_w: 0.0,
            equivalent_engine_load_pct: 80.0,
            shift_power_fraction: 1.0,
        };
        let cache = PowerLapCache {
            energy: false,
            readable: false,
            start_us: 10,
            end_us: 30,
            rows: vec![(10, p.clone(), None, None), (20, p, None, None)],
        };
        assert!(cache.at(9).is_none());
        assert!(cache.at(10).is_some());
        assert!(cache.at(29).is_some());
        assert!(cache.at(30).is_none());
        assert!(cache.at(50).is_none());
    }
}
