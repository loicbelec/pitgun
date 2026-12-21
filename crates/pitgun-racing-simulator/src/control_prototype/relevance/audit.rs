//! Offline shadow inputs. Compiled only into the simulator test harness.
//! Capture the exact facts pending at the production filter before each assessment.
use super::*;
use crate::{qualified_career, service_control};
use serde_json::{Value, json};
use std::{env, fs};

fn frame(session: &LocalControlledRacingSession) -> Option<Value> {
    if session.session.service_pending || session.pending.is_some() {
        return None;
    }
    let player = session.session.competitors.iter().find(|c| c.is_player)?;
    let lap = player.latest_lap.as_ref()?;
    if lap.lap_index >= session.session.laps {
        return None;
    }
    let o = session.completed_observation().unwrap();
    let through = crate::physical_time_us(lap.cumulative_time_s);
    let filter = &session.event_filter;
    let mut stops = vec![];
    for (id, n, t) in &filter.stops {
        if id == &o.player_id {
            continue;
        }
        let crossing = |who: &String| filter.crossings.get(&(who.clone(), *n)).copied();
        let gap = crossing(&o.player_id)
            .filter(|at| *at <= through)
            .zip(crossing(id).filter(|at| *at <= t.occurred_at_us))
            .map(|(a, b)| a.abs_diff(b));
        stops.push(json!({"id":id,"lap":n,"gap_us":gap,
            "age_us":through.checked_sub(t.occurred_at_us),"released":t.released_at_us<=through}));
    }
    // Evaluate the actual Rust predicate for the largest legal horizon, with
    // no history. Subsequent arbitration can only remove candidates.
    let mut probe = RivalPitFilter {
        crossings: filter.crossings.clone(),
        stops: filter.stops.clone(),
        ..Default::default()
    };
    let mut policy = session.config.event_policy.clone().unwrap();
    policy.schema_version = RivalPitPolicyVersion::V1;
    policy.planned_stop_within_laps = 8;
    let eligible = probe
        .review(&policy, &o, through)
        .unwrap()
        .map(|e| {
            e.evidence
                .into_iter()
                .map(|e| e.competitor_id)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(
        json!({"lap":o.completed_laps,"next":o.remaining_planned_pit_laps.first(),
        "can_pit":o.can_pit_next_lap,"pace_ms":o.last_lap_time_ms,
        "wear_bp":(o.tire_wear_fraction*10000.).round() as i64,
        "compound":o.strategy.unwrap().completed_lap_tire_id,"stops":stops,"eligible":eligible}),
    )
}

#[test]
#[ignore = "explicit offline full-GP sweep, see experiments/strategy_windows_v1"]
fn record() {
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(env::var("PITGUN_STRATEGY_CASES").unwrap()).unwrap())
            .unwrap();
    let catalog = RacingCatalogSnapshot::from_release_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../catalogs/racing/v1.10.7"
    ))
    .unwrap();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let request = crate::parse_run_race_request(&case["request"].to_string()).unwrap();
        let request = qualified_career::prepare_request(request, &catalog).unwrap();
        let laps = request.input.race.laps;
        let mut template = service_control::policy_template();
        template["physics"] = json!(CareerControlPhysics::QualifiedCareerV1);
        if let Ok(value) = env::var("PITGUN_EARLY_HORIZON") {
            template["event_policy"]["schema_version"] = json!(RivalPitPolicyVersion::V2);
            template["event_policy"]["planned_stop_within_laps"] =
                json!(value.parse::<u16>().unwrap());
        }
        template["execution_id"] = json!(name);
        template["runtime_digest"] =
            json!(Digest::from_bytes(b"local native strategy diagnostic only"));
        template["allowed_tire_ids"] = json!(["soft", "medium", "hard"]);
        let mut session = LocalControlledRacingSession::start(
            request,
            &catalog,
            service_control::empty_timeline(),
            serde_json::from_value(template).unwrap(),
        )
        .unwrap();
        let mut frames = vec![];
        let mut decisions = vec![];
        let outcome = 'race: loop {
            if let Some(row) = frame(&session) {
                assert_eq!(row["lap"], frames.len() + 1);
                frames.push(row);
            }
            match session.advance().unwrap() {
                ControlStep::AwaitingDecision(o) => {
                    decisions.push(json!({"lap":o.completed_laps,"planned":o.planned_review.is_some(),"rival":o.trigger.is_some()}));
                    session
                        .propose(
                            Proposal::for_observation(
                                &o,
                                format!("keep-{}", o.completed_laps),
                                ProposalSource::Manual,
                                Action::KeepPlan,
                            )
                            .unwrap(),
                        )
                        .unwrap();
                }
                ControlStep::Batch(batch) => {
                    for record in batch.records() {
                        if let IncrementalExecutionStreamEventV1::Complete(output) = record.event()
                        {
                            break 'race canonical_json_digest(output).unwrap();
                        }
                    }
                }
            }
        };
        assert_eq!(frames.len(), usize::from(laps - 1));
        println!(
            "AUDIT {}",
            json!({"name":name,"request":canonical_json_digest(&case["request"]).unwrap(),"run":session.run_digest,
            "outcome":outcome,"policy":session.config.event_policy,"decisions":decisions,"frames":frames})
        );
    }
}
