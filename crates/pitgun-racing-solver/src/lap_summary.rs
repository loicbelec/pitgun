//! Fold the accepted spatial samples in their original order. The optional
//! dense terminal trace and the always available lap stream share the same
//! coordinates, seam convention and diagnostics.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct LapOffset {
    pub first: usize,
    pub distance_m: f64,
    pub time_s: f64,
}

impl LapOffset {
    pub fn append_samples(self, lap: &SimulationSolution, dst: &mut SimulationSolution) {
        let i = self.first;
        dst.s.extend(lap.s[i..].iter().map(|s| s + self.distance_m));
        dst.t.extend(lap.t[i..].iter().map(|t| t + self.time_s));
        // Some channels do not exist on older physical models. Segment powers
        // and hybrid vectors only belong to the live lap.
        dst.v.extend_from_slice(lap.v.get(i..).unwrap_or_default());
        dst.power
            .extend_from_slice(lap.power.get(i..).unwrap_or_default());
        dst.temp
            .extend_from_slice(lap.temp.get(i..).unwrap_or_default());
        dst.gear
            .extend_from_slice(lap.gear.get(i..).unwrap_or_default());
        dst.lap_index
            .extend_from_slice(lap.lap_index.get(i..).unwrap_or_default());
        dst.tire_temp
            .extend_from_slice(lap.tire_temp.get(i..).unwrap_or_default());
        dst.tire_carcass_temp
            .extend_from_slice(lap.tire_carcass_temp.get(i..).unwrap_or_default());
        dst.tire_wear
            .extend_from_slice(lap.tire_wear.get(i..).unwrap_or_default());
        dst.tire_force_utilization
            .extend_from_slice(lap.tire_force_utilization.get(i..).unwrap_or_default());
        dst.tire_normal_load_n
            .extend_from_slice(lap.tire_normal_load_n.get(i..).unwrap_or_default());
        dst.tire_available_force_n
            .extend_from_slice(lap.tire_available_force_n.get(i..).unwrap_or_default());
        dst.brake_force_budget_n
            .extend_from_slice(lap.brake_force_budget_n.get(i..).unwrap_or_default());
        dst.driver_cornering_utilization.extend_from_slice(
            lap.driver_cornering_utilization
                .get(i..)
                .unwrap_or_default(),
        );
        dst.driver_braking_utilization
            .extend_from_slice(lap.driver_braking_utilization.get(i..).unwrap_or_default());
        dst.driver_traction_utilization
            .extend_from_slice(lap.driver_traction_utilization.get(i..).unwrap_or_default());
        dst.engine_derating_factor
            .extend_from_slice(lap.engine_derating_factor.get(i..).unwrap_or_default());
        dst.shift_power_fraction
            .extend_from_slice(lap.shift_power_fraction.get(i..).unwrap_or_default());
    }
}

#[derive(Default)]
pub(super) struct SampleStats {
    min: f64,
    max: f64,
    count: usize,
    sum: f64,
}

impl SampleStats {
    fn extend(&mut self, samples: &[f64], offset: LapOffset) {
        let values = samples.get(offset.first..).unwrap_or_default();
        if self.count == 0
            && let Some(x) = values.first()
        {
            self.min = *x;
            self.max = *x;
        }
        self.count += values.len();
        for &value in values {
            self.min = self.min.min(value);
            self.max = self.max.max(value);
            // No reduction by lap: grouping additions would change the digest.
            self.sum += value;
        }
    }

    fn mean(&self) -> f64 {
        self.sum / self.count.max(1) as f64
    }

    pub fn min_limit(&self) -> f64 {
        if self.count == 0 {
            1.0
        } else {
            self.min.min(1.0)
        }
    }

    pub fn realized(&self, requested_limit: f64) -> DriverUtilizationDiagnosticsV3 {
        DriverUtilizationDiagnosticsV3 {
            requested_limit,
            minimum_realized: self.min,
            mean_realized: self.mean(),
            maximum_realized: self.max,
        }
    }
}

#[derive(Default)]
pub(super) struct SessionSummary {
    pub setup: SetupTotals,
    pub max_temperature_c: f64,
    pub last_time_s: f64,
    pub cornering: SampleStats,
    pub braking: SampleStats,
    pub traction: SampleStats,
    usage: SampleStats,
    normal: SampleStats,
    available: SampleStats,
}

impl SessionSummary {
    pub fn new(track: &Track) -> Result<Self, String> {
        Ok(Self {
            setup: SetupTotals::new(track)?,
            ..Default::default()
        })
    }

