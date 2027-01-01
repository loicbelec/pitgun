use super::*;
use crate::{CompetitorStintStrategy, run_race_with_catalog_and_v3_fuel_contract_candidate};
use pitgun_contract::canonical_json_bytes;
use pitgun_racing_contract::RacingDriverInstructionTimelineVersion;

pub(super) fn request() -> RunRaceRequest {
    serde_json::from_str(include_str!("../../fixtures/control/monza-five-laps.json")).unwrap()
}

pub(super) fn timeline() -> RacingDriverInstructionTimelineV1 {
    RacingDriverInstructionTimelineV1 {
        schema_version: RacingDriverInstructionTimelineVersion::V1,
        events: vec![],
    }
}

pub(super) fn config() -> LocalControlConfig {
    LocalControlConfig {
        physics: None,
        planned_stop_reviews: None,
        strategy_observation: None,
        advance_next_stop: None,
        controller_context: None,
        consultation: None,
        execution_id: "local-control-fixture-1".into(),
        runtime_digest: Digest::from_bytes(b"test runtime, not a distributed attestation"),
        decision_laps: vec![1, 3, 4],
        service_windows: None,
        event_policy: None,
        allowed_tire_ids: vec!["hard".into(), "soft".into()],
    }
}

fn start() -> LocalControlledRacingSession {
    LocalControlledRacingSession::start(
        request(),
        &RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap(),
        timeline(),
        config(),
    )
    .unwrap()
}

#[test]
fn dense_lap_drains_all_pages_before_decision_and_counts_the_lap_once() {
    use pitgun_contract::MAX_INCREMENTAL_STREAM_BATCH_RECORDS as LIMIT;
    let mut baseline = start();
    let mut dense = start();
    baseline.enable_race_report().unwrap();
    dense.enable_race_report().unwrap();
    let driver = &mut dense.session.competitors[0];
    for time in 1..=2 * LIMIT {
        driver.pending_events.push_back((
            time as u64,
            crate::RacingSessionEventV1::DriverInstructionApplied {
                competitor_id: driver.competitor_id.clone(),
                lap: 1,
                timing: None,
            },
        ));
    }
    let mut pages = Vec::new();
    let mut next = dense.session.next_sequence;
    let mut times = Vec::new();
    loop {
        match dense.advance().unwrap() {
            ControlStep::Batch(page) => {
                pages.push(page.records().len());
                for r in page.records() {
                    assert_eq!(r.sequence(), next);
                    assert_eq!(r.logical_tick(), 1);
                    next += 1;
                    if let IncrementalExecutionStreamEventV1::Progress(
                        crate::RacingSessionProgressV1::Event(
                            crate::RacingSessionEventV1::DriverInstructionApplied {
                                timing: Some(timing),
                                ..
                            },
                        ),
                    ) = r.event()
                    {
                        times.push(timing.occurred_at_us);
                    }
                }
            }
            ControlStep::AwaitingDecision(o) => {
                assert_eq!(*o, observe(&mut baseline));
                break;
            }
        }
    }
    assert_eq!(pages.len(), 3);
    assert_eq!(&pages[..2], &[LIMIT, LIMIT]);
    assert!((1..LIMIT).contains(&pages[2]));
    assert_eq!(times, (1..=2 * LIMIT as u64).collect::<Vec<_>>());
    assert_eq!(
        canonical_json_bytes(&finish(&mut dense, false)).unwrap(),
        canonical_json_bytes(&finish(&mut baseline, false)).unwrap()
    );
    let report = dense.final_race_report(5).unwrap().unwrap();
    assert_eq!(report, baseline.final_race_report(5).unwrap().unwrap());
}

#[test]
fn strategy_details_are_opt_in_and_legacy_observation_bytes_stay_unchanged() {
    let old = observe(&mut start());
    assert!(
        !serde_json::to_value(old)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("strategy")
    );
    let cfg = serde_json::to_value(config()).unwrap();
    assert!(
        !cfg.as_object()
            .unwrap()
            .contains_key("strategy_observation")
    );
    assert!(cfg.get("advance_next_stop").is_none());
    let mut future = cfg.clone();
    future["advance_next_stop"] = serde_json::json!("pitgun.racing-advance-next-stop/v2");
    assert!(serde_json::from_value::<LocalControlConfig>(future).is_err());
    let mut unknown = cfg;
    unknown["strategy_observation"] = serde_json::json!({"schema_version":"unknown"});
    assert!(serde_json::from_value::<LocalControlConfig>(unknown).is_err());
}

#[test]
fn own_strategy_details_distinguish_completed_next_and_post_stop_compounds() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut cfg = config();
    cfg.strategy_observation = Some(StrategyObservationPolicy {
        schema_version: StrategyObservationVersion::V1,
    });
    let mut session =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone()).unwrap();
    let first = observe(&mut session);
    let details = first.strategy.as_ref().unwrap();
    assert_eq!(first.completed_laps, 1);
    assert_eq!(details.completed_lap_tire_id, "soft");
    assert_eq!(first.next_lap_tire_id, "soft");
    assert_eq!(
        serde_json::to_value(&details.remaining_stints).unwrap(),
        serde_json::json!([
            {"from_lap":2,"through_lap":3,"tire_id":"soft"},
            {"from_lap":4,"through_lap":5,"tire_id":"medium"}
        ])
    );
    session
        .propose(reference_proposal(&first, 1, "hard").unwrap())
        .unwrap();
    let second = observe(&mut session);
    let details = second.strategy.as_ref().unwrap();
    assert_eq!(second.completed_laps, 3);
    assert_eq!(details.completed_lap_tire_id, "hard");
    assert_eq!(
        serde_json::to_value(&details.remaining_stints).unwrap(),
        serde_json::json!([
            {"from_lap":4,"through_lap":5,"tire_id":"hard"}
        ])
    );
    // An accepted change never rewrites the frozen original observation.
    assert_eq!(
        first.strategy.as_ref().unwrap().remaining_stints[1].tire_id,
        "medium"
    );
    let actual = finish(&mut session, false);
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(
            &replay(request(), &snapshot, timeline(), cfg, &applied(&session)).unwrap()
        )
        .unwrap()
    );
}

#[test]
fn richer_observations_do_not_change_keep_plan_physics() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut old = start();
    let expected = finish(&mut old, false);
    let mut cfg = config();
    cfg.strategy_observation = Some(StrategyObservationPolicy {
        schema_version: StrategyObservationVersion::V1,
    });
    let mut richer =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg).unwrap();
    assert_eq!(
        canonical_json_bytes(&finish(&mut richer, false)).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
}

pub(super) fn observe(session: &mut LocalControlledRacingSession) -> PlayerObservation {
    loop {
        match session.advance().unwrap() {
            ControlStep::AwaitingDecision(observation) => return *observation,
            ControlStep::Batch(batch) => assert!(batch.records().iter().all(|record| !matches!(
                record.event(),
                IncrementalExecutionStreamEventV1::Complete(_)
            ))),
        }
    }
}

pub(super) fn finish(session: &mut LocalControlledRacingSession, pit: bool) -> RaceOutput {
    loop {
        match session.advance().unwrap() {
            ControlStep::AwaitingDecision(observation) => {
                let proposal =
                    reference_proposal(&observation, if pit { 1 } else { 0 }, "hard").unwrap();
                session.propose(proposal).unwrap();
            }
            ControlStep::Batch(batch) => {
                for record in batch.records() {
                    if let IncrementalExecutionStreamEventV1::Complete(output) = record.event() {
                        return output.clone();
                    }
                }
            }
        }
    }
}

