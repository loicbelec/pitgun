//! Read draft resources through the same component parsers as a catalog.
//! No bundle, compatibility claim or engine admission is created by these tests.
use super::*;
use crate::{parse_chassis, parse_engine};
use std::path::Path;

fn component(directory: &str, category: &str, id: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(directory)
        .join(category)
        .join(format!("{id}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

const DRAFT: &str = "experiments/era5_hybrid_v1/candidate-parts";
const BASELINE: &str = "catalogs/racing/v1.10.7/simulation";

#[test]
fn carbon_changes_only_dry_mass() {
    let mut baseline = component(BASELINE, "chassis", "default");
    assert_eq!(baseline["mass_empty"], 800.);
    baseline["mass_empty"] = json!(CARBON_DRY_MASS_KG);
    let draft = component(DRAFT, "chassis", CARBON_ID);
    assert_eq!(draft, baseline);
    assert_eq!(
        parse_chassis(&draft).unwrap().mass_empty,
        CARBON_DRY_MASS_KG
    );
}

#[test]
fn catalog_samples_match_preview_for_every_engine_point() {
    let profile = V3CandidateExperimentProfile::default();
    let gain = profile
        .development_resolution
        .unwrap()
        .engine_torque_gain_at_cap;
    let cap = profile.tuning_response.development_points_cap;
    let reference = component(BASELINE, "engines", "v6t");
    for arch in [V10, V12] {
        let draft = component(DRAFT, "engines", arch.component());
        for key in ["thermal", "fuel_burn_kg_per_s"] {
            assert_eq!(draft[key], reference[key]);
        }
        let engine = parse_engine(&draft).unwrap();
        let spec = arch.spec();
        assert_eq!(engine.gear_ratios, spec.ratios);
        assert_eq!(engine.n_upshift, spec.upshift);
        assert_eq!(engine.n_downshift, spec.downshift);
        assert_eq!(engine.n_idle, 2500.);
        assert_eq!(engine.n_max, f64::from(spec.map.last().unwrap().0));
        assert_eq!(engine.n_rpm.len(), spec.map.len());
        assert_eq!(engine.trq.len(), spec.map.len());
        // Fit first, then apply the local calibration, as in preview::equip.
        // Baking scale into the samples would change the order of f64 operations.
        let mut reordered = 0;
        for (i, &(rpm, nm)) in spec.map.iter().enumerate() {
            assert_eq!(engine.n_rpm[i], f64::from(rpm));
            for points in 0..=20 {
                let development = 1. + gain * (f64::from(points) / cap).clamp(0., 1.);
                let expected = (f64::from(nm) / 1000.) * development * arch.scale();
                let actual = engine.trq[i] * development * arch.scale();
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{arch:?} {rpm} {points}"
                );
                if (engine.trq[i] * arch.scale() * development).to_bits() != expected.to_bits() {
                    reordered += 1;
                }
            }
        }
        eprintln!(
            "{arch:?} · {} comparisons · {reordered} differences if scaled first",
            spec.map.len() * 21
        );
    }
}
