//! Aerodynamic preparation for the local Era IV field and its native probes.
//! Inputs are the circuit geometry and each rival's original wing setting.
use serde::Deserialize;

// Hundredths of a radian of clipped, absolute heading change per km.
// Derived once from the pinned physical centerlines. The test below verifies
// every entry so the browser never needs to scan a lap or load a second map.
const BEND_DENSITY: [(&str, i32); 16] = [
    ("BARCELONA", 540),
    ("BUDAPEST", 590),
    ("MELBOURNE", 452),
    ("MEXICO", 553),
    ("MONACO", 599),
    ("MONTREAL", 427),
    ("MONZA", 383),
    ("SAKHIR", 563),
    ("SAOPAULO", 474),
    ("SHANGHAI", 548),
    ("SILVERSTONE", 446),
    ("SINGAPORE", 541),
    ("SPA", 425),
    ("SPIELBERG", 394),
    ("SUZUKA", 480),
    ("ZANDVOORT", 552),
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "kebab-case")]
pub enum WingPolicy {
    Moderate,
    Strong,
}

impl WingPolicy {
    pub fn setting(self, track: &str, stock: f64) -> Result<f64, String> {
        if !(0.0..=1.0).contains(&stock) {
            return Err("invalid baseline downforce".into());
        }
        let id = crate::normalize_track_id(track);
        let (_, density) = BEND_DENSITY
            .iter()
            .find(|(t, _)| *t == id)
            .ok_or("missing geometry for Era IV wing trial")?;
        // Leave fast-track choices intact. Above 4.50 rad/km, round the
        // increment to the closest 5 slider points. Both slopes are hypotheses.
        let (step, cap) = match self {
            Self::Moderate => (40, 4),
            Self::Strong => (20, 7),
        };
        let steps = ((density - 450 + step / 2) / step).clamp(0, cap);
        if steps == 0 {
            return Ok(stock);
        }
        Ok(((stock * 100.).round() + f64::from(steps * 5)).min(100.) / 100.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EmbeddedCatalog, RacingCatalogSnapshot, qualified_career};
    use std::collections::BTreeMap;

    #[test]
    fn wing_profile_matches_every_era_iv_physical_centerline() {
        let snapshot = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
        let catalog = EmbeddedCatalog::from_snapshot(&snapshot).unwrap();
        let profile = qualified_career::profile(&snapshot).unwrap();
        let measured = profile
            .contexts
            .iter()
            .filter(|c| c.era == 4)
            .map(|c| {
                let t = &catalog.get_track(&c.circuit).unwrap().track;
                assert_eq!(t.s.len(), t.kappa.len());
                // Integrate over distance, not sample count. Clip at a radius
                // of 75 m so that isolated hairpins cannot dominate this proxy.
                let turn: f64 =
                    t.s.windows(2)
                        .zip(&t.kappa)
                        .map(|(s, k)| (s[1] - s[0]) * k.abs().min(1. / 75.))
                        .sum();
                let km = (t.s.last().unwrap() - t.s[0]) / 1000.;
                (c.circuit.as_str(), (100. * turn / km).round() as i32)
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(measured, BTreeMap::from(BEND_DENSITY));
    }

    #[test]
    fn wing_bounds_aliases_and_fast_circuits() {
        for policy in [WingPolicy::Moderate, WingPolicy::Strong] {
            assert_eq!(policy.setting("MONZA", 0.1).unwrap(), 0.1);
            assert_eq!(
                policy.setting("SAO_PAULO", 0.45),
                policy.setting("saopaulo", 0.45)
            );
            assert!(policy.setting("?", 0.4).is_err());
            assert!(policy.setting("MONZA", f64::NAN).is_err());
            assert_eq!(policy.setting("BUDAPEST", 0.96).unwrap(), 1.);
        }
        assert_eq!(
            WingPolicy::Moderate.setting("BUDAPEST", 0.45).unwrap(),
            0.65
        );
        assert_eq!(WingPolicy::Strong.setting("BUDAPEST", 0.45).unwrap(), 0.8);
    }
}