pub(super) fn applied(session: &LocalControlledRacingSession) -> Vec<AppliedDecision> {
    session
        .journal()
        .iter()
        .filter_map(|entry| match entry {
            JournalEntry::Applied(decision) => Some(decision.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn keep_preserves_the_existing_canonical_output() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let expected =
        run_race_with_catalog_and_v3_fuel_contract_candidate(request(), &snapshot, timeline())
            .unwrap();
    let mut session = start();
    let actual = finish(&mut session, false);
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
    assert_eq!(applied(&session).len(), 3);
}

#[test]
fn career_thermal_keep_and_pit_use_the_ordinary_workload_and_replay_exactly() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let thermal = snapshot.power_unit_thermal_profile().unwrap();
    let mut cfg = config();
    cfg.physics = Some(CareerControlPhysics::PowerUnitThermalV1);
    cfg.service_windows = Some(ServiceWindowPolicy {
        schema_version: ServiceWindowVersion::V1,
        closing_margin_us: 5_000_000,
    });
    let mut classic = request();
    classic.input.vehicle_id = Some("classic_v8_1960".into());
    classic.input.era = 1;
    classic.era = Some(1);
    let expected_classic = crate::run_race_with_catalog_and_v3_power_unit_thermal_profile(
        classic.clone(),
        &snapshot,
        thermal,
    )
    .unwrap();
    let mut classic_session =
        LocalControlledRacingSession::start(classic, &snapshot, timeline(), cfg.clone()).unwrap();
    assert_eq!(
        canonical_json_bytes(&finish(&mut classic_session, false)).unwrap(),
        canonical_json_bytes(&expected_classic).unwrap()
    );
    let expected = crate::run_race_with_catalog_and_v3_power_unit_thermal_profile(
        request(),
        &snapshot,
        thermal,
    )
    .unwrap();
    let mut keep =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone()).unwrap();
    let actual = finish(&mut keep, false);
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );

    let mut changed =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone()).unwrap();
    let boundary = observe(&mut changed);
    let mut proposal = reference_proposal(&boundary, 1, "hard").unwrap();
    proposal.decision_at_us = Some(boundary.window.as_ref().unwrap().opened_at_us);
    changed.propose(proposal).unwrap();
    let output = finish(&mut changed, false);
    assert_ne!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&actual).unwrap()
    );
    let reproduced = replay(request(), &snapshot, timeline(), cfg, &applied(&changed)).unwrap();
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&reproduced).unwrap()
    );
    assert_eq!(output.player_pit_laps, vec![2]);
}

#[test]
fn open_boundary_never_computes_a_future_lap_or_repeats_the_observation_log() {
    let mut session = start();
    let observation = observe(&mut session);
    let prefix = canonical_json_bytes(&session.session.competitors[0].latest_lap).unwrap();
    let entries = session.journal().len();
    for _ in 0..25 {
        assert_eq!(observe(&mut session), observation);
        assert_eq!(session.journal().len(), entries);
        assert_eq!(
            canonical_json_bytes(&session.session.competitors[0].latest_lap).unwrap(),
            prefix
        );
    }
    let visible = serde_json::to_string(&observation).unwrap();
    assert!(!visible.contains("competitors"));
    assert_eq!(observation.completed_laps, 1);
}

#[test]
fn pit_changes_real_service_and_tire_state_without_rewriting_the_prefix_and_replays_exactly() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut session = start();
    let observation = observe(&mut session);
    let prefix = canonical_json_bytes(&session.session.competitors[0].latest_lap).unwrap();
    let proposal = reference_proposal(&observation, 1, "hard").unwrap();
    let receipt = session.propose(proposal).unwrap();
    assert_eq!(receipt.pit_after_lap, Some(2));
    assert_eq!(
        canonical_json_bytes(&session.session.competitors[0].latest_lap).unwrap(),
        prefix
    );
    assert!(matches!(session.advance().unwrap(), ControlStep::Batch(_)));
    let player = &session.session.competitors[0];
    let service = player.latest_lap.as_ref().unwrap();
    assert_eq!(service.lap_index, 2);
    assert!(service.pit_stop_completed);
    assert_eq!(service.state_after_lap.tire_wear, 0.0);
    assert_eq!(service.end_speed_mps, None);
    assert_eq!(player.stint_plan.pit_laps, [2]);
    assert_eq!(
        player.stint_plan.tire_by_lap,
        ["soft", "soft", "hard", "hard", "hard"]
    );
    let output = finish(&mut session, false);
    let mut unchanged = start();
    let unchanged_output = finish(&mut unchanged, false);
    assert_ne!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&unchanged_output).unwrap()
    );
    // A predeclared equivalent plan must have exactly the same physical result.
    let mut fixed = request();
    fixed.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value::<CompetitorStintStrategy>(
            serde_json::json!({"stints": [{"tire_id": "soft", "laps": 2},
            {"tire_id": "hard", "laps": 3}], "pit_laps": [2]}),
        )
        .unwrap(),
    );
    let expected =
        run_race_with_catalog_and_v3_fuel_contract_candidate(fixed, &snapshot, timeline()).unwrap();
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
    let log = applied(&session);
    let replayed = replay(request(), &snapshot, timeline(), config(), &log).unwrap();
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&replayed).unwrap()
    );
}

#[test]
fn duplicate_receipt_is_stable_and_a_conflicting_retry_cannot_change_the_action() {
    let mut session = start();
    let observation = observe(&mut session);
    let proposal = reference_proposal(&observation, 1, "hard").unwrap();
    let receipt = session.propose(proposal.clone()).unwrap();
    assert_eq!(session.propose(proposal.clone()).unwrap(), receipt);
    session.advance().unwrap();
    assert_eq!(session.propose(proposal.clone()).unwrap(), receipt);
    let mut conflicting = proposal;
    conflicting.action = Action::KeepPlan;
    assert!(
        session
            .propose(conflicting)
            .unwrap_err()
            .contains("conflict")
    );
    assert_eq!(applied(&session), vec![receipt]);
    assert_eq!(session.session.competitors[0].stint_plan.pit_laps, [2]);
}

#[test]
fn bad_bindings_and_undelegated_tires_leave_the_same_boundary_open() {
    let mut session = start();
    let observation = observe(&mut session);
    let good = reference_proposal(&observation, 1, "hard").unwrap();
    let mut invalid = vec![];
    let mut p = good.clone();
    p.run_digest = Digest::from_bytes(b"other run");
    invalid.push(p);
    let mut p = good.clone();
    p.decision_sequence += 1;
    invalid.push(p);
    let mut p = good.clone();
    p.completed_laps = 0;
    invalid.push(p);
    let mut p = good.clone();
    p.observation_digest = Digest::from_bytes(b"other observation");
    invalid.push(p);
    let mut p = good.clone();
    p.idempotency_key.clear();
    invalid.push(p);
    let mut p = good.clone();
    p.action = Action::PitNextLap {
        tire_id: "medium".into(),
    };
    invalid.push(p);
    let mut p = good.clone();
    p.source = ProposalSource::Fallback {
        reason: FallbackReason::Timeout,
    };
    invalid.push(p);
    for proposal in invalid {
        assert!(session.propose(proposal).is_err());
        assert_eq!(observe(&mut session), observation);
    }
    assert_eq!(
        session
            .journal()
            .iter()
            .filter(|entry| matches!(entry, JournalEntry::Rejected { .. }))
            .count(),
        7
    );
    assert!(applied(&session).is_empty());
    session.propose(good).unwrap();
}

#[test]
fn unexposed_closed_and_last_lap_boundaries_reject_new_actions() {
    let mut session = start();
    let observation = observe(&mut session);
    let good = reference_proposal(&observation, 0, "hard").unwrap();
    let mut unopened = start();
    assert!(unopened.propose(good.clone()).is_err());
    session.propose(good.clone()).unwrap();
    let mut late = good;
    late.idempotency_key = "late".into();
    assert!(session.propose(late.clone()).is_err());
    let third = observe(&mut session);
    assert_eq!(third.completed_laps, 3);
    assert!(session.propose(late).is_err());
    session
        .propose(reference_proposal(&third, 0, "hard").unwrap())
        .unwrap();
    let last = observe(&mut session);
    assert_eq!(last.completed_laps, 4);
    assert!(!last.can_pit_next_lap);
    assert!(
        session
            .propose(reference_proposal(&last, 4, "hard").unwrap())
            .is_err()
    );
    let fallback = Proposal::for_observation(
        &last,
        "fallback".into(),
        ProposalSource::Fallback {
            reason: FallbackReason::Timeout,
        },
        Action::KeepPlan,
    )
    .unwrap();
    session.propose(fallback).unwrap();
    finish(&mut session, false);
    assert!(session.advance().is_err());
}

#[test]
fn repeated_waits_and_transport_roundtrips_preserve_the_entire_stream_and_journal() {
    let run = |extra_pulls: usize| {
        let mut session = start();
        let mut batches = vec![];
        loop {
            match session.advance().unwrap() {
                ControlStep::AwaitingDecision(observation) => {
                    for _ in 0..extra_pulls {
                        assert_eq!(observe(&mut session), *observation);
                    }
                    let proposal = reference_proposal(&observation, 1, "hard").unwrap();
                    let proposal =
                        serde_json::from_slice(&serde_json::to_vec(&proposal).unwrap()).unwrap();
                    session.propose(proposal).unwrap();
                }
                ControlStep::Batch(batch) => {
                    let done = batch.records().iter().any(|record| {
                        matches!(
                            record.event(),
                            IncrementalExecutionStreamEventV1::Complete(_)
                        )
                    });
                    batches.push(batch);
                    if done {
                        break;
                    }
                }
            }
        }
        (
            canonical_json_bytes(&batches).unwrap(),
            canonical_json_bytes(&session.journal()).unwrap(),
        )
    };
    assert_eq!(run(0), run(11));
}

