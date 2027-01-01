//! Local 3.5 L comparison. These hypotheses are never catalog engine IDs.
//! Keep the real chassis, gear slider, losses and fuel reserve. V5 also tests cooling.
use crate::{
    RunRaceRequest, V3CandidateExperimentProfile, qualified_career::QualifiedResolvedCarV1,
    resolve_v3_transmission_gear_ratios,
};
use serde::Deserialize;

#[cfg(any(feature = "local-works-v7", not(target_arch = "wasm32")))]
pub mod wing;

// Shared by the native sensitivity study and the unsigned Works V3 build.
// The installed part selects a fixed dry mass, never a cumulative credit.
pub const CARBON_DRY_MASS_KG: f64 = 784.;

/// Local 3.5 L study only. Top-gear targets at 98% of maximum engine speed.
/// The same scale applies to both engines and leaves the six internal ratios alone.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FinalDrive {
    #[default]
    Catalog,
    /// Native sensitivity grid in 5 m/s increments with quarter-travel steps.
    Short,
    /// Full 70–95 m/s sweep, available at 20% intervals on the test bench.
    Season,
}

impl FinalDrive {
    fn parameters(
        self,
        mut params: crate::V3TransmissionResolutionParams,
    ) -> crate::V3TransmissionResolutionParams {
        if self != Self::Catalog {
            params.minimum_target_top_speed_mps = 70.;
            params.maximum_target_top_speed_mps = if self == Self::Short { 90. } else { 95. };
        }
        params
    }
}

#[test]
fn season_gear_slider_reproduces_the_six_probe_targets_and_keeps_catalog_defaults() {
    let params =
        |drive: FinalDrive| drive.parameters(crate::V3TransmissionResolutionParams::default());
    let season = params(FinalDrive::Season);
    let catalog = params(FinalDrive::Catalog);
    let short = params(FinalDrive::Short);
    season.validate().unwrap();
    assert_eq!(catalog.target_top_speed_mps(0.), 85.);
    assert_eq!(catalog.target_top_speed_mps(1.), 105.);
    assert_eq!(season.target_engine_speed_fraction, 0.98);
    for i in 0..=5 {
        let sampled = if i < 5 {
            short.target_top_speed_mps(i as f64 / 4.)
        } else {
            catalog.target_top_speed_mps(0.5)
        };
        assert_eq!(sampled, 70. + 5. * i as f64);
        assert_eq!(season.target_top_speed_mps(i as f64 / 5.), sampled);
    }
}

// Only change the two radiator conductances after the catalog has resolved
// the complete entrant. In particular the cooling inlet drag is left intact.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "test", rename_all = "kebab-case", deny_unknown_fields)]
pub enum CoolingTrial {
    FixedRadiator { points: u8 },
    Compact,
}

impl CoolingTrial {
    pub fn size(self, points: f64) -> Result<f64, String> {
        if !(0.0..=20.).contains(&points) || points.fract() != 0. {
            return Err("expected whole cooling points within the career range".into());
        }
        match self {
            Self::FixedRadiator { points: k } if k <= 20 => Ok(0.75 + 0.125 * f64::from(k)),
            Self::FixedRadiator { .. } => Err("invalid control radiator".into()),
            Self::Compact => Ok(0.82 + 0.04 * points),
        }
    }

    pub fn fit(self, car: &mut QualifiedResolvedCarV1, points: f64) -> Result<(), String> {
        let size = self.size(points)?;
        let heat = &mut car
            .input
            .thermal_physics_v2
            .as_mut()
            .ok_or("missing thermal model")?
            .engine;
        // Fail closed on catalog drift or a rival whose resolved setup
        // differs from the exported car. These are the Era IV v1.10.7 values.
        let reference = 70. * (0.75 + 0.125 * points);
        for value in [
            heat.radiator_idle_conductance_w_per_k,
            heat.radiator_speed_conductance_w_per_k_mps,
        ] {
            if !value.is_finite() || (value - reference).abs() > 1e-9 {
                return Err("unexpected Era IV reference radiator".into());
            }
        }
        heat.radiator_idle_conductance_w_per_k = 70. * size;
        heat.radiator_speed_conductance_w_per_k_mps = 70. * size;
        Ok(())
    }
}

