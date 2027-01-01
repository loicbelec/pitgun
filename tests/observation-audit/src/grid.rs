use pitgun_contract::{Digest, SimulationObservationV1};
use serde::{Deserialize, Serialize};

// Only the grid adapter needs this experimental IEEE 14 payload.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    gross_kw: u32,
    pub applied_kw: i32,
    pub stored_wh_x27: u32,
    pub line_kw: i32,
    i1_ma: u32,
    i2_ma: u32,
}

#[derive(Deserialize)]
struct Recorded {
    observation: SimulationObservationV1<Grid>,
    observation_digest: Digest,
}

pub fn grid_observations() -> Vec<SimulationObservationV1<Grid>> {
    let records: Vec<Recorded> = serde_json::from_str(include_str!(
        "../../fixtures/simulation-observation/ieee14-burst.json"
    ))
    .unwrap();
    records
        .into_iter()
        .map(|r| {
            assert_eq!(r.observation.digest().unwrap(), r.observation_digest);
            r.observation
        })
        .collect()
}
