use super::tests::{applied, config, finish, observe, request, timeline};
use super::*;
use pitgun_contract::canonical_json_bytes;

#[test]
fn portable_shared_observation_fixtures_retain_content_identity_on_readback() {
    let corpus: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/simulation-observation/racing.json"
    ))
    .unwrap();
    for case in corpus["cases"].as_array().unwrap() {
        let wire = case["context"]["observation"].clone();
        let observation: pitgun_contract::SimulationObservationV1<ControllerContext> =
            serde_json::from_value(wire).unwrap();
        observation.payload().validate().unwrap();
        assert_eq!(
            observation.digest().unwrap().to_string(),
            case["context"]["observation_digest"].as_str().unwrap()
        );
    }
}

fn candidate(interval: Option<u16>) -> LocalControlConfig {
    let mut cfg = config();
    cfg.decision_laps.clear();
    cfg.controller_context = Some(ControllerContextPolicy {
        schema_version: ControllerContextPolicyVersion::V1,
        history_laps: 3,
    });
    cfg.consultation = Some(ConsultationPolicy {
        schema_version: ConsultationPolicyVersion::V1,
        cadence: interval
            .map(|interval| ConsultationCadence::EveryLaps { interval })
            .unwrap_or(ConsultationCadence::EventsOnly),
    });
    cfg.service_windows = Some(ServiceWindowPolicy {
        schema_version: ServiceWindowVersion::V1,
        closing_margin_us: 5_000_000,
    });
    cfg
}

#[test]
fn contexts_are_generated_without_consultations_and_keep_physics_is_identical() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut outputs = vec![];
    for (interval, expected) in [
        (None, vec![]),
        (Some(3), vec![3]),
        (Some(1), vec![1, 2, 3, 4]),
    ] {
        let cfg = candidate(interval);
        let mut session =
            LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone())
                .unwrap();
        assert!(session.latest_controller_context().unwrap().is_none());
        let output = finish(&mut session, false);
        assert_eq!(
            applied(&session)
                .iter()
                .map(|d| d.proposal.completed_laps)
                .collect::<Vec<_>>(),
            expected
        );
        let context = session.latest_controller_context().unwrap().unwrap();
        let id = "019b0000-0000-7000-8000-000000000001".parse().unwrap();
        let envelope = session.latest_simulation_observation(id).unwrap().unwrap();
        assert_eq!(envelope.payload(), &context);
        assert_eq!(envelope.metadata().sequence, 4);
        assert_eq!(
            envelope.metadata().stream_id.as_str(),
            "racing.player.completed-laps"
        );
        assert!(envelope.metadata().source_records.is_empty());
        assert_eq!(context.measurement.lap, 5);
        assert_eq!(
            context
                .recent_laps
                .iter()
                .map(|l| l.lap)
                .collect::<Vec<_>>(),
            vec![3, 4, 5]
        );
        assert!(
            context.review_reasons.is_empty(),
            "Read-only observation is not a consultation"
        );
        assert_eq!(
            canonical_json_bytes(&output).unwrap(),
            canonical_json_bytes(
                &replay(request(), &snapshot, timeline(), cfg, &applied(&session)).unwrap()
            )
            .unwrap()
        );
        outputs.push(canonical_json_bytes(&output).unwrap());
    }
    assert!(outputs.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn every_lap_is_independent_of_a_planned_stop_or_rival_proximity() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut r = request();
    let plan = r.input.race.competitors[0].stint_strategy.as_mut().unwrap();
    plan.pit_laps.clear();
    plan.stints.truncate(1);
    plan.stints[0].laps = 5;
    let mut session =
        LocalControlledRacingSession::start(r, &snapshot, timeline(), candidate(Some(1))).unwrap();
    finish(&mut session, false);
    assert_eq!(applied(&session).len(), 4);
    assert!(
        session
            .journal()
            .iter()
            .filter_map(|e| match e {
                JournalEntry::Observation(o) => o.context.as_ref(),
                _ => None,
            })
            .all(|c| c.review_reasons == vec![ConsultationReason::ScheduledCadence])
    );
}