pub fn fit_carbon_monocoque(car: &mut QualifiedResolvedCarV1) -> Result<(), String> {
    let chassis = &mut car.input.vehicle.chassis;
    if car.hybrid.is_some() || chassis.mass_empty != 800. {
        return Err("unexpected hardware before carbon monocoque".into());
    }
    chassis.mass_empty = CARBON_DRY_MASS_KG;
    Ok(())
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Architecture {
    V10,
    V12,
}

struct Specification {
    // Piecewise linear full-load shaft torque in Nm at each crank speed.
    map: &'static [(u16, u16)],
    upshift: f64,
    downshift: f64,
    ratios: [f64; 6],
    efficiency: f64,
}

impl Architecture {
    pub fn id(self) -> &'static str {
        match self {
            Self::V10 => "study:v10_3500:v1",
            Self::V12 => "study:v12_3500:v1",
        }
    }

    fn spec(self) -> Specification {
        match self {
            Self::V10 => Specification {
                map: &[
                    (0, 130),
                    (2500, 189),
                    (5000, 268),
                    (7000, 328),
                    (8500, 367),
                    (10000, 391),
                    (11000, 396),
                    (12000, 387),
                    (12800, 375),
                    (13200, 354),
                    (13500, 315),
                ],
                upshift: 13100.,
                downshift: 7650.,
                ratios: [3.36, 2.45, 1.88, 1.48, 1.20, 1.],
                efficiency: 0.34,
            },
            Self::V12 => Specification {
                map: &[
                    (0, 115),
                    (2500, 147),
                    (5000, 218),
                    (7000, 275),
                    (8500, 320),
                    (10000, 366),
                    (11000, 386),
                    (12000, 397),
                    (13000, 391),
                    (13500, 382),
                    (13800, 361),
                    (14000, 327),
                ],
                upshift: 13700.,
                downshift: 8400.,
                ratios: [3.18, 2.38, 1.86, 1.48, 1.20, 1.],
                efficiency: 0.33,
            },
        }
    }

    pub fn fit(
        self,
        request: &RunRaceRequest,
        actor: &str,
        car: &mut QualifiedResolvedCarV1,
    ) -> Result<(), String> {
        self.fit_with_drive(request, actor, car, FinalDrive::Catalog)
    }

    pub fn fit_with_drive(
        self,
        request: &RunRaceRequest,
        actor: &str,
        car: &mut QualifiedResolvedCarV1,
        drive: FinalDrive,
    ) -> Result<(), String> {
        if request.input.era != 4
            || request.era.is_some_and(|era| era != 4)
            || request
                .input
                .competitor_vehicle_components
                .get(actor)
                .and_then(|c| c.engine_id.as_deref())
                != Some("v6t")
            || car.hybrid.is_some()
        {
            return Err("works study requires the era IV turbo baseline".into());
        }
        let setup = &request
            .input
            .race
            .competitors
            .iter()
            .find(|c| c.id == actor)
            .ok_or("missing study entrant")?
            .tuning;
        let spec = self.spec();
        let profile = V3CandidateExperimentProfile::default();
        let gain = profile
            .development_resolution
            .ok_or("no development curve")?
            .engine_torque_gain_at_cap;
        let share =
            (setup.engine_points / profile.tuning_response.development_points_cap).clamp(0., 1.);
        let input = &mut car.input;
        let engine = &mut input.vehicle.engine;
        engine.n_rpm = spec.map.iter().map(|&(rpm, _)| f64::from(rpm)).collect();
        engine.trq = spec
            .map
            .iter()
            .map(|&(_, nm)| (f64::from(nm) / 1000.) * (1. + gain * share))
            .collect();
        engine.n_idle = 2500.;
        engine.n_max = *engine.n_rpm.last().ok_or("empty torque map")?;
        input.mechanical.upshift_rpm = spec.upshift;
        input.mechanical.downshift_rpm = spec.downshift;
        engine.gear_ratios = spec.ratios.to_vec();
        input.vehicle.engine.gear_ratios = resolve_v3_transmission_gear_ratios(
            &input.vehicle,
            setup.gear_ratio_slider,
            &drive.parameters(
                profile
                    .transmission_resolution
                    .ok_or("no transmission law")?,
            ),
        )?;
        let thermal = input
            .thermal_physics_v2
            .as_ref()
            .ok_or("missing thermal model")?;
        let fuel = input.fuel_mass.as_mut().ok_or("missing fuel model")?;
        if fuel.maximum_ice_shaft_power_w.is_some() {
            return Err("unexpected flow cap on study baseline".into());
        }
        fuel.brake_specific_fuel_consumption_kg_per_kwh =
            3_600_000. / (thermal.engine.fuel_lower_heating_value_j_per_kg * spec.efficiency);
        fuel.validate()?;
        thermal.validate(fuel)
    }
}