#[test]
fn replay_rejects_missing_extra_reordered_and_tampered_decisions_or_inputs() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut session = start();
    finish(&mut session, true);
    let log = applied(&session);
    assert!(replay(request(), &snapshot, timeline(), config(), &log[..2]).is_err());
    let mut extra = log.clone();
    extra.push(log[0].clone());
    assert!(replay(request(), &snapshot, timeline(), config(), &extra).is_err());
    // An outer service record cannot be rebound to another observation,
    // even when the inner proposal and the applied receipt are both valid.
    let rebound = log
        .iter()
        .map(|r| (Digest::from_bytes(b"another observation"), r));
    assert!(
        replay_history(start(), rebound)
            .unwrap_err()
            .contains("open window")
    );
    let mut duplicate = log.clone();
    duplicate.insert(1, log[0].clone());
    assert!(replay(request(), &snapshot, timeline(), config(), &duplicate).is_err());
    let mut swapped = log.clone();
    swapped.swap(0, 1);
    assert!(replay(request(), &snapshot, timeline(), config(), &swapped).is_err());
    let mut changed = log.clone();
    changed[0].pit_after_lap = Some(3);
    assert!(replay(request(), &snapshot, timeline(), config(), &changed).is_err());
    let mut other_input = request();
    other_input.seed += 1;
    assert!(replay(other_input, &snapshot, timeline(), config(), &log).is_err());
    let mut other_runtime = config();
    other_runtime.runtime_digest = Digest::from_bytes(b"other runtime");
    assert!(replay(request(), &snapshot, timeline(), other_runtime, &log).is_err());
}

#[test]
fn configuration_and_wire_actions_fail_closed() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    for decisions in [vec![0], vec![5], vec![2, 1], vec![1, 1]] {
        let mut bad = config();
        bad.decision_laps = decisions;
        assert!(
            LocalControlledRacingSession::start(request(), &snapshot, timeline(), bad).is_err()
        );
    }
    for tires in [vec!["unknown".into()], vec!["soft".into(), "soft".into()]] {
        let mut bad = config();
        bad.allowed_tire_ids = tires;
        assert!(
            LocalControlledRacingSession::start(request(), &snapshot, timeline(), bad).is_err()
        );
    }
    assert!(
        serde_json::from_str::<Action>(r#"{"kind":"pit_next_lap","tire_id":"hard","lap":1}"#)
            .is_err()
    );
    assert!(serde_json::from_str::<Action>(r#"{"kind":"change_aggression","value":1}"#).is_err());
    assert!(
        serde_json::from_str::<PrototypeVersion>(r#""pitgun.racing-control-prototype/v2""#)
            .is_err()
    );
}

#[test]
fn a_second_request_preserves_completed_service_and_replaces_only_the_remaining_stint() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut session = start();
    let first = observe(&mut session);
    session
        .propose(reference_proposal(&first, 1, "hard").unwrap())
        .unwrap();
    let third = observe(&mut session);
    let prefix = canonical_json_bytes(&session.session.competitors[0].latest_lap).unwrap();
    session
        .propose(reference_proposal(&third, 3, "soft").unwrap())
        .unwrap();
    assert_eq!(
        canonical_json_bytes(&session.session.competitors[0].latest_lap).unwrap(),
        prefix
    );
    assert_eq!(session.session.competitors[0].stint_plan.pit_laps, [2, 4]);
    let output = finish(&mut session, false);
    assert_eq!(output.player_pit_laps, [2, 4]);
    let mut fixed = request();
    fixed.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value(
            serde_json::json!({"stints": [{"tire_id": "soft", "laps": 2},
            {"tire_id": "hard", "laps": 2}, {"tire_id": "soft", "laps": 1}],
            "pit_laps": [2, 4]}),
        )
        .unwrap(),
    );
    let expected =
        run_race_with_catalog_and_v3_fuel_contract_candidate(fixed, &snapshot, timeline()).unwrap();
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
    let replayed = replay(
        request(),
        &snapshot,
        timeline(),
        config(),
        &applied(&session),
    )
    .unwrap();
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&replayed).unwrap()
    );
}

#[test]
fn ten_car_control_changes_only_the_delegated_players_physics() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut request = request();
    let player = request.input.race.competitors[0].clone();
    for i in 1..10 {
        let mut rival = player.clone();
        rival.id = format!("rival-{i}");
        rival.name = format!("Rival {i}");
        rival.is_player = false;
        request.input.race.competitors.push(rival);
    }
    let expected = run_race_with_catalog_and_v3_fuel_contract_candidate(
        request.clone(),
        &snapshot,
        timeline(),
    )
    .unwrap();
    let mut session =
        LocalControlledRacingSession::start(request.clone(), &snapshot, timeline(), config())
            .unwrap();
    let output = finish(&mut session, true);
    assert_eq!(output.standings.len(), 10);
    for before in expected
        .standings
        .iter()
        .filter(|row| row.competitor_id != "player")
    {
        let after = output
            .standings
            .iter()
            .find(|row| row.competitor_id == before.competitor_id)
            .unwrap();
        assert_eq!(
            (
                before.total_time_ms,
                before.best_lap_ms,
                before.laps_completed,
                &before.status
            ),
            (
                after.total_time_ms,
                after.best_lap_ms,
                after.laps_completed,
                &after.status
            )
        );
    }
    for entry in session.journal() {
        if let JournalEntry::Observation(observation) = entry {
            let visible = serde_json::to_string(observation).unwrap();
            assert!(!visible.contains("rival"));
        }
    }
    let replayed = replay(request, &snapshot, timeline(), config(), &applied(&session)).unwrap();
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&replayed).unwrap()
    );
}

