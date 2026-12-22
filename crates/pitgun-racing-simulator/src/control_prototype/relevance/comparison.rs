//! Explicit ten-car decision study. Exports a frozen brief before computing
//! the continuation. All decisions outside the designated crossing keep plan.
use super::*;
use crate::{qualified_career, service_control};
use serde_json::{Value, json};

#[test]
#[ignore = "offline GP counterfactuals, see experiments/strategy_windows_v1"]
fn paired_races() {
    let cases: Vec<Value> = serde_json::from_slice(
        &std::fs::read(std::env::var("PITGUN_DECISION_INPUT").unwrap()).unwrap(),
    )
    .unwrap();
    let catalog = RacingCatalogSnapshot::from_release_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../catalogs/racing/v1.10.7"
    ))
    .unwrap();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let at: u16 = serde_json::from_value(case["at"].clone()).unwrap();
        let action: Action = serde_json::from_value(case["action"].clone()).unwrap();
        let execution = case["execution"].as_str().unwrap().parse().unwrap();
        let request = crate::parse_run_race_request(&case["request"].to_string()).unwrap();
        let request = qualified_career::prepare_request(request, &catalog).unwrap();
        let laps = request.input.race.laps;
        let mut cfg = service_control::policy_template();
        cfg["physics"] = json!(CareerControlPhysics::QualifiedCareerV1);
        cfg["execution_id"] = case["execution"].clone();
        cfg["runtime_digest"] = json!(Digest::from_bytes(b"local native paired decision probe v1"));
        cfg["allowed_tire_ids"] = json!(["soft", "medium", "hard"]);
        cfg["event_policy"]["schema_version"] = json!(RivalPitPolicyVersion::V2);
        cfg["event_policy"]["planned_stop_within_laps"] = json!(6);
        cfg["advance_next_stop"] = json!(AdvanceNextStopVersion::V1);
        cfg["controller_context"] = json!(ControllerContextPolicy {
            schema_version: ControllerContextPolicyVersion::V1,
            history_laps: 5,
        });
        cfg["consultation"] = json!(ConsultationPolicy {
            schema_version: ConsultationPolicyVersion::V1,
            cadence: ConsultationCadence::EveryLaps { interval: at },
        });
        let mut session = LocalControlledRacingSession::start(
            request,
            &catalog,
            service_control::empty_timeline(),
            serde_json::from_value(cfg).unwrap(),
        )
        .unwrap();
        let mut observed = None;
        'race: loop {
            match session.advance().unwrap() {
                ControlStep::AwaitingDecision(o) => {
                    let chosen = if o.completed_laps == at {
                        let view = session
                            .pending_strategy_observation(execution)
                            .unwrap()
                            .unwrap();
                        assert!(
                            view.payload()
                                .options
                                .iter()
                                .any(|opt| opt.action == action)
                        );
                        assert!(observed.replace(view.digest().unwrap()).is_none());
                        if action == Action::KeepPlan {
                            println!("BRIEF {}", json!({"name":name,"view":view}));
                        }
                        action.clone()
                    } else {
                        Action::KeepPlan
                    };
                    session
                        .propose(
                            Proposal::for_observation(
                                &o,
                                format!("trial-{}", o.completed_laps),
                                ProposalSource::ReferenceController,
                                chosen,
                            )
                            .unwrap(),
                        )
                        .unwrap();
                }
                ControlStep::Batch(batch) => {
                    for record in batch.records() {
                        if let IncrementalExecutionStreamEventV1::Complete(out) = record.event() {
                            let player = out
                                .standings
                                .iter()
                                .find(|s| s.competitor_id == "player")
                                .unwrap();
                            assert_eq!(player.laps_completed, laps);
                            let rivals = out
                                .standings
                                .iter()
                                .filter(|s| s.competitor_id != "player")
                                .map(|s| (&s.competitor_id, s.total_time_ms))
                                .collect::<std::collections::BTreeMap<_, _>>();
                            assert_eq!(rivals.len(), 9);
                            let prefix = &out.player_lap_times_ms[..usize::from(at)];
                            let measurement = json!({
                                "name": name,
                                "brief_digest": observed.unwrap(),
                                "prefix": canonical_json_digest(&prefix).unwrap(),
                                "rivals": canonical_json_digest(&rivals).unwrap(),
                                "outcome": canonical_json_digest(out).unwrap(),
                                "laps": laps,
                                "time_ms": player.total_time_ms,
                                "status": player.status,
                                "position": player.position,
                                "action": action,
                                "stops": out.player_pit_laps,
                            });
                            println!("RESULT {measurement}");
                            break 'race;
                        }
                    }
                }
            }
        }
    }
}