#[cfg(feature = "local-works-v2")]
pub(crate) mod preview {
    use super::*;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    use Architecture::{V10, V12};

    #[cfg(all(test, feature = "local-works-v7", not(target_arch = "wasm32")))]
    mod catalog_test;

    pub(crate) const CARBON_ID: &str = "local_carbon_monocoque_v1";

    #[cfg(feature = "local-works-v7")]
    pub(crate) const RIVAL_WING: wing::WingPolicy = wing::WingPolicy::Strong;

    // Frozen on Sakhir and Montreal, with no access to the player's tune, pace
    // or session. The input is the regular catalog projection at this budget.
    #[cfg(feature = "local-works-v5")]
    pub(crate) fn reallocate(actor: &str, stock: [u16; 4]) -> Result<[u16; 4], String> {
        if stock.iter().any(|&p| p > 20) {
            return Err("unbounded works allocation".into());
        }
        let floor = match architecture(actor, None)? {
            V10 => 5,
            V12 if actor == "pedro_gaseoso" => 7,
            V12 => 6,
        };
        let weights = [2 * (20 - stock[0]), 4 * (20 - stock[1]), 20 - stock[2]];
        let mut points = stock;
        while points[3] > floor {
            // Compare exact quotients. The first equal score wins.
            let mut best = None;
            for i in [1, 0, 2] {
                if points[i] < 20
                    && best.is_none_or(|j: usize| {
                        weights[i] * (1 + points[j] - stock[j])
                            > weights[j] * (1 + points[i] - stock[i])
                    })
                {
                    best = Some(i);
                }
            }
            let Some(axis) = best else { break };
            points[axis] += 1;
            points[3] -= 1;
        }
        Ok(points)
    }

    /// Full-distance trials only. Driver identity and lap count are the
    /// complete inputs. No dependence on the human's plan, setup or position.
    #[cfg(feature = "local-works-v4")]
    pub(crate) fn rival_plan(
        actor: &str,
        laps: u16,
    ) -> Option<pitgun_racing_contract::CompetitorStintStrategy> {
        use pitgun_racing_contract::{CompetitorStintStrategy, RaceStint};
        if laps <= 5 {
            return None;
        }
        let medium = (u32::from(laps) * 2 / 5) as u16;
        let short = (u32::from(laps) * 3 / 10) as u16;
        let stint = |tire: &str, laps| RaceStint {
            tire_id: tire.to_owned(),
            laps,
        };
        let stints = match actor {
            "charles_leclair" => vec![stint("hard", laps - medium), stint("medium", medium)],
            "isa_kadjar" => vec![
                stint("medium", short),
                stint("hard", laps - 2 * short),
                stint("medium", short),
            ],
            "daniel_enchantier" => vec![stint("medium", medium), stint("hard", laps - medium)],
            _ => return None,
        };
        let pit_laps = stints[..stints.len() - 1]
            .iter()
            .scan(0, |total, s| {
                *total += s.laps;
                Some(*total)
            })
            .collect();
        Some(CompetitorStintStrategy { stints, pit_laps })
    }