#[test]
fn common_time_grid_covers_fast_slow_pit_and_finished_rivals_without_changing_results() {
    use crate::{RacingCompetitorProgressStatusV1, RacingSessionProgressV1};
    let mut request = request();
    let player = request.input.race.competitors[0].clone();
    let mut fast = player.clone();
    fast.id = "fast".into();
    fast.is_player = false;
    fast.tuning.engine_points = 55.0;
    fast.tuning.cooling_points = 5.0;
    fast.tuning.aero_points = 20.0;
    fast.tuning.chassis_points = 20.0;
    let mut slow = player.clone();
    slow.id = "slow".into();
    slow.is_player = false;
    slow.tuning.engine_points = 5.0;
    slow.tuning.cooling_points = 55.0;
    slow.tuning.aero_points = 20.0;
    slow.tuning.chassis_points = 20.0;
    request.input.race.competitors = vec![player, fast, slow];
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let expected = run_race_with_catalog_and_v3_fuel_contract_candidate(
        request.clone(),
        &snapshot,
        timeline(),
    )
    .unwrap();
    let mut session =
        LocalControlledRacingSession::start(request, &snapshot, timeline(), config()).unwrap();
    let mut previous = BTreeMap::<String, [f64; 2]>::new();
    let mut saw_lookahead = false;
    let mut saw_finished_rival = false;
    let mut saw_service = false;
    let output = loop {
        match session.advance().unwrap() {
            ControlStep::AwaitingDecision(observation) => {
                let player = session
                    .session
                    .competitors
                    .iter()
                    .find(|c| c.is_player)
                    .unwrap();
                assert!(player.prefetched_laps.is_empty());
                assert_eq!(
                    player.latest_lap.as_ref().unwrap().lap_index,
                    observation.completed_laps
                );
                session
                    .propose(reference_proposal(&observation, 0, "hard").unwrap())
                    .unwrap();
            }
            ControlStep::Batch(batch) => {
                let mut result = None;
                for record in batch.records() {
                    match record.event() {
                        IncrementalExecutionStreamEventV1::Complete(output) => {
                            result = Some(output.clone())
                        }
                        IncrementalExecutionStreamEventV1::Progress(
                            RacingSessionProgressV1::Grid { competitors, .. },
                        ) => {
                            let horizon = session
                                .session
                                .competitors
                                .iter()
                                .find(|c| c.is_player)
                                .unwrap()
                                .latest_lap
                                .as_ref()
                                .unwrap()
                                .cumulative_time_s;
                            for car in competitors {
                                assert!(car.trajectory.len() >= 2);
                                assert!(car.trajectory.iter().all(|p| p[0] <= horizon));
                                assert!(
                                    car.trajectory
                                        .windows(2)
                                        .all(|w| w[0][0] <= w[1][0] && w[0][1] <= w[1][1])
                                );
                                let start = *car.trajectory.first().unwrap();
                                assert_eq!(
                                    start,
                                    previous
                                        .get(&car.competitor_id)
                                        .copied()
                                        .unwrap_or([0.0, 0.0])
                                );
                                let end = *car.trajectory.last().unwrap();
                                assert_eq!(end[1], car.distance_m);
                                if car.status == RacingCompetitorProgressStatusV1::Running {
                                    assert_eq!(end[0], horizon);
                                } else if car.competitor_id != "player" {
                                    saw_finished_rival = true;
                                }
                                saw_service |= car
                                    .trajectory
                                    .windows(2)
                                    .any(|w| w[1][0] - w[0][0] > 10.0 && w[1][1] == w[0][1]);
                                previous.insert(car.competitor_id.clone(), end);
                            }
                            saw_lookahead |= session
                                .session
                                .competitors
                                .iter()
                                .any(|c| !c.prefetched_laps.is_empty());
                            assert!(session.session.competitors.iter().all(|c| c.is_player
                                || c.prefetched_laps.iter().all(|p| p.solution.t.is_empty())));
                        }
                        _ => {}
                    }
                }
                if let Some(result) = result {
                    break result;
                }
            }
        }
    };
    assert!(saw_lookahead, "fixture must require rival look-ahead");
    assert!(
        saw_finished_rival,
        "a faster rival must finish before the player"
    );
    assert!(
        saw_service,
        "native pit time must remain stationary in the solved path"
    );
    assert_eq!(
        canonical_json_bytes(&output).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
}

#[test]
fn common_time_prefix_keeps_the_unemitted_bracket_and_stationary_service() {
    let mut path = vec![[0.0, 0.0], [10.0, 100.0], [30.0, 100.0], [40.0, 200.0]];
    assert_eq!(
        crate::take_playback_prefix(&mut path, 20.0),
        vec![[0.0, 0.0], [10.0, 100.0], [20.0, 100.0]]
    );
    assert_eq!(
        crate::take_playback_prefix(&mut path, 35.0),
        vec![[20.0, 100.0], [30.0, 100.0], [35.0, 150.0]]
    );
    assert_eq!(
        crate::take_playback_prefix(&mut path, 50.0),
        vec![[35.0, 150.0], [40.0, 200.0]]
    );
    assert_eq!(
        crate::take_playback_prefix(&mut path, 60.0),
        vec![[40.0, 200.0], [40.0, 200.0]]
    );
}

#[test]
fn physical_events_release_only_observed_rival_facts_and_separate_crossing_from_service() {
    use crate::{RacingSessionEventV1, RacingSessionProgressV1};
    let mut request = request();
    let base = request.input.race.competitors[0].clone();
    for (id, engine, cooling) in [("fast", 55.0, 5.0), ("slow", 5.0, 55.0)] {
        let mut rival = base.clone();
        rival.id = id.into();
        rival.is_player = false;
        rival.tuning.engine_points = engine;
        rival.tuning.cooling_points = cooling;
        rival.tuning.aero_points = 20.0;
        rival.tuning.chassis_points = 20.0;
        request.input.race.competitors.push(rival);
    }
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let event_timeline: RacingDriverInstructionTimelineV1 = serde_json::from_value(serde_json::json!({
        "schema_version":"pitgun.racing-driver-instruction-timeline/v1",
        "events":[{"sequence":0,"competitor_id":"fast","effective_at":{"lap_index":1,"segment_index":0},"mode":"attack"}]
    })).unwrap();
    let mut baseline = start_incremental_race_with_catalog_and_v3_fuel_contract_candidate(
        request.clone(),
        &snapshot,
        event_timeline.clone(),
    )
    .unwrap();
    let mut expected = BTreeMap::new();
    for _ in 0..5 {
        baseline.advance().unwrap();
        for car in &baseline.competitors {
            let lap = car.latest_lap.as_ref().unwrap();
            if car.competitor_id == "fast" && lap.lap_index == 1 {
                expected.insert(
                    (car.competitor_id.clone(), 2, "instruction"),
                    crate::physical_time_us(lap.cumulative_time_s),
                );
            }
            let service = if lap.pit_stop_completed {
                baseline.pit_loss_ms as f64 / 1000.0
            } else {
                0.0
            };
            expected.insert(
                (car.competitor_id.clone(), lap.lap_index, "lap"),
                crate::physical_time_us(lap.cumulative_time_s - service),
            );
            if lap.pit_stop_completed {
                expected.insert(
                    (car.competitor_id.clone(), lap.lap_index, "pit"),
                    crate::physical_time_us(lap.cumulative_time_s),
                );
            }
        }
    }
    let mut controlled =
        LocalControlledRacingSession::start(request, &snapshot, event_timeline, config()).unwrap();
    let mut seen = BTreeMap::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut saw_future_pending = false;
    let mut saw_prefetched_event = false;
    let mut last_time = 0;
    let mut last_phase = 0;
    loop {
        match controlled.advance().unwrap() {
            ControlStep::AwaitingDecision(o) => {
                controlled
                    .propose(reference_proposal(&o, 0, "hard").unwrap())
                    .unwrap();
            }
            ControlStep::Batch(batch) => {
                let mut completed = false;
                for record in batch.records() {
                    match record.event() {
                        IncrementalExecutionStreamEventV1::Complete(_) => completed = true,
                        IncrementalExecutionStreamEventV1::Progress(
                            RacingSessionProgressV1::Event(event),
                        ) => {
                            let (id, lap, kind, timing) = match event {
                                RacingSessionEventV1::Physical { .. } => panic!(
                                    "default control fixture did not opt into physical events"
                                ),
                                RacingSessionEventV1::LapCompleted {
                                    competitor_id,
                                    lap,
                                    timing,
                                } => (competitor_id, *lap, "lap", timing),
                                RacingSessionEventV1::PitStopCompleted {
                                    competitor_id,
                                    lap,
                                    timing,
                                } => (competitor_id, *lap, "pit", timing),
                                RacingSessionEventV1::DriverInstructionApplied {
                                    competitor_id,
                                    lap,
                                    timing,
                                } => (competitor_id, *lap, "instruction", timing),
                            };
                            let timing = timing.as_ref().expect("native timing required");
                            let horizon = crate::physical_time_us(
                                controlled
                                    .session
                                    .competitors
                                    .iter()
                                    .find(|c| c.is_player)
                                    .unwrap()
                                    .latest_lap
                                    .as_ref()
                                    .unwrap()
                                    .cumulative_time_s,
                            );
                            assert_eq!(timing.released_at_us, horizon);
                            assert!(timing.occurred_at_us <= horizon);
                            assert!(timing.occurred_at_us >= last_time);
                            let phase = match kind {
                                "lap" => 0,
                                "pit" => 1,
                                _ => 2,
                            };
                            if timing.occurred_at_us == last_time {
                                assert!(phase >= last_phase);
                            }
                            last_phase = phase;
                            last_time = timing.occurred_at_us;
                            assert!(ids.insert(timing.event_id.to_string()));
                            let key = (id.clone(), lap, kind);
                            assert_eq!(timing.occurred_at_us, expected[&key]);
                            assert!(seen.insert(key, timing.occurred_at_us).is_none());
                            let car = controlled
                                .session
                                .competitors
                                .iter()
                                .find(|c| c.competitor_id == *id)
                                .unwrap();
                            saw_prefetched_event |=
                                car.latest_lap.as_ref().unwrap().lap_index < lap;
                        }
                        _ => {}
                    }
                }
                if completed {
                    break;
                }
                let horizon = crate::physical_time_us(
                    controlled
                        .session
                        .competitors
                        .iter()
                        .find(|c| c.is_player)
                        .unwrap()
                        .latest_lap
                        .as_ref()
                        .unwrap()
                        .cumulative_time_s,
                );
                saw_future_pending |= controlled
                    .session
                    .competitors
                    .iter()
                    .any(|c| c.pending_events.iter().any(|(t, _)| *t > horizon));
            }
        }
    }
    assert!(
        saw_future_pending,
        "slow rival events must wait for their physical time"
    );
    assert!(
        saw_prefetched_event,
        "fast rival facts must not wait for the same lap-number checkpoint"
    );
    let crossing = seen[&("player".into(), 3, "lap")];
    let service = seen[&("player".into(), 3, "pit")];
    assert_eq!(service - crossing, controlled.session.pit_loss_ms * 1000);
    // A slow rival's last crossing after the player's finish is intentionally
    // not disclosed by this player-horizon progress stream.
    assert!(
        expected
            .keys()
            .all(|key| seen.contains_key(key) || key.0 == "slow")
    );
}

fn live_start() -> LocalControlledRacingSession {
    let mut cfg = config();
    cfg.service_windows = Some(ServiceWindowPolicy {
        schema_version: ServiceWindowVersion::V1,
        closing_margin_us: 5_000_000,
    });
    LocalControlledRacingSession::start(
        request(),
        &RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap(),
        timeline(),
        cfg,
    )
    .unwrap()
}

#[test]
fn tire_facts_follow_the_actual_dynamic_service_without_changing_control_results() {
    let mut session = live_start();
    session
        .session
        .enable_player_aligned_tire_events_v1(Default::default())
        .unwrap();
    let observation = observe(&mut session);
    let mut proposal = reference_proposal(&observation, 1, "hard").unwrap();
    proposal.decision_at_us = Some(observation.window.as_ref().unwrap().opened_at_us + 1_000_000);
    session.propose(proposal).unwrap();
    let mut replacements = Vec::new();
    let actual = loop {
        match session.advance().unwrap() {
            ControlStep::AwaitingDecision(o) => {
                session
                    .propose(reference_proposal(&o, 0, "hard").unwrap())
                    .unwrap();
            }
            ControlStep::Batch(batch) => {
                let mut output = None;
                for record in batch.records() {
                    match record.event() {
                        IncrementalExecutionStreamEventV1::Complete(result) => {
                            output = Some(result.clone())
                        }
                        IncrementalExecutionStreamEventV1::Progress(
                            crate::RacingSessionProgressV1::Event(
                                crate::RacingSessionEventV1::Physical {
                                    event:
                                        crate::physical_events::RacingPhysicsEventV1::TireWindow(e),
                                    timing: Some(t),
                                },
                            ),
                        ) if e.competitor_id == "player" && e.tire_replaced => {
                            assert!(t.occurred_at_us <= t.released_at_us);
                            replacements.push(e.clone());
                        }
                        _ => {}
                    }
                }
                if let Some(output) = output {
                    break output;
                }
            }
        }
    };
    assert_eq!(replacements.len(), 1);
    assert_eq!(replacements[0].lap, 2);
    assert_eq!(replacements[0].tire_id, "hard");
    assert_eq!(replacements[0].stint, 1);
    assert_eq!(replacements[0].previous_band, None);
    let mut reference = start();
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&finish(&mut reference, true)).unwrap()
    );
}

