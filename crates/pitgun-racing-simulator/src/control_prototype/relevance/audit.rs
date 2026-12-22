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
        let trial = case["choice"].as_str();
        let mut observed = None;
        if trial.is_some() {
            template["advance_next_stop"] = json!(AdvanceNextStopVersion::V1);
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
                    let action = if let Some(choice) =
                        trial.filter(|_| case["at"] == o.completed_laps)
                    {
                        assert!(
                            observed.is_none() && o.trigger.is_some() && o.planned_review.is_none()
                        );
                        let target = o.remaining_planned_pit_laps[0];
                        let tire = o.strategy.as_ref().unwrap().remaining_stints[1]
                            .tire_id
                            .clone();
                        observed =
                            Some(json!({"digest":o.digest().unwrap(),"lap":o.completed_laps,
                            "stop":target,"tire":tire,"plan":o.remaining_planned_pit_laps}));
                        match choice {
                            "keep" => Action::KeepPlan,
                            "replace" => Action::PitNextLap { tire_id: tire },
                            "advance" => Action::AdvanceNextStop {
                                planned_pit_lap: target,
                            },
                            _ => panic!("unknown trial arm"),
                        }
                    } else {
                        Action::KeepPlan
                    };
                    session
                        .propose(
                            Proposal::for_observation(
                                &o,
                                format!("decision-{}", o.completed_laps),
                                ProposalSource::Manual,
                                action,
                            )
                            .unwrap(),
                        )
                        .unwrap();
                }
                ControlStep::Batch(batch) => {
                    for record in batch.records() {
                        if let IncrementalExecutionStreamEventV1::Complete(output) = record.event()
                        {
                            let digest = canonical_json_digest(output).unwrap();
                            if let Some(choice) = trial {
                                let before = observed.as_ref().expect("early window not reached");
                                let at = before["lap"].as_u64().unwrap() as usize;
                                let player = output
                                    .standings
                                    .iter()
                                    .find(|s| s.competitor_id == "player")
                                    .unwrap();
                                assert_eq!(output.standings.len(), 10);
                                assert_eq!(player.laps_completed, laps);
                                let prefix = canonical_json_digest(
                                    &output.player_lap_times_ms[..at].to_vec(),
                                )
                                .unwrap();
                                let rivals = output
                                    .standings
                                    .iter()
                                    .filter(|s| s.competitor_id != "player")
                                    .map(|s| (&s.competitor_id, s.total_time_ms))
                                    .collect::<std::collections::BTreeMap<_, _>>();
                                println!(
                                    "TRIAL {}",
                                    json!({"name":name,"choice":choice,"observation":before,
                                    "request":canonical_json_digest(&case["request"]).unwrap(),"run":session.run_digest,
                                    "prefix":prefix,"rivals":canonical_json_digest(&rivals).unwrap(),
                                    "stops":output.player_pit_laps,"time_ms":player.total_time_ms,
                                    "position":player.position,"laps":player.laps_completed,"status":player.status,
                                    "outcome":digest,"decisions":decisions})
                                );
                            }
                            break 'race digest;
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

/// Reproduce only the first actionable crossing. Never read a final race result.
#[test]
#[ignore = "explicit offline Monza strategy brief, see experiments/strategy_windows_v1"]
fn monza_brief() {
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(env::var("PITGUN_STRATEGY_CASES").unwrap()).unwrap())
            .unwrap();
    let case = cases
        .iter()
        .find(|c| c["name"] == "MONZA-3-later6")
        .unwrap();
    let catalog = RacingCatalogSnapshot::from_release_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../catalogs/racing/v1.10.7"
    ))
    .unwrap();
    let request = crate::parse_run_race_request(&case["request"].to_string()).unwrap();
    let request = qualified_career::prepare_request(request, &catalog).unwrap();
    let mut template = service_control::policy_template();
    template["physics"] = json!(CareerControlPhysics::QualifiedCareerV1);
    template["execution_id"] = json!("019b0000-0000-7000-8000-000000000001");
    template["runtime_digest"] = json!(Digest::from_bytes(b"local strategy brief probe"));
    template["allowed_tire_ids"] = json!(["soft", "medium", "hard"]);
    template["event_policy"]["schema_version"] = json!(RivalPitPolicyVersion::V2);
    template["event_policy"]["planned_stop_within_laps"] = json!(6);
    template["advance_next_stop"] = json!(AdvanceNextStopVersion::V1);
    template["controller_context"] = json!(ControllerContextPolicy {
        schema_version: ControllerContextPolicyVersion::V1,
        history_laps: 5,
    });
    let execution = template["execution_id"].as_str().unwrap().parse().unwrap();
    let mut session = LocalControlledRacingSession::start(
        request,
        &catalog,
        service_control::empty_timeline(),
        serde_json::from_value(template).unwrap(),
    )
    .unwrap();
    let o = crate::control_prototype::tests::observe(&mut session);
    assert_eq!(o.completed_laps, 18);
    let brief = session
        .pending_strategy_observation(execution)
        .unwrap()
        .unwrap();
    let payload = json!(brief.payload());
    assert_eq!(payload["reasons"], json!(["rival_stop_episode"]));
    let durations: Vec<_> = payload["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["next_set"]["laps"].as_u64().unwrap())
        .collect();
    assert_eq!(durations, [17, 21, 34, 34, 34]);
    println!("BRIEF {}", json!(brief));
}
