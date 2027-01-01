//! Offline summaries of accepted native points. No history or telemetry files.
use pitgun_racing_solver::{CORNER_CURVATURE_THRESHOLD_RAD_PER_M, SimulationSolution};
use serde_json::{Value, json};

/// Summaries over moving laps after the start. Only exact, ordered stations are
/// admitted, with no interpolation or mutable telemetry archive.
#[derive(Default)]
struct Station {
    index: usize,
    metres: u32,
    time_s: f64,
    speed_mps: f64,
    deployed_j: f64,
    recovered_j: f64,
}

#[derive(Default)]
pub(super) struct Profile {
    stations: Vec<Station>,
    laps: usize,
    vmax_mps: f64,
    shifts: u64,
    seconds: f64,
}

impl Profile {
    pub fn new(metres: &[u32], distance: &[f64]) -> Result<Self, String> {
        if metres.len() > 128 || metres.windows(2).any(|p| p[1] <= p[0]) {
            return Err("select at most 128 strictly increasing distance stations".into());
        }
        let mut p = Self::default();
        for &m in metres {
            let i = distance.partition_point(|x| *x < f64::from(m));
            if distance.get(i) != Some(&f64::from(m)) {
                return Err("station is not a native point".into());
            }
            p.stations.push(Station {
                index: i,
                metres: m,
                ..Station::default()
            })
        }
        Ok(p)
    }

    pub fn observe(&mut self, lap: &SimulationSolution) -> Result<(), String> {
        if self.stations.is_empty() {
            return Ok(());
        }
        let n = lap.t.len();
        let hybrid = &lap.hybrid_telemetry_v1;
        if n < 2
            || [lap.s.len(), lap.v.len(), lap.gear.len()]
                .into_iter()
                .any(|len| len != n)
            || (!hybrid.is_empty() && hybrid.len() != n)
            || lap
                .t
                .windows(2)
                .any(|p| !(p[1] - p[0]).is_finite() || p[1] < p[0])
        {
            return Err("unmatched profile channels".into());
        }
        if self
            .stations
            .iter()
            .any(|p| lap.s.get(p.index) != Some(&f64::from(p.metres)))
        {
            return Err("distance grid changed".into());
        }
        self.seconds += lap.t[n - 1] - lap.t[0];
        self.laps += 1;
        self.vmax_mps += lap.v.iter().copied().fold(0., f64::max);
        self.shifts += lap.gear.windows(2).filter(|v| v[0] != v[1]).count() as u64;
        let mut prev = 0;
        let (mut deployed, mut recovered) = (0., 0.);
        for station in &mut self.stations {
            let i = station.index;
            station.time_s += lap.t[i] - lap.t[0];
            station.speed_mps += lap.v[i];
            if !hybrid.is_empty() {
                for (p, t) in hybrid[prev..i].iter().zip(lap.t[prev..=i].windows(2)) {
                    let dt = t[1] - t[0];
                    deployed += p.deployed_shaft_power_w * dt;
                    recovered += p.recovered_store_power_w * dt;
                }
                station.deployed_j += deployed;
                station.recovered_j += recovered;
            }
            prev = i;
        }
        Ok(())
    }

    pub fn summary(&self) -> Option<Value> {
        if self.laps == 0 {
            return None;
        }
        let n = self.laps as f64;
        let stations = self
            .stations
            .iter()
            .map(|p| {
                json!({
                    "m":p.metres,"time_s":p.time_s/n,"kmh":p.speed_mps*3.6/n,
                    "deployed_j":p.deployed_j/n,"recovered_j":p.recovered_j/n
                })
            })
            .collect::<Vec<_>>();
        Some(json!({
            "laps": self.laps, "seconds": self.seconds/n,
            "mean_vmax_kmh": self.vmax_mps*3.6/n,
            "shifts": self.shifts as f64/n, "stations": stations
        }))
    }
}

#[derive(Default)]
pub(super) struct Dynamics {
    moving_s: f64,
    corner_s: f64,
    high_g_s: f64,
    peak_g: f64,
    surface_deg_s: f64,
    hot_c: f64,
    carcass_c: f64,
    wear: f64,
    shifts: u64,
    max_utilization: f64,
}

impl Dynamics {
    pub fn observe(
        &mut self,
        s: &SimulationSolution,
        kappa: &[f64],
        gravity: f64,
    ) -> Result<(), String> {
        let n = s.t.len();
        if n < 2
            || !gravity.is_finite()
            || gravity <= 0.
            || [
                s.v.len(),
                kappa.len(),
                s.gear.len(),
                s.tire_temp.len(),
                s.tire_wear.len(),
                s.tire_carcass_temp.len(),
                s.tire_force_utilization.len(),
            ]
            .into_iter()
            .any(|len| len != n)
            || s.t[n - 1] <= s.t[0]
        {
            return Err("unmatched dynamics channels".into());
        }
        // Segment start samples use the same curvilinear abscissa as the solver.
        // Pit service has no corresponding driving samples.
        for (i, t) in s.t.windows(2).enumerate() {
            let dt = t[1] - t[0];
            if !dt.is_finite() || dt < 0. || !s.v[i].is_finite() || !kappa[i].is_finite() {
                return Err("invalid driving sample".into());
            }
            let lat = s.v[i] * s.v[i] * kappa[i].abs() / gravity;
            self.peak_g = self.peak_g.max(lat);
            self.moving_s += dt;
            if kappa[i].abs() > CORNER_CURVATURE_THRESHOLD_RAD_PER_M {
                self.corner_s += dt;
            }
            if lat >= 4. {
                self.high_g_s += dt;
            }
            self.surface_deg_s += s.tire_temp[i] * dt;
        }
        self.shifts += s.gear.windows(2).filter(|v| v[0] != v[1]).count() as u64;
        for (m, x) in [
            (&mut self.hot_c, &s.tire_temp),
            (&mut self.carcass_c, &s.tire_carcass_temp),
            (&mut self.wear, &s.tire_wear),
            (&mut self.max_utilization, &s.tire_force_utilization),
        ] {
            *m = x.iter().copied().fold(*m, f64::max);
        }
        Ok(())
    }