#[test]
fn service_window_observes_the_committed_past_and_modifies_only_service_after_driving() {
    let mut session = live_start();
    let observation = observe(&mut session);
    let window = observation.window.as_ref().unwrap();
    assert_eq!(observation.completed_laps, 1);
    assert_eq!(window.service_lap, 2);
    assert!(window.opened_at_us < window.deadline_at_us);
    assert_eq!(window.service_at_us - window.deadline_at_us, 5_000_000);
    let prefix = session.session.competitors[0].latest_lap.clone().unwrap();
    assert_eq!(prefix.lap_index, 2);
    assert!(!prefix.pit_stop_completed);
    assert!(
        observation.fuel_mass_kg > prefix.state_after_lap.fuel_mass,
        "observation must not expose the solved future state"
    );
    for _ in 0..3 {
        assert_eq!(observe(&mut session), observation);
    }
    let mut p = reference_proposal(&observation, 1, "hard").unwrap();
    p.decision_at_us = Some(window.opened_at_us + 1_000_000);
    let receipt = session.propose(p.clone()).unwrap();
    assert_eq!(receipt.pit_after_lap, Some(2));
    assert_eq!(session.propose(p).unwrap(), receipt);
    assert_eq!(
        session.session.competitors[0].latest_lap.as_ref(),
        Some(&prefix),
        "receipt must precede future mutation"
    );
    let actual = finish(&mut session, false);
    let mut old = start();
    let expected = finish(&mut old, true);
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
    let replayed = replay(
        request(),
        &RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap(),
        timeline(),
        session.config.clone(),
        &applied(&session),
    )
    .unwrap();
    assert_eq!(
        canonical_json_bytes(&replayed).unwrap(),
        canonical_json_bytes(&actual).unwrap()
    );
}

#[test]
fn service_window_deadline_rejects_late_commands_and_records_an_explicit_keep_fallback() {
    let mut session = live_start();
    let observation = observe(&mut session);
    let w = observation.window.as_ref().unwrap();
    let mut p = reference_proposal(&observation, 1, "hard").unwrap();
    p.decision_at_us = Some(w.deadline_at_us);
    assert!(session.propose(p.clone()).unwrap_err().contains("outside"));
    assert_eq!(observe(&mut session), observation);
    p.decision_at_us = None;
    assert!(session.propose(p.clone()).is_err());
    p.decision_at_us = Some(w.opened_at_us - 1);
    assert!(session.propose(p).is_err());
    let mut fallback = Proposal::for_observation(
        &observation,
        "deadline-0".into(),
        ProposalSource::Fallback {
            reason: FallbackReason::Timeout,
        },
        Action::KeepPlan,
    )
    .unwrap();
    fallback.decision_at_us = Some(w.deadline_at_us);
    session.propose(fallback.clone()).unwrap();
    let actual = finish(&mut session, false);
    assert_eq!(session.propose(fallback).unwrap().pit_after_lap, None);
    let expected = run_race_with_catalog_and_v3_fuel_contract_candidate(
        request(),
        &RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap(),
        timeline(),
    )
    .unwrap();
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
}

fn rival_policy() -> RivalPitPolicy {
    RivalPitPolicy {
        schema_version: RivalPitPolicyVersion::V1,
        max_pre_stop_gap_us: 8_000_000,
        max_event_age_us: 120_000_000,
        planned_stop_within_laps: 2,
        cooldown_laps: 2,
        max_windows: 3,
    }
}
fn event_config() -> LocalControlConfig {
    let mut c = config();
    c.decision_laps.clear();
    c.event_policy = Some(rival_policy());
    c.service_windows = Some(ServiceWindowPolicy {
        schema_version: ServiceWindowVersion::V1,
        closing_margin_us: 5_000_000,
    });
    c
}
fn event_request() -> RunRaceRequest {
    let mut v: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/control/monza-five-laps.json")).unwrap();
    v["input"]["laps"] = serde_json::json!(7);
    v["input"]["competitors"][0]["stint_strategy"] = serde_json::json!({"stints":[{"tire_id":"soft","laps":4},{"tire_id":"medium","laps":3}],"pit_laps":[4]});
    let mut cars = vec![v["input"]["competitors"][0].clone()];
    for i in 0..9 {
        let mut car = cars[0].clone();
        car["id"] = serde_json::json!(format!("rival-{i}"));
        car["is_player"] = serde_json::json!(false);
        car["stint_strategy"] = serde_json::json!({"stints":[{"tire_id":"soft","laps":1},{"tire_id":"hard","laps":6}],"pit_laps":[1]});
        cars.push(car);
    }
    v["input"]["competitors"] = serde_json::json!(cars);
    serde_json::from_value(v).unwrap()
}
#[test]
fn released_nearby_stops_group_once_and_keep_replays_without_changing_result() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let request = event_request();
    let config = event_config();
    let expected = run_race_with_catalog_and_v3_fuel_contract_candidate(
        request.clone(),
        &snapshot,
        timeline(),
    )
    .unwrap();
    let mut session =
        LocalControlledRacingSession::start(request.clone(), &snapshot, timeline(), config.clone())
            .unwrap();
    let observation = observe(&mut session);
    assert_eq!(observation.completed_laps, 2);
    let trigger = observation.trigger.as_ref().unwrap();
    assert_eq!(trigger.evidence.len(), 9);
    assert_eq!(trigger.next_planned_pit_lap, 4);
    assert_eq!(
        trigger.observed_at_us,
        observation.window.as_ref().unwrap().opened_at_us
    );
    assert!(trigger.evidence.iter().all(|e| e.lap == 1
        && e.pre_stop_gap_us == 0
        && e.occurred_at_us <= trigger.observed_at_us));
    for _ in 0..5 {
        assert_eq!(observe(&mut session), observation);
    }
    let actual = finish(&mut session, false);
    let decisions = applied(&session);
    assert_eq!(decisions.len(), 1);
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&expected).unwrap()
    );
    assert_eq!(
        canonical_json_bytes(&replay(request, &snapshot, timeline(), config, &decisions).unwrap())
            .unwrap(),
        canonical_json_bytes(&actual).unwrap()
    );
}
#[test]
fn event_policy_changes_actual_service_and_binds_the_frozen_episode() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut session =
        LocalControlledRacingSession::start(event_request(), &snapshot, timeline(), event_config())
            .unwrap();
    let o = observe(&mut session);
    let p = reference_proposal(&o, 2, "hard").unwrap();
    let mut forged = p.clone();
    let mut changed = o.clone();
    changed.trigger.as_mut().unwrap().evidence.clear();
    forged.observation_digest = changed.digest().unwrap();
    assert!(session.propose(forged).is_err());
    assert_eq!(observe(&mut session), o);
    assert_eq!(session.propose(p).unwrap().pit_after_lap, Some(3));
    let out = finish(&mut session, false);
    assert_eq!(applied(&session).len(), 1);
    assert_eq!(out.player_pit_laps, vec![3]);
}
#[test]
fn event_policy_rejects_ambiguous_or_unbounded_config_and_omits_default_fields() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut c = event_config();
    c.decision_laps.push(1);
    assert!(
        LocalControlledRacingSession::start(event_request(), &snapshot, timeline(), c).is_err()
    );
    let mut c = event_config();
    c.service_windows = None;
    assert!(
        LocalControlledRacingSession::start(event_request(), &snapshot, timeline(), c).is_err()
    );
    let mut p = rival_policy();
    p.max_windows = 65;
    assert!(p.validate().is_err());
    assert!(
        !serde_json::to_string(&config())
            .unwrap()
            .contains("event_policy")
    );
}