    pub fn accept(
        &mut self,
        track: &Track,
        lap: &SimulationSolution,
        vehicle: &VehicleParams,
        response: CurvatureAeroResponse,
        offset: LapOffset,
    ) -> Result<(), String> {
        self.last_time_s = lap.t.last().copied().unwrap_or_default() + offset.time_s;
        self.max_temperature_c = lap.temp[offset.first..]
            .iter()
            .copied()
            .fold(self.max_temperature_c, f64::max);
        self.cornering
            .extend(&lap.driver_cornering_utilization, offset);
        self.braking.extend(&lap.driver_braking_utilization, offset);
        self.traction
            .extend(&lap.driver_traction_utilization, offset);
        self.usage.extend(&lap.tire_force_utilization, offset);
        self.normal.extend(&lap.tire_normal_load_n, offset);
        self.available.extend(&lap.tire_available_force_n, offset);
        self.setup.observe(track, lap, vehicle, response, offset)
    }

    pub fn tire_diagnostics(
        &self,
        generated_heat_j: f64,
        contact_workload_j: f64,
        base_contact_workload_j: Option<f64>,
        correction_contact_workload_j: Option<f64>,
        correction_generated_heat_j: Option<f64>,
    ) -> TireDiagnosticsV3 {
        TireDiagnosticsV3 {
            maximum_combined_utilization: self.usage.max.max(0.0),
            mean_combined_utilization: self.usage.mean(),
            minimum_normal_load_n: self.normal.min,
            maximum_normal_load_n: self.normal.max,
            minimum_available_force_n: self.available.min,
            maximum_available_force_n: self.available.max,
            generated_heat_kj: generated_heat_j / 1_000.0,
            contact_workload_mj: contact_workload_j / 1_000_000.0,
            base_contact_workload_mj: base_contact_workload_j.map(|value| value / 1_000_000.0),
            correction_contact_workload_mj: correction_contact_workload_j
                .map(|value| value / 1_000_000.0),
            correction_generated_heat_kj: correction_generated_heat_j.map(|value| value / 1_000.0),
        }
    }
}

#[derive(Default)]
pub(super) struct SetupTotals {
    circuit: CircuitDescriptorsV1,
    observed_time_s: f64,
    straight_time_s: f64,
    corner_time_s: f64,
    straight_speed_time_m: f64,
    corner_speed_time_m: f64,
    acceleration_time_s: f64,
    braking_time_s: f64,
    steady_speed_time_s: f64,
    gear_shift_count: u64,
    near_max_rpm_time_s: f64,
    maximum_observed_rpm: f64,
    maximum_gear_used: u8,
    aerodynamic_drag_work_j: f64,
    downforce_time_ns: f64,
    maximum_downforce_n: f64,
}

impl SetupTotals {
    pub fn new(track: &Track) -> Result<Self, String> {
        Ok(Self {
            circuit: describe_circuit(track)?,
            ..Default::default()
        })
    }