    pub fn summary(&self) -> Value {
        json!({"surface_mean_c":self.surface_deg_s/self.moving_s,"surface_max_c":self.hot_c,
            "carcass_max_c":self.carcass_c,"max_wear":self.wear,"peak_lateral_g":self.peak_g,
            "time_ge_4g_s":self.high_g_s,"corner_s":self.corner_s,"driving_s":self.moving_s,
            "shifts":self.shifts,"peak_utilization":self.max_utilization})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pitgun_racing_solver::hybrid_energy::HybridTelemetryPointV1;

    fn lap() -> SimulationSolution {
        SimulationSolution {
            s: vec![0., 10., 50.],
            t: vec![91., 92., 95.],
            v: vec![10., 20., 15.],
            gear: vec![2, 3, 3],
            tire_temp: vec![80., 100., 110.],
            tire_carcass_temp: vec![78., 80., 83.],
            tire_wear: vec![0., 0.1, 0.2],
            tire_force_utilization: vec![0.9, 0.8, 0.],
            hybrid_telemetry_v1: vec![
                HybridTelemetryPointV1 {
                    deployed_shaft_power_w: 100.,
                    ..Default::default()
                },
                HybridTelemetryPointV1 {
                    recovered_store_power_w: 30.,
                    ..Default::default()
                },
                HybridTelemetryPointV1::default(),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn stations_integrate_segment_start_powers_once_and_mean_over_laps() {
        let mut sample = lap();
        let mut profile = Profile::new(&[0, 10, 50], &sample.s).unwrap();
        assert!(profile.summary().is_none());
        profile.observe(&sample).unwrap();
        sample.t[2] += 2.;
        profile.observe(&sample).unwrap();
        let r = profile.summary().unwrap();
        assert_eq!(r["laps"], 2);
        assert_eq!(r["seconds"], 5.);
        assert_eq!(r["shifts"], 1.);
        assert_eq!(r["stations"][0]["time_s"], 0.);
        assert_eq!(r["stations"][1]["deployed_j"], 100.);
        assert_eq!(r["stations"][1]["kmh"], 72.);
        assert_eq!(r["stations"][2]["time_s"], 5.);
        assert_eq!(r["stations"][2]["deployed_j"], 100.);
        assert_eq!(r["stations"][2]["recovered_j"], 120.);
    }

    #[test]
    fn invalid_or_misaligned_profiles_cannot_pollute_the_mean() {
        let mut sample = lap();
        assert!(Profile::new(&[0, 0], &sample.s).is_err());
        assert!(Profile::new(&[10, 0], &sample.s).is_err());
        assert!(Profile::new(&[12], &sample.s).is_err());
        let stations = (0..129).collect::<Vec<_>>();
        let distance = stations.iter().map(|&m| f64::from(m)).collect::<Vec<_>>();
        assert!(Profile::new(&stations[..128], &distance).is_ok());
        assert!(Profile::new(&stations, &distance).is_err());
        let mut profile = Profile::new(&[0, 50], &sample.s).unwrap();
        sample.s[2] = 51.;
        assert!(profile.observe(&sample).is_err());
        sample.s[2] = 50.;
        sample.hybrid_telemetry_v1.pop();
        assert!(profile.observe(&sample).is_err());
        assert!(profile.summary().is_none());
        sample.hybrid_telemetry_v1.clear();
        profile.observe(&sample).unwrap();
        assert_eq!(profile.summary().unwrap()["stations"][1]["recovered_j"], 0.);
    }

    #[test]
    fn dynamics_weight_by_driving_time_and_include_both_turn_directions() {
        let mut d = Dynamics::default();
        let sample = lap();
        assert!(d.observe(&sample, &[0.], 10.).is_err());
        d.observe(&sample, &[0., -0.1, 0.], 10.).unwrap();
        d.observe(&sample, &[0., 0.1, 0.], 10.).unwrap();
        let r = d.summary();
        assert_eq!(r["surface_mean_c"], 95.);
        assert_eq!(r["peak_lateral_g"], 4.);
        assert_eq!(r["surface_max_c"], 110.);
        assert_eq!(r["time_ge_4g_s"], 6.);
        assert_eq!(r["corner_s"], 6.);
        assert_eq!(r["driving_s"], 8.);
        assert_eq!(r["shifts"], 2);
    }
}