#[test]
fn completed_fact_is_available_after_the_commit_without_a_future_pull() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut session =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), candidate(None))
            .unwrap();
    loop {
        assert!(matches!(session.advance().unwrap(), ControlStep::Batch(_)));
        if !session.session.service_pending
            && session.session.competitors[0]
                .latest_lap
                .as_ref()
                .is_some_and(|l| l.lap_index == 1)
        {
            let current = session.latest_controller_context().unwrap().unwrap();
            assert_eq!(current.measurement.lap, 1);
            assert_eq!(current.recent_laps.len(), 1);
            // Simulate the existing underlying poisoned-event-commit path:
            // retrying must not capture a physically advanced but unpublished lap.
            session.session.physical_event_failure = Some("fixture failed commit".into());
            session.session.competitors[0]
                .latest_lap
                .as_mut()
                .unwrap()
                .lap_index = 2;
            assert!(session.advance().is_err());
            assert_eq!(
                session.latest_controller_context().unwrap().unwrap(),
                current
            );
            break;
        }
    }
}

#[test]
fn scheduled_and_event_reasons_share_one_window_without_suppressing_next_lap() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut cfg = candidate(Some(1));
    cfg.planned_stop_reviews = Some(PlannedStopReviewPolicy {
        schema_version: PlannedStopReviewVersion::V1,
    });
    let mut session =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg).unwrap();
    finish(&mut session, false);
    let observations = session
        .journal()
        .iter()
        .filter_map(|e| match e {
            JournalEntry::Observation(o) => Some(o),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        observations
            .iter()
            .map(|o| o.completed_laps)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        observations[0].context.as_ref().unwrap().review_reasons,
        vec![
            ConsultationReason::ScheduledCadence,
            ConsultationReason::PlannedStopReview
        ]
    );
    assert_eq!(
        observations[1].context.as_ref().unwrap().review_reasons,
        vec![ConsultationReason::ScheduledCadence]
    );
}

#[test]
fn actual_service_phase_compound_and_bounded_history_are_captured_before_lookahead() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut session =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), candidate(Some(1)))
            .unwrap();
    for lap in 1..=3 {
        let observation = observe(&mut session);
        assert_eq!(observation.completed_laps, lap);
        let context = observation.context.as_ref().unwrap();
        let id = "019b0000-0000-7000-8000-000000000001".parse().unwrap();
        let envelope = observation.simulation_observation(id).unwrap();
        assert_eq!(envelope.payload(), context.as_ref());
        assert_eq!(
            envelope.metadata().source_records,
            vec![observation.digest().unwrap()]
        );
        assert_eq!(
            envelope.metadata().stream_id.as_str(),
            "racing.player.consultations"
        );
        let mut corrupt = observation.clone();
        corrupt.context.as_mut().unwrap().recent_laps[0].end_at_us = context.observed_at_us + 1;
        assert!(corrupt.simulation_observation(id).is_err());
        let mut corrupt = observation.clone();
        corrupt.fuel_mass_kg += 1.0;
        assert!(corrupt.simulation_observation(id).is_err());
        assert_eq!(context.measurement.lap, lap);
        assert_eq!(
            context.observed_at_us,
            observation.window.as_ref().unwrap().opened_at_us
        );
        assert!(
            context
                .recent_laps
                .iter()
                .all(|row| row.lap <= lap && row.end_at_us <= context.observed_at_us)
        );
        // Next lap's service prefix has already been calculated natively, but is
        // not part of this observation or the read API.
        assert_eq!(
            session.session.competitors[0]
                .latest_lap
                .as_ref()
                .unwrap()
                .lap_index,
            lap + 1
        );
        let read = session.latest_controller_context().unwrap().unwrap();
        assert_eq!(read.measurement.lap, lap);
        let old = observation.digest().unwrap();
        for _ in 0..2 {
            assert_eq!(observe(&mut session), observation);
        }
        assert_eq!(observation.digest().unwrap(), old);
        if lap == 3 {
            assert_eq!(context.measurement.completed_lap_tire_id, "soft");
            assert_eq!(context.measurement.state_tire_id, "medium");
            assert_eq!(
                context.measurement.state_phase,
                ControllerStatePhase::AfterLapAndService
            );
            assert_eq!(context.measurement.tire_wear_fraction, 0.0);
        }
        let mut forged = observation.clone();
        forged.context.as_mut().unwrap().measurement.state_tire_id = "hard".into();
        let invalid = Proposal::for_observation(
            &forged,
            format!("bad-{lap}"),
            ProposalSource::Manual,
            Action::KeepPlan,
        )
        .unwrap();
        assert!(session.propose(invalid).unwrap_err().contains("bind"));
        let proposal = Proposal::for_observation(
            &observation,
            format!("keep-{lap}"),
            ProposalSource::Manual,
            Action::KeepPlan,
        )
        .unwrap();
        let receipt = session.propose(proposal.clone()).unwrap();
        assert_eq!(session.propose(proposal).unwrap(), receipt);
    }
}