    // Independent of the selected player engine, track, tune and race order.
    const GRID: [(&str, Architecture); 9] = [
        ("franz_hermann", V10),
        ("charles_leclair", V12),
        ("luis_amilton", V12),
        ("smooth_operator", V10),
        ("isa_kadjar", V10),
        ("pedro_gaseoso", V12),
        ("battery_voltas", V10),
        ("daniel_enchantier", V12),
        ("goat_tifi", V10),
    ];

    impl Architecture {
        pub(crate) fn component(self) -> &'static str {
            match self {
                V10 => "local_v10_3500_v2",
                V12 => "local_v12_3500_v2",
            }
        }

        fn scale(self) -> f64 {
            // Same order of operations as the native revision 2 comparison.
            match self {
                V10 => 525. / (375. * 12800. * std::f64::consts::PI * 2. / 60000.),
                V12 => 1.,
            }
        }

        pub(crate) fn fuel(self) -> f64 {
            160. * V12.spec().efficiency / self.spec().efficiency
        }

        fn description(self) -> Value {
            let spec = self.spec();
            json!({
                "id":self.component(), "fuel_kg":self.fuel(), "efficiency":spec.efficiency,
                "idle_rpm":2500, "max_rpm":spec.map.last().unwrap().0,"gear_count":spec.ratios.len(),
                "rpm_samples":spec.map.iter().map(|p|p.0).collect::<Vec<_>>(),
                "torque_samples":spec.map.iter().map(|p|f64::from(p.1)/1000.*self.scale()).collect::<Vec<_>>(),
            })
        }
    }

    pub(crate) fn metadata() -> Value {
        let mut grid = json!({
            "v10": V10.description(), "v12": V12.description(),
            "opponents": GRID.iter().map(|(id,arch)|(*id,arch.component())).collect::<BTreeMap<_,_>>()
        });
        #[cfg(feature = "local-works-v6")]
        {
            let p = FinalDrive::Season.parameters(crate::V3TransmissionResolutionParams::default());
            grid["final_drive"] = json!({
                "min_mps":p.minimum_target_top_speed_mps,
                "max_mps":p.maximum_target_top_speed_mps,
                "rpm_fraction":p.target_engine_speed_fraction,
            });
        }
        if cfg!(feature = "local-works-v3") {
            grid["chassis"] = json!({"id":CARBON_ID,"mass_empty_kg":CARBON_DRY_MASS_KG});
        }
        #[cfg(feature = "local-works-v4")]
        {
            // The dev server reads the prepared stints from this binary once.
            // The UI can display them before starting without a parallel rule.
            use crate::qualified_career::{FIVE_ERA_BYTES, QualifiedCareerProfile};
            let profile: QualifiedCareerProfile =
                serde_json::from_slice(FIVE_ERA_BYTES).expect("embedded five-era profile");
            let mut plans = BTreeMap::new();
            for context in profile.contexts.iter().filter(|c| c.era == 4) {
                let laps: u16 = context.cases[0]
                    .strategy
                    .stints
                    .iter()
                    .map(|s| s.laps)
                    .sum();
                plans.entry(laps).or_insert_with(|| {
                    GRID.iter()
                        .filter_map(|(actor, _)| rival_plan(actor, laps).map(|p| (*actor, p)))
                        .collect::<BTreeMap<_, _>>()
                });
            }
            grid["race_plans_by_laps"] = json!(plans);
            #[cfg(feature = "local-works-v7")]
            {
                // The Pit Wall reads these final values once from this exact WASM.
                // The same policy runs again at admission, even after a reload.
                let mut wings = BTreeMap::new();
                for context in profile.contexts.iter().filter(|c| c.era == 4) {
                    let by_actor = context
                        .cases
                        .iter()
                        .map(|driver| {
                            let setting = RIVAL_WING
                                .setting(&context.circuit, driver.downforce)
                                .expect("pinned Era IV centerline and slider");
                            (&driver.actor, setting)
                        })
                        .collect::<BTreeMap<_, _>>();
                    wings.insert(&context.circuit, by_actor);
                }
                grid["downforce_by_circuit"] = json!(wings);
            }
            #[cfg(feature = "local-works-v5")]
            {
                // All 16 Era IV contexts in this pinned profile have the same
                // weights. Export the resulting table once for preparation in JS.
                let context = profile.contexts.iter().find(|c| c.era == 4).unwrap();
                let allocations = context
                    .cases
                    .iter()
                    .map(|driver| {
                        let rows = (0..=80)
                            .map(|cap| {
                                let stock = crate::qualified_career::project_allocation(
                                    driver.allocation,
                                    cap,
                                )
                                .expect("pinned works weights");
                                reallocate(&driver.actor, stock).expect("pinned works rival")
                            })
                            .collect::<Vec<_>>();
                        (&driver.actor, rows)
                    })
                    .collect::<BTreeMap<_, _>>();
                grid["allocations_by_actor"] = json!(allocations);
            }
        }
        grid
    }

    pub(crate) fn architecture(id: &str, engine: Option<&str>) -> Result<Architecture, String> {
        if id == "player" {
            [V10, V12]
                .into_iter()
                .find(|a| Some(a.component()) == engine)
                .ok_or("the local works class requires a V10 or V12".into())
        } else {
            GRID.iter()
                .find(|(actor, _)| *actor == id)
                .map(|p| p.1)
                .ok_or("unknown works class rival".into())
        }
    }

    // Only after the complete experimental grid passes canonical validation.
    // Reuse the IV catalog for chassis, driver, thermal and tire resolution.
    // The pinned maps replace the base hardware before the first solver step.
    pub(crate) fn baseline(request: &mut RunRaceRequest) -> Result<Architecture, String> {
        let player = architecture(
            "player",
            request
                .input
                .competitor_vehicle_components
                .get("player")
                .and_then(|c| c.engine_id.as_deref()),
        )?;
        for car in request.input.competitor_vehicle_components.values_mut() {
            car.engine_id = Some("v6t".into());
            if cfg!(feature = "local-works-v3")
                && car.chassis_id.take().as_deref() != Some(CARBON_ID)
            {
                return Err("missing prepared carbon monocoque".into());
            }
        }
        request.input.initial_fuel_mass_kg = Some(160.);
        Ok(player)
    }

    pub(crate) fn equip(
        request: &RunRaceRequest,
        player: Architecture,
        cars: &mut BTreeMap<String, QualifiedResolvedCarV1>,
    ) -> Result<(), String> {
        for (actor, car) in cars {
            let arch = architecture(actor, Some(player.component()))?;
            #[cfg(feature = "local-works-v6")]
            arch.fit_with_drive(request, actor, car, FinalDrive::Season)?;
            #[cfg(not(feature = "local-works-v6"))]
            arch.fit(request, actor, car)?;
            if cfg!(feature = "local-works-v3") {
                fit_carbon_monocoque(car)?;
            }
            #[cfg(feature = "local-works-v5")]
            {
                let entrant = request
                    .input
                    .race
                    .competitors
                    .iter()
                    .find(|c| c.id == *actor)
                    .ok_or("missing works cooling setup")?;
                // Match thermal_career on development bonuses above the axis cap.
                let points = entrant.tuning.cooling_points.round().clamp(0., 20.);
                CoolingTrial::Compact.fit(car, points)?;
            }
            for value in &mut car.input.vehicle.engine.trq {
                *value *= arch.scale();
            }
            car.input.state.fuel_mass = arch.fuel();
        }
        Ok(())
    }
}
