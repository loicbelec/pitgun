use super::super::{
    CareerRuntime, RacingCatalogSnapshot, RunRaceRequest, prepare_for_runtime, prepare_request,
    start_with_runtime,
};
use super::*;
use std::collections::BTreeMap;

#[test]
fn circuit_groups_match_the_pinned_geometry() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../catalogs/racing/v1.10.7/simulation/circuits");
    let mut tracks = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_stem().unwrap() == "default" {
            continue;
        }
        let id = path
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_uppercase()
            .replace('_', "");
        let circuit: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let k = circuit["data"]["curvature_radpm"].as_array().unwrap();
        let tight = k
            .iter()
            .filter(|v| v.as_f64().unwrap().abs() > 0.005)
            .count();
        let expected = if 3 * tight < k.len() {
            1
        } else if 5 * tight < 2 * k.len() {
            2
        } else {
            3
        };
        assert_eq!(bends(&id), expected, "{id}");
        tracks.insert(id, expected);
    }
    let p: QualifiedCareerProfile = serde_json::from_slice(FIVE_ERA_BYTES).unwrap();
    assert!(p.contexts.iter().all(|c| tracks.contains_key(&c.circuit)));
}

#[test]
fn all_qualified_grids_keep_their_compounds_distance_and_number_of_stops() {
    let p: QualifiedCareerProfile = serde_json::from_slice(FIVE_ERA_BYTES).unwrap();
    let mut grids = 0;
    let mut peak = [0; 6];
    let mut fewest = [9; 6];
    for c in &p.contexts {
        let w = Window::new(&p, &c.circuit);
        let mut fields = BTreeMap::new();
        for case in &c.cases {
            let group = if c.allocation_projection.is_some() {
                0
            } else {
                case.budget
            };
            fields.entry(group).or_insert_with(Vec::new).push(case);
        }
        for (i, field) in fields.values().enumerate() {
            assert_eq!(field.len(), 9);
            for carbon in [false, true] {
                if carbon && c.era != 4 {
                    continue;
                }
                let mut visits = BTreeMap::new();
                let mut first = BTreeMap::new();
                for case in field {
                    let distance = case.strategy.stints.iter().map(|s| s.laps).sum::<u16>();
                    let original = if carbon {
                        rival_plan(&case.actor, distance)
                    } else {
                        None
                    };
                    let old = original.as_ref().unwrap_or(&case.strategy);
                    let mut new = old.clone();
                    w.adjust(&case.actor, &mut new).unwrap();
                    assert_eq!(new.stints.len(), old.stints.len());
                    assert!(new.stints.len() == 2 || new.stints.len() == 3);
                    let mut lap = 0;
                    for (i, s) in new.stints.iter().enumerate() {
                        assert_eq!(s.tire_id, old.stints[i].tire_id);
                        assert!(s.laps >= distance / 6);
                        lap += s.laps;
                        if i == 0 {
                            first.insert(case.actor.as_str(), lap);
                        }
                        if i < new.pit_laps.len() {
                            assert_eq!(lap, new.pit_laps[i]);
                            *visits.entry(lap).or_insert(0) += 1;
                        }
                    }
                    assert_eq!(lap, distance);
                }
                grids += 1;
                let era = c.era as usize;
                peak[era] = peak[era].max(*visits.values().max().unwrap());
                fewest[era] = fewest[era].min(
                    first
                        .values()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len(),
                );
                if c.circuit == "MONZA" && i == 0 {
                    println!("Era {} Monza carbon={carbon} {first:?}", c.era);
                }
            }
        }
    }
    println!("{grids} grids, peak same lap {peak:?}, min distinct first stops {fewest:?}");
    assert_eq!(grids, 450);
    assert!(peak[1..].iter().all(|&n| n <= 3));
    assert!(fewest[1..].iter().all(|&n| n >= 5));
}

#[test]
fn only_unsigned_full_races_change_and_replay_checks_every_stop() {
    let catalog = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
    let fixtures: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../experiments/opponent_physics_v2/results/career-fixtures-v1.json"
    )))
    .unwrap();
    let raw: RunRaceRequest =
        serde_json::from_value(fixtures["fixtures"][0]["preparedRequests"][0]["request"].clone())
            .unwrap();
    let client = CareerRuntime::client();
    let old = prepare_request(raw.clone(), &catalog).unwrap();
    let new = prepare_for_runtime(raw.clone(), &catalog, client).unwrap();
    let mut restored = new.clone();
    for (before, after) in old
        .input
        .race
        .competitors
        .iter()
        .zip(&mut restored.input.race.competitors)
    {
        if !before.is_player {
            after.stint_strategy = before.stint_strategy.clone();
        }
    }
    let input = |r: &RunRaceRequest| serde_json::to_value(&r.input).unwrap();
    assert_eq!(input(&old), input(&restored));
    assert_eq!(
        input(&prepare_for_runtime(new.clone(), &catalog, client).unwrap()),
        input(&new)
    );
    assert!(start_with_runtime(new.clone(), &catalog, true, client).is_ok());
    assert!(start_with_runtime(old.clone(), &catalog, true, client).is_err());
    assert!(start_with_runtime(new, &catalog, true, CareerRuntime::Reference).is_err());
    let mut altered = raw.clone();
    altered
        .input
        .race
        .competitors
        .iter_mut()
        .find(|c| c.is_player)
        .unwrap()
        .stint_strategy = None;
    altered.input.pit_strategy = None;
    let other = prepare_for_runtime(altered.clone(), &catalog, client).unwrap();
    let reference = prepare_for_runtime(raw, &catalog, client).unwrap();
    assert_eq!(
        &other.input.race.competitors[1..],
        &reference.input.race.competitors[1..]
    );
    for laps in 1..=5 {
        altered.input.race.laps = laps;
        assert_eq!(
            input(&prepare_request(altered.clone(), &catalog).unwrap()),
            input(&prepare_for_runtime(altered.clone(), &catalog, client).unwrap())
        );
    }
}