#[test]
fn career_thermal_rival_stop_windows_change_service_and_keep_their_replay_identity() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let mut request = event_request();
    request.input.vehicle_id = Some("classic_v8_1960".into());
    request.input.era = 1;
    request.era = Some(1);
    let mut config = event_config();
    config.physics = Some(CareerControlPhysics::PowerUnitThermalV1);
    let mut session =
        LocalControlledRacingSession::start(request.clone(), &snapshot, timeline(), config.clone())
            .unwrap();
    let observation = observe(&mut session);
    assert_eq!(observation.completed_laps, 2);
    assert_eq!(observation.trigger.as_ref().unwrap().evidence.len(), 9);
    assert_eq!(
        session
            .propose(reference_proposal(&observation, 2, "hard").unwrap())
            .unwrap()
            .pit_after_lap,
        Some(3)
    );
    let actual = finish(&mut session, false);
    assert_eq!(actual.player_pit_laps, vec![3]);
    let reproduced = replay(request, &snapshot, timeline(), config, &applied(&session)).unwrap();
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&reproduced).unwrap()
    );
}

fn planned_config() -> LocalControlConfig {
    let mut cfg = event_config();
    cfg.physics = Some(CareerControlPhysics::PowerUnitThermalV1);
    cfg.planned_stop_reviews = Some(PlannedStopReviewPolicy {
        schema_version: PlannedStopReviewVersion::V1,
    });
    cfg
}
#[test]
fn planned_review_without_a_rival_opens_two_laps_before_and_keep_replays_the_fixed_result() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let cfg = planned_config();
    let mut session =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone()).unwrap();
    let o = observe(&mut session);
    assert_eq!(o.completed_laps, 1);
    assert_eq!(o.planned_review.as_ref().unwrap().planned_pit_lap, 3);
    assert!(o.trigger.is_none());
    assert_eq!(o.window.as_ref().unwrap().service_lap, 2);
    let actual = finish(&mut session, false);
    assert_eq!(applied(&session).len(), 1);
    let fixed = crate::run_race_with_catalog_and_v3_power_unit_thermal_profile(
        request(),
        &snapshot,
        snapshot.power_unit_thermal_profile().unwrap(),
    )
    .unwrap();
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&fixed).unwrap()
    );
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(
            &replay(request(), &snapshot, timeline(), cfg, &applied(&session)).unwrap()
        )
        .unwrap()
    );
}
#[test]
fn planned_reviews_merge_rival_evidence_and_reserve_later_stops_despite_rival_cooldown_and_budget()
{
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let mut r = event_request();
    r.input.race.competitors[0].stint_strategy=Some(serde_json::from_value(serde_json::json!({"stints":[{"tire_id":"soft","laps":4},{"tire_id":"medium","laps":2},{"tire_id":"hard","laps":1}],"pit_laps":[4,6]})).unwrap());
    let mut cfg = planned_config();
    cfg.event_policy.as_mut().unwrap().max_windows = 1;
    cfg.event_policy.as_mut().unwrap().cooldown_laps = 16;
    let mut session =
        LocalControlledRacingSession::start(r.clone(), &snapshot, timeline(), cfg.clone()).unwrap();
    let first = observe(&mut session);
    assert_eq!(first.completed_laps, 2);
    assert!(first.trigger.is_some());
    assert_eq!(first.planned_review.as_ref().unwrap().planned_pit_lap, 4);
    session
        .propose(reference_proposal(&first, 0, "hard").unwrap())
        .unwrap();
    let second = observe(&mut session);
    assert_eq!(second.completed_laps, 4);
    assert!(second.trigger.is_none());
    assert_eq!(second.planned_review.as_ref().unwrap().planned_pit_lap, 6);
    let mut pit = reference_proposal(&second, 4, "hard").unwrap();
    pit.decision_at_us = Some(second.window.as_ref().unwrap().opened_at_us);
    assert_eq!(session.propose(pit).unwrap().pit_after_lap, Some(5));
    let actual = finish(&mut session, false);
    assert_eq!(actual.player_pit_laps, vec![4, 5]);
    assert_eq!(applied(&session).len(), 2);
    assert_eq!(
        canonical_json_bytes(&actual).unwrap(),
        canonical_json_bytes(&replay(r, &snapshot, timeline(), cfg, &applied(&session)).unwrap())
            .unwrap()
    );
}

#[test]
fn planned_reviews_do_not_invent_a_stop_or_an_unactionable_opening_lap() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    for stop in [None, Some(2)] {
        let mut request = request();
        request.input.race.competitors[0].stint_strategy = Some(serde_json::from_value(match stop {
            None => serde_json::json!({"stints":[{"tire_id":"soft","laps":5}],"pit_laps":[]}),
            Some(lap) => serde_json::json!({"stints":[{"tire_id":"soft","laps":lap},{"tire_id":"medium","laps":5-lap}],"pit_laps":[lap]}),
        }).unwrap());
        let mut session =
            LocalControlledRacingSession::start(request, &snapshot, timeline(), planned_config())
                .unwrap();
        let result = finish(&mut session, false);
        assert!(applied(&session).is_empty());
        assert_eq!(result.player_pit_laps, stop.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn five_era_live_pit_compounds_match_initial_thermal_resolution_and_replay() {
    let snapshot = RacingCatalogSnapshot::embedded_five_era_candidate().unwrap();
    let matrix: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../experiments/five_era_release_v1/portable-matrix-v1.json"
    ))
    .unwrap();
    // Both an early car and a works hybrid exercise era-specific preparation.
    for id in ["1/retained-player", "5/MONZA/short-balanced"] {
        let raw = matrix
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()["request"]
            .clone();
        let mut req = crate::qualified_career::prepare_request(
            serde_json::from_value(raw).unwrap(),
            &snapshot,
        )
        .unwrap();
        req.input.race.laps = 3;
        req.input.pit_strategy = None;
        req.input.race.competitors.retain(|c| c.is_player);
        req.input.race.competitors[0].stint_strategy = Some(
            serde_json::from_value(
                serde_json::json!({"stints":[{"tire_id":"soft","laps":3}],"pit_laps":[]}),
            )
            .unwrap(),
        );
        let req = crate::qualified_career::prepare_request(req, &snapshot).unwrap();
        let mut cfg = config();
        cfg.physics = Some(CareerControlPhysics::QualifiedCareerV1);
        cfg.decision_laps = vec![1];
        let mut run =
            LocalControlledRacingSession::start(req.clone(), &snapshot, timeline(), cfg.clone())
                .unwrap();
        let actual = finish(&mut run, true);
        assert_eq!(actual.player_pit_laps, vec![2]);
        let replayed = replay(req, &snapshot, timeline(), cfg, &applied(&run)).unwrap();
        assert_eq!(
            canonical_json_bytes(&actual).unwrap(),
            canonical_json_bytes(&replayed).unwrap()
        );
    }
}

