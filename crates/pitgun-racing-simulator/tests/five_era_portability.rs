//! Independent native CI anchor for the same frozen vectors executed in WASM.
//! Technical reproducibility only; not an additional physical calibration holdout.
use pitgun_racing_simulator::{
    RacingCatalogSnapshot,
    qualification_diagnostics::{QualificationCar, diagnose},
    qualified_career,
};
use serde_json::Value;
#[test]
fn frozen_full_gp_and_hybrid_mode_results_match_the_wasm_reference_exactly() {
    let matrix: Value = serde_json::from_str(include_str!(
        "../../../experiments/five_era_release_v1/portable-matrix-v1.json"
    ))
    .unwrap();
    let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
    for (id, expected) in [
        (
            "4/SAKHIR/nominal/pedro_gaseoso",
            "sha256:39764b33ce9c5856221b869744762c43fb712805723c83062a239cc8022615e1",
        ),
        (
            "5/MONZA/short-conserve",
            "sha256:111ba24c6e661dbe253c7c5da80ee36a3f3b5d790281264fa7a282644746364b",
        ),
        (
            "5/MONZA/short-balanced",
            "sha256:1c6723a26c0336019e479cc7cf80d9b1f0d1497c54318dfccc978834268d3800",
        ),
        (
            "5/MONZA/short-attack",
            "sha256:33cb0c4e94bb7d60c95be74cde564911d9a8407d3a6b3a0783b15d862db4dbdc",
        ),
    ] {
        let case = matrix
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        let request = qualified_career::prepare_request(
            serde_json::from_value(case["request"].clone()).unwrap(),
            &catalog,
        )
        .unwrap();
        let car = qualified_career::resolve_cars(&request, &catalog)
            .unwrap()
            .remove(case["actor"].as_str().unwrap())
            .unwrap();
        let record = diagnose(QualificationCar {
            input: car.input,
            hybrid: car.hybrid,
            trace_lap: None,
        })
        .unwrap();
        assert_eq!(record["outcome"]["ok"], true, "{id}");
        assert_eq!(record["outcome"]["result_digest"], expected, "{id}");
    }
}