    pub fn observe(
        &mut self,
        track: &Track,
        solution: &SimulationSolution,
        vehicle: &VehicleParams,
        curvature_response: CurvatureAeroResponse,
        offset: LapOffset,
    ) -> Result<(), String> {
        let sample_count = solution
            .s
            .len()
            .min(solution.t.len())
            .min(solution.v.len())
            .min(solution.gear.len())
            .min(solution.lap_index.len());
        if sample_count < 2 {
            return Err("solution must contain at least 2 aligned samples".to_string());
        }

        // At a seam the duplicate first sample was discarded, and the
        // remaining cross-lap segment was skipped in the terminal trace.
        for index in (offset.first + 1)..sample_count {
            if solution.lap_index[index] != solution.lap_index[index - 1] {
                continue;
            }
            // Apply offsets before taking differences to preserve rounding.
            let elapsed_s =
                (solution.t[index] + offset.time_s) - (solution.t[index - 1] + offset.time_s);
            let end_m = solution.s[index] + offset.distance_m;
            let start_m = solution.s[index - 1] + offset.distance_m;
            let distance_m = end_m - start_m;
            if !elapsed_s.is_finite()
                || !distance_m.is_finite()
                || elapsed_s <= 0.0
                || distance_m <= 0.0
            {
                continue;
            }

            let speed_mps = 0.5 * (solution.v[index] + solution.v[index - 1]);
            if !speed_mps.is_finite() || speed_mps < 0.0 {
                return Err("solution contains an invalid speed".to_string());
            }
            let track_position_m = (0.5 * (end_m + start_m)).rem_euclid(self.circuit.length_m);
            let curvature_rad_per_m = interp_linear(track_position_m, &track.s, &track.kappa).abs();
            let corner_mode = curvature_rad_per_m >= CORNER_CURVATURE_THRESHOLD_RAD_PER_M;
            if corner_mode {
                self.corner_time_s += elapsed_s;
                self.corner_speed_time_m += speed_mps * elapsed_s;
            } else {
                self.straight_time_s += elapsed_s;
                self.straight_speed_time_m += speed_mps * elapsed_s;
            }

            let acceleration_mps2 = (solution.v[index] - solution.v[index - 1]) / elapsed_s;
            if acceleration_mps2 > LONGITUDINAL_ACCELERATION_THRESHOLD_MPS2 {
                self.acceleration_time_s += elapsed_s;
            } else if acceleration_mps2 < -LONGITUDINAL_ACCELERATION_THRESHOLD_MPS2 {
                self.braking_time_s += elapsed_s;
            } else {
                self.steady_speed_time_s += elapsed_s;
            }

            if solution.gear[index] != solution.gear[index - 1] {
                self.gear_shift_count += 1;
            }
            let gear_index = solution.gear[index].max(1) as usize - 1;
            self.maximum_gear_used = self.maximum_gear_used.max(solution.gear[index]);
            if let Some(ratio) = vehicle.engine.gear_ratios.get(gear_index) {
                let rpm = rpm_from_speed_gear(speed_mps, *ratio, &vehicle.chassis);
                self.maximum_observed_rpm = self.maximum_observed_rpm.max(rpm);
                if rpm >= NEAR_MAX_RPM_RATIO * vehicle.engine.n_max {
                    self.near_max_rpm_time_s += elapsed_s;
                }
            }

            let (drag_n, downforce_n) = aero_forces(
                speed_mps,
                curvature_rad_per_m,
                &vehicle.aero,
                &vehicle.chassis,
                curvature_response,
                corner_mode,
            );
            self.aerodynamic_drag_work_j += drag_n * distance_m;
            self.downforce_time_ns += downforce_n * elapsed_s;
            self.maximum_downforce_n = self.maximum_downforce_n.max(downforce_n);
            self.observed_time_s += elapsed_s;
        }

        Ok(())
    }

    pub fn finish(&self, vehicle: &VehicleParams) -> Result<SetupResponseDiagnosticsV1, String> {
        let Self {
            circuit,
            observed_time_s,
            straight_time_s,
            corner_time_s,
            straight_speed_time_m,
            corner_speed_time_m,
            acceleration_time_s,
            braking_time_s,
            steady_speed_time_s,
            gear_shift_count,
            near_max_rpm_time_s,
            maximum_observed_rpm,
            maximum_gear_used,
            aerodynamic_drag_work_j,
            downforce_time_ns,
            maximum_downforce_n,
        } = *self;
        if observed_time_s <= 0.0 {
            return Err("solution contains no measurable segments".to_string());
        }

        Ok(SetupResponseDiagnosticsV1 {
            schema_version: SetupResponseDiagnosticsVersion::V1,
            corner_curvature_threshold_rad_per_m: CORNER_CURVATURE_THRESHOLD_RAD_PER_M,
            longitudinal_acceleration_threshold_mps2: LONGITUDINAL_ACCELERATION_THRESHOLD_MPS2,
            near_max_rpm_ratio: NEAR_MAX_RPM_RATIO,
            circuit,
            observed_time_s,
            straight_time_s,
            corner_time_s,
            mean_straight_speed_kph: if straight_time_s > 0.0 {
                3.6 * straight_speed_time_m / straight_time_s
            } else {
                0.0
            },
            mean_corner_speed_kph: if corner_time_s > 0.0 {
                3.6 * corner_speed_time_m / corner_time_s
            } else {
                0.0
            },
            acceleration_time_s,
            braking_time_s,
            steady_speed_time_s,
            gear_shift_count,
            near_max_rpm_time_s,
            maximum_observed_rpm,
            maximum_rpm_utilization: if vehicle.engine.n_max > 0.0 {
                maximum_observed_rpm / vehicle.engine.n_max
            } else {
                0.0
            },
            maximum_gear_used,
            aerodynamic_drag_work_kj: aerodynamic_drag_work_j / 1000.0,
            mean_downforce_n: downforce_time_ns / observed_time_s,
            maximum_downforce_n,
        })
    }
}