#[test]
fn early_keep_preserves_the_planned_review_only_on_v2_and_replays_both() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let mut r = event_request();
    r.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value(serde_json::json!({
            "stints":[{"tire_id":"soft","laps":6},{"tire_id":"medium","laps":1}],"pit_laps":[6]
        }))
        .unwrap(),
    );
    let mut cfg = planned_config();
    cfg.event_policy.as_mut().unwrap().planned_stop_within_laps = 4;
    cfg.event_policy.as_mut().unwrap().max_windows = 1;
    let mut baseline = None;
    for version in [RivalPitPolicyVersion::V1, RivalPitPolicyVersion::V2] {
        cfg.event_policy.as_mut().unwrap().schema_version = version;
        let mut session =
            LocalControlledRacingSession::start(r.clone(), &snapshot, timeline(), cfg.clone())
                .unwrap();
        let first = observe(&mut session);
        assert_eq!(first.completed_laps, 2);
        assert_eq!(first.trigger.as_ref().unwrap().schema_version, version);
        assert!(first.planned_review.is_none());
        session
            .propose(reference_proposal(&first, 0, "hard").unwrap())
            .unwrap();
        if version == RivalPitPolicyVersion::V2 {
            let next = observe(&mut session);
            assert_eq!(next.completed_laps, 4);
            assert_eq!(next.planned_review.as_ref().unwrap().planned_pit_lap, 6);
            assert!(next.trigger.is_none());
            // --nocapture emits a small interoperability vector for the host reader.
            println!(
                "EARLY_REVIEW {}",
                serde_json::json!({
                    "policy":cfg.event_policy,
                    "boundaries":[
                        {"observation":first,"observation_digest":first.digest().unwrap()},
                        {"observation":next,"observation_digest":next.digest().unwrap()}
                    ]
                })
            );
        }
        let out = finish(&mut session, false);
        let actions = applied(&session);
        let bytes = canonical_json_bytes(&out).unwrap();
        assert_eq!(
            actions.len(),
            if version == RivalPitPolicyVersion::V1 {
                1
            } else {
                2
            }
        );
        assert_eq!(
            bytes,
            canonical_json_bytes(
                &replay(r.clone(), &snapshot, timeline(), cfg.clone(), &actions).unwrap()
            )
            .unwrap()
        );
        assert_eq!(&bytes, baseline.get_or_insert(bytes.clone()));
        let mut other = cfg.clone();
        other.event_policy.as_mut().unwrap().schema_version =
            if version == RivalPitPolicyVersion::V2 {
                RivalPitPolicyVersion::V1
            } else {
                RivalPitPolicyVersion::V2
            };
        assert!(replay(r.clone(), &snapshot, timeline(), other, &actions).is_err());
    }
    let mut early =
        LocalControlledRacingSession::start(r.clone(), &snapshot, timeline(), cfg.clone()).unwrap();
    let first = observe(&mut early);
    early
        .propose(reference_proposal(&first, 2, "hard").unwrap())
        .unwrap();
    let changed = finish(&mut early, false);
    assert_eq!(changed.player_pit_laps, vec![3]);
    assert_eq!(applied(&early).len(), 1);
    assert_eq!(
        canonical_json_bytes(&changed).unwrap(),
        canonical_json_bytes(
            &replay(
                r.clone(),
                &snapshot,
                timeline(),
                cfg.clone(),
                &applied(&early)
            )
            .unwrap()
        )
        .unwrap()
    );
    cfg.planned_stop_reviews = None;
    assert!(LocalControlledRacingSession::start(r, &snapshot, timeline(), cfg).is_err());
}

fn advance_config() -> LocalControlConfig {
    let mut cfg = planned_config();
    let p = cfg.event_policy.as_mut().unwrap();
    p.schema_version = RivalPitPolicyVersion::V2;
    p.planned_stop_within_laps = 6;
    cfg.strategy_observation = Some(StrategyObservationPolicy {
        schema_version: StrategyObservationVersion::V1,
    });
    cfg.advance_next_stop = Some(AdvanceNextStopVersion::V1);
    cfg.allowed_tire_ids.push("medium".into());
    cfg
}

fn two_stop_request(first: u16) -> RunRaceRequest {
    let mut r = event_request();
    r.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value(
            serde_json::json!({"stints":[{"tire_id":"soft","laps":first},
            {"tire_id":"medium","laps":6-first},{"tire_id":"hard","laps":1}],
            "pit_laps":[first,6]}),
        )
        .unwrap(),
    );
    r
}

fn advance_proposal(o: &PlayerObservation, planned_pit_lap: u16) -> Proposal {
    Proposal::for_observation(
        o,
        format!("advance-{}", o.completed_laps),
        ProposalSource::Manual,
        Action::AdvanceNextStop { planned_pit_lap },
    )
    .unwrap()
}

#[test]
fn advancing_one_stop_preserves_the_next_review_and_matches_the_equivalent_fixed_plan() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let cfg = advance_config();
    let mut run = LocalControlledRacingSession::start(
        two_stop_request(4),
        &snapshot,
        timeline(),
        cfg.clone(),
    )
    .unwrap();
    let o = observe(&mut run);
    assert_eq!(o.completed_laps, 2);
    assert_eq!(o.remaining_planned_pit_laps, [4, 6]);
    let prefix = run.session.competitors[0].latest_lap.clone();
    let p = advance_proposal(&o, 4);
    assert_eq!(
        serde_json::to_value(&p.action).unwrap(),
        serde_json::json!({"kind":"advance_next_stop","planned_pit_lap":4})
    );
    let receipt = run.propose(p.clone()).unwrap();
    assert_eq!(receipt.pit_after_lap, Some(3));
    assert_eq!(run.propose(p).unwrap(), receipt);
    assert_eq!(run.session.competitors[0].latest_lap, prefix);
    let second = observe(&mut run);
    assert_eq!(second.completed_laps, 4);
    assert_eq!(second.planned_review.as_ref().unwrap().planned_pit_lap, 6);
    assert_eq!(second.remaining_planned_pit_laps, [6]);
    let detail = second.strategy.unwrap();
    assert_eq!(detail.completed_lap_tire_id, "medium");
    assert_eq!(detail.remaining_stints[1].tire_id, "hard");
    let output = finish(&mut run, false);
    assert_eq!(output.player_pit_laps, [3, 6]);
    let decisions = applied(&run);
    assert_eq!(decisions.len(), 2);
    let reproduced = replay(two_stop_request(4), &snapshot, timeline(), cfg, &decisions).unwrap();
    let fixed = crate::run_race_with_catalog_and_v3_power_unit_thermal_profile(
        two_stop_request(3),
        &snapshot,
        snapshot.power_unit_thermal_profile().unwrap(),
    )
    .unwrap();
    for expected in [reproduced, fixed] {
        assert_eq!(
            canonical_json_digest(&output).unwrap(),
            canonical_json_digest(&expected).unwrap()
        );
    }
}

#[test]
fn advancing_stop_is_explicit_bound_and_retryable_after_invalid_requests() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let start =
        |c| LocalControlledRacingSession::start(two_stop_request(4), &snapshot, timeline(), c);
    let mut cfg = advance_config();
    cfg.strategy_observation = None;
    assert!(start(cfg).is_err());
    let mut cfg = advance_config();
    cfg.event_policy.as_mut().unwrap().schema_version = RivalPitPolicyVersion::V1;
    assert!(start(cfg).is_err());
    let mut cfg = advance_config();
    cfg.advance_next_stop = None;
    let mut old = start(cfg).unwrap();
    let old_o = observe(&mut old);
    assert!(old.propose(advance_proposal(&old_o, 4)).is_err());
    let mut cfg = advance_config();
    cfg.allowed_tire_ids.retain(|id| id != "medium");
    let mut limited = start(cfg).unwrap();
    let limited_o = observe(&mut limited);
    assert!(
        limited
            .propose(advance_proposal(&limited_o, 4))
            .unwrap_err()
            .contains("not delegated")
    );
    let mut run = start(advance_config()).unwrap();
    let o = observe(&mut run);
    assert_ne!(o.run_digest, old_o.run_digest);
    assert!(run.propose(advance_proposal(&old_o, 4)).is_err());
    for target in [3, 5, 6, 7] {
        assert!(run.propose(advance_proposal(&o, target)).is_err());
    }
    let mut late = advance_proposal(&o, 4);
    late.decision_at_us = Some(o.window.as_ref().unwrap().deadline_at_us);
    assert!(run.propose(late.clone()).is_err());
    late.source = ProposalSource::Fallback {
        reason: FallbackReason::Timeout,
    };
    assert!(run.propose(late).unwrap_err().contains("fallback"));
    assert_eq!(observe(&mut run), o);
    assert!(applied(&run).is_empty());
    assert_eq!(
        run.propose(advance_proposal(&o, 4)).unwrap().pit_after_lap,
        Some(3)
    );
    assert!(
        serde_json::from_value::<Action>(serde_json::json!({
        "kind":"advance_next_stop","planned_pit_lap":4,"tire_id":"soft"}))
        .is_err()
    );
}