#[test]
fn context_and_cadence_are_opt_in_bounded_and_do_not_accept_provider_or_ui_controls() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let legacy = serde_json::to_value(config()).unwrap();
    assert!(legacy.get("controller_context").is_none());
    assert!(legacy.get("consultation").is_none());
    let mut old =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), config()).unwrap();
    assert!(
        serde_json::to_value(observe(&mut old))
            .unwrap()
            .get("context")
            .is_none()
    );
    let mut context_only = config();
    context_only.controller_context = candidate(None).controller_context;
    let mut fixed =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), context_only)
            .unwrap();
    assert_eq!(
        observe(&mut fixed).context.unwrap().review_reasons,
        vec![ConsultationReason::FixedDecisionLap]
    );
    for (history, interval) in [(0, 1), (6, 1), (3, 0), (3, 129)] {
        let mut cfg = candidate(Some(interval));
        cfg.controller_context.as_mut().unwrap().history_laps = history;
        assert!(
            LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg).is_err()
        );
    }
    let mut cfg = candidate(Some(1));
    cfg.controller_context = None;
    assert!(LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg).is_err());
    for key in ["gemini_daily_limit", "provider_url", "show_popup"] {
        let mut cfg = serde_json::to_value(candidate(Some(1))).unwrap();
        cfg["consultation"][key] = serde_json::json!(20);
        assert!(serde_json::from_value::<LocalControlConfig>(cfg).is_err());
    }
}

#[test]
fn a_routine_consultation_does_not_consume_a_future_stop_review() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut cfg = candidate(Some(1));
    cfg.planned_stop_reviews = Some(PlannedStopReviewPolicy {
        schema_version: PlannedStopReviewVersion::V1,
    });
    let mut race = request();
    race.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value(serde_json::json!({
            "stints": [{"tire_id": "soft", "laps": 4}, {"tire_id": "medium", "laps": 1}],
            "pit_laps": [4]
        }))
        .unwrap(),
    );
    let mut session =
        LocalControlledRacingSession::start(race, &snapshot, timeline(), cfg).unwrap();
    let result = finish(&mut session, false);
    assert_eq!(result.player_pit_laps, [4]);
    let reviews = session
        .journal()
        .iter()
        .filter_map(|e| match e {
            JournalEntry::Observation(o) => Some((
                o.completed_laps,
                o.context.as_ref().unwrap().review_reasons.clone(),
            )),
            _ => None,
        })
        .collect::<Vec<_>>();
    use ConsultationReason::{PlannedStopReview, ScheduledCadence};
    assert_eq!(
        reviews,
        vec![
            (1, vec![ScheduledCadence]),
            (2, vec![ScheduledCadence, PlannedStopReview]),
            (3, vec![ScheduledCadence]),
            (4, vec![ScheduledCadence]),
        ]
    );
}