#[test]
fn advancing_the_last_stop_is_equivalent_to_replacing_with_the_same_tire() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let mut outputs = vec![];
    for advance in [false, true] {
        let mut run = LocalControlledRacingSession::start(
            event_request(),
            &snapshot,
            timeline(),
            advance_config(),
        )
        .unwrap();
        let o = observe(&mut run);
        let mut p = advance_proposal(&o, 4);
        if !advance {
            p.action = Action::PitNextLap {
                tire_id: "medium".into(),
            };
        }
        run.propose(p).unwrap();
        let output = finish(&mut run, false);
        assert_eq!(output.player_pit_laps, [3]);
        outputs.push(canonical_json_digest(&output).unwrap());
    }
    assert_eq!(outputs[0], outputs[1]);
}

fn decision_config() -> LocalControlConfig {
    let mut c = advance_config();
    c.controller_context = Some(ControllerContextPolicy {
        schema_version: ControllerContextPolicyVersion::V1,
        history_laps: 5,
    });
    c.consultation = Some(ConsultationPolicy {
        schema_version: ConsultationPolicyVersion::V1,
        cadence: ConsultationCadence::EveryLaps { interval: 1 },
    });
    c
}

fn execution() -> pitgun_contract::ExecutionId {
    "019b0000-0000-7000-8000-000000000001".parse().unwrap()
}

#[test]
fn strategy_brief_merges_three_reasons_and_keeps_the_second_review_after_service() {
    use serde_json::json;
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let cfg = decision_config();
    let mut session = LocalControlledRacingSession::start(
        two_stop_request(4),
        &snapshot,
        timeline(),
        cfg.clone(),
    )
    .unwrap();
    for lap in 1..=6 {
        assert!(
            session
                .pending_strategy_observation(execution())
                .unwrap()
                .is_none()
        );
        let o = observe(&mut session);
        assert_eq!(o.completed_laps, lap);
        let view = session
            .pending_strategy_observation(execution())
            .unwrap()
            .unwrap();
        assert_eq!(
            view.metadata().source_records,
            vec![
                o.digest().unwrap(),
                o.simulation_observation(execution())
                    .unwrap()
                    .digest()
                    .unwrap()
            ]
        );
        assert_eq!(
            view.metadata().observed_through_tick,
            o.window.as_ref().unwrap().opened_at_us
        );
        assert_eq!(
            view.digest().unwrap(),
            session
                .pending_strategy_observation(execution())
                .unwrap()
                .unwrap()
                .digest()
                .unwrap()
        );
        let projection = StrategyProjection::new(&view).unwrap();
        if lap < 2 {
            assert!(
                projection
                    .resolve(r#"{"choice":"keep_plan","evidence":"rival_stops"}"#)
                    .is_err()
            );
        }
        let data = json!(view.payload());
        assert_eq!(data["completed_laps"], lap);
        assert_eq!(data["options"][0]["action"]["kind"], "keep_plan");
        if lap == 2 {
            assert_eq!(
                data["reasons"],
                json!([
                    "scheduled_cadence",
                    "planned_stop_review",
                    "rival_stop_episode"
                ])
            );
            assert_eq!(data["rival_stops"].as_array().unwrap().len(), 9);
            assert_eq!(data["options"][1]["remaining_stops"], json!([3, 6]));
            assert_eq!(
                data["options"][1]["next_set"],
                json!({"tire_id":"medium","laps":3})
            );
            assert_eq!(data["options"][1]["more_laps_on_current_set"], 1);
            assert_eq!(data["options"][2]["next_set"]["laps"], 4);
            for forbidden in [
                "competitor_id",
                "player_id",
                "deadline_at_us",
                "service_at_us",
                "run_digest",
                "seed",
                "latest_lap",
            ] {
                assert!(!data.to_string().contains(forbidden));
            }
            let mut p = advance_proposal(&o, 4);
            p.action = projection
                .resolve(r#"{"choice":"advance_4_to_3","evidence":"rival_stops"}"#)
                .unwrap()
                .1;
            session.propose(p).unwrap();
            continue;
        }
        if lap == 3 {
            assert_eq!(data["current_set"]["laps_completed"], 0);
            assert_eq!(data["current_set"]["tire_id"], "medium");
            assert_eq!(data["comparable_laps"], json!([]));
        }
        if lap == 4 {
            assert_eq!(
                data["reasons"],
                json!(["scheduled_cadence", "planned_stop_review"])
            );
            assert_eq!(data["options"][0]["remaining_stops"], json!([6]));
            assert_eq!(data["comparable_laps"], json!([]));
        }
        if lap == 6 {
            assert_eq!(data["options"].as_array().unwrap().len(), 1);
            assert_eq!(data["options"][0]["next_set"], json!(null));
        }
        session
            .propose(reference_proposal(&o, 0, "hard").unwrap())
            .unwrap();
    }
    let actual = finish(&mut session, false);
    let journal = applied(&session);
    assert_eq!(journal.len(), 6);
    assert_eq!(actual.player_pit_laps, [3, 6]);
    let replayed = replay(two_stop_request(4), &snapshot, timeline(), cfg, &journal).unwrap();
    assert_eq!(
        canonical_json_digest(&actual).unwrap(),
        canonical_json_digest(&replayed).unwrap()
    );
}

#[test]
fn cadence_and_early_rival_alert_do_not_consume_a_later_v2_review() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let mut r = event_request();
    r.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value(serde_json::json!({
        "stints":[{"tire_id":"soft","laps":6},{"tire_id":"soft","laps":1}],"pit_laps":[6]}))
        .unwrap(),
    );
    let mut cfg = decision_config();
    cfg.advance_next_stop = None;
    let mut session = LocalControlledRacingSession::start(r, &snapshot, timeline(), cfg).unwrap();
    for lap in 1..=6 {
        let o = observe(&mut session);
        assert_eq!(o.trigger.is_some(), lap == 2);
        assert_eq!(o.planned_review.is_some(), lap == 4);
        let view = session
            .pending_strategy_observation(execution())
            .unwrap()
            .unwrap();
        assert!(
            !view
                .payload()
                .options
                .iter()
                .any(|o| matches!(o.action, Action::AdvanceNextStop { .. }))
        );
        let data = serde_json::json!(view.payload());
        assert_eq!(data["trend"].is_null(), !matches!(lap, 4 | 5));
        if lap == 6 {
            assert_eq!(data["current_set"]["tire_id"], "soft");
            assert_eq!(data["current_set"]["laps_completed"], 0);
        }
        session
            .propose(reference_proposal(&o, 0, "hard").unwrap())
            .unwrap();
    }
}

#[test]
fn service_advice_reads_only_the_open_window_and_preserves_exact_journal() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_timeline().unwrap();
    let mut cfg = planned_config();
    cfg.strategy_observation = Some(StrategyObservationPolicy {
        schema_version: StrategyObservationVersion::V1,
    });
    cfg.allowed_tire_ids.push("medium".into());
    cfg.execution_id = execution().to_string();
    let start = || {
        LocalControlledRacingSession::start(two_stop_request(4), &snapshot, timeline(), cfg.clone())
            .unwrap()
    };
    for pit in [false, true] {
        let mut baseline = start();
        let mut advised = start();
        advised.enable_service_advice();
        assert!(advised.local_strategy_window().unwrap().is_none());
        let o = observe(&mut advised);
        assert!(o.context.is_none());
        assert_eq!(o, observe(&mut baseline));
        let brief = advised.local_strategy_window().unwrap().unwrap();
        assert_eq!(brief.metadata().source_records[0], o.digest().unwrap());
        assert_eq!(
            brief.metadata().observed_through_tick,
            o.window.as_ref().unwrap().opened_at_us
        );
        assert_eq!(
            brief.digest().unwrap(),
            advised
                .local_strategy_window()
                .unwrap()
                .unwrap()
                .digest()
                .unwrap()
        );
        assert!(
            brief.payload().options.iter().all(|option| matches!(
                option.action,
                Action::KeepPlan | Action::PitNextLap { .. }
            ))
        );
        assert!(baseline.propose(advance_proposal(&o, 4)).is_err());
        assert!(advised.propose(advance_proposal(&o, 4)).is_err());
        assert_eq!(
            canonical_json_digest(&finish(&mut baseline, pit)).unwrap(),
            canonical_json_digest(&finish(&mut advised, pit)).unwrap()
        );
        assert_eq!(baseline.journal(), advised.journal());
    }
}
