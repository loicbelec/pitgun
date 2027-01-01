use super::*;
use crate::RacingCatalogSnapshot;
use crate::control_prototype::{
    tests::{applied, config, finish, observe, request, timeline},
    *,
};
use pitgun_contract::canonical_json_bytes;

#[test]
fn report_preserves_output_and_is_hidden_until_revealed() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    for split in [false, true] {
        let mut cfg = config();
        if split {
            cfg.service_windows = Some(ServiceWindowPolicy {
                schema_version: ServiceWindowVersion::V1,
                closing_margin_us: 5_000_000,
            });
        }
        let mut run =
            LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone())
                .unwrap();
        run.enable_race_report().unwrap();
        assert!(run.final_race_report(5).unwrap().is_none());
        let output = finish(&mut run, false);
        assert!(run.final_race_report(4).unwrap().is_none());
        assert!(run.final_race_report(6).is_err());
        assert!(run.enable_race_report().is_err());
        let report = run.final_race_report(5).unwrap().unwrap();
        assert_eq!(report, run.final_race_report(5).unwrap().unwrap());
        assert_eq!(
            report.finish.total_time_ms,
            output.standings[0].total_time_ms
        );
        assert_eq!(report.stops, 1);
        assert_eq!(report.stints.len(), 2);
        assert_eq!(
            (report.pace.comparable_laps, report.pace.excluded_laps),
            (2, 3)
        );
        assert_eq!(report.pace.first_ms.as_ref().unwrap().lap, 2);
        assert_eq!(report.pace.last_ms.as_ref().unwrap().lap, 5);
        let first = &report.stints[0];
        assert_eq!(
            (&*first.compound, first.from_lap, first.through_lap),
            ("soft", 1, 3)
        );
        assert_eq!(first.position_before_service, split.then_some(1));
        assert_eq!(first.service_ms, Some(run.session.pit_loss_ms));
        assert_eq!(
            first.in_lap_ms.unwrap() + report.total_service_ms,
            output.player_lap_times_ms[2]
        );
        assert!(first.last_end_wear_bp > first.first_end_wear_bp);
        assert_eq!(report.stints[1].compound, "medium");
        assert_eq!(report.decisions.applied as usize, applied(&run).len());
        assert_eq!(report.decisions.changed_stops, 0);
        assert!(report.to_bounded_json().unwrap().len() < MAX_REPORT_BYTES);
        let baseline = replay(request(), &snapshot, timeline(), cfg, &applied(&run)).unwrap();
        assert_eq!(
            canonical_json_bytes(&output).unwrap(),
            canonical_json_bytes(&baseline).unwrap()
        );
    }
}

#[test]
fn resume_rebuilds_same_compound_stop_without_counting_retries() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut cfg = config();
    cfg.service_windows = Some(ServiceWindowPolicy {
        schema_version: ServiceWindowVersion::V1,
        closing_margin_us: 5_000_000,
    });
    let start = || {
        let mut s =
            LocalControlledRacingSession::start(request(), &snapshot, timeline(), cfg.clone())
                .unwrap();
        s.enable_race_report().unwrap();
        s
    };
    let mut original = start();
    let first = observe(&mut original);
    assert!(original.session.service_pending);
    assert_eq!(original.report.as_ref().unwrap().pending.unwrap().lap, 2);
    assert_eq!(
        original.report.as_ref().unwrap().pace.bounds(),
        Some((1, 1))
    );
    let proposal = reference_proposal(&first, 1, "soft").unwrap();
    let receipt = original.propose(proposal.clone()).unwrap();
    assert_eq!(original.propose(proposal).unwrap(), receipt);
    let mut resumed = start();
    assert_eq!(observe(&mut resumed), first);
    assert_eq!(resumed.propose(receipt.proposal.clone()).unwrap(), receipt);
    let second = observe(&mut original);
    assert_eq!(observe(&mut resumed), second);
    let mut fallback = reference_proposal(&second, 0, "hard").unwrap();
    fallback.source = ProposalSource::Fallback {
        reason: FallbackReason::Timeout,
    };
    fallback.decision_at_us = Some(second.window.unwrap().deadline_at_us);
    for run in [&mut original, &mut resumed] {
        run.propose(fallback.clone()).unwrap();
        finish(run, false);
    }
    let report = original.final_race_report(5).unwrap().unwrap();
    assert_eq!(report, resumed.final_race_report(5).unwrap().unwrap());
    assert_eq!(report.stints[0].compound, report.stints[1].compound);
    assert_eq!(report.stints[0].through_lap, 2);
    assert_eq!(report.stints[0].pace.mean_ms, None);
    assert_eq!(report.stints[1].from_lap, 3);
    assert_eq!(report.decisions.applied, 3);
    assert_eq!(report.decisions.fallbacks, 1);
    assert_eq!(
        report.decisions.first_changes,
        vec![StopChange {
            observed_after_lap: 1,
            service_lap: 2
        }]
    );
}

#[test]
fn broken_coverage_never_blocks_the_solver_or_yields_a_partial_report() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut run =
        LocalControlledRacingSession::start(request(), &snapshot, timeline(), config()).unwrap();
    run.enable_race_report().unwrap();
    // Simulate a lost accumulator at the first observation.
    observe(&mut run);
    run.report = Some(Box::new(Collector::new()));
    let output = finish(&mut run, false);
    assert_eq!(output.standings[0].laps_completed, 5);
    assert_eq!(run.final_race_report(5), Err("invalid lap coverage"));
}

#[test]
fn earlier_performance_is_visible_even_if_final_three_laps_match() {
    let mut baseline = WindowStats::new(1);
    let mut slower = WindowStats::new(1);
    for lap in 1..=53 {
        baseline.push(lap, Reading::Value(90000.)).unwrap();
        slower
            .push(lap, Reading::Value(if lap == 6 { 93000. } else { 90000. }))
            .unwrap();
    }
    let (a, b) = (Pace::from(&baseline), Pace::from(&slower));
    assert_eq!(a.last_ms, b.last_ms);
    assert_ne!(a.mean_ms, b.mean_ms);
    assert_eq!(
        b.slowest_ms,
        Some(LapValue {
            lap: 6,
            value: 93000
        })
    );
}

#[test]
fn bounded_detail_retains_both_ends_and_counts_every_service() {
    let snapshot = RacingCatalogSnapshot::embedded_model_v3_fuel_contract().unwrap();
    let mut r = request();
    r.input.race.laps = 10;
    r.input.race.competitors[0].stint_strategy = Some(
        serde_json::from_value(serde_json::json!({
            "pit_laps":(1..10).collect::<Vec<_>>(),
            "stints":vec![serde_json::json!({"tire_id":"soft","laps":1});10]
        }))
        .unwrap(),
    );
    let mut cfg = config();
    cfg.decision_laps.clear();
    let mut run = LocalControlledRacingSession::start(r, &snapshot, timeline(), cfg).unwrap();
    run.enable_race_report().unwrap();
    let output = finish(&mut run, false);
    let report = run.final_race_report(10).unwrap().unwrap();
    assert!(run.journal().is_empty());
    assert_eq!(output.player_pit_laps.len(), 9);
    assert_eq!(report.stops, 9);
    assert_eq!(report.total_service_ms, 9 * run.session.pit_loss_ms);
    assert_eq!(report.omitted_stints, 2);
    assert_eq!(report.stints.len(), MAX_STINTS);
    assert_eq!(report.stints[0].from_lap, 1);
    assert_eq!(report.stints.last().unwrap().through_lap, 10);
    assert_eq!(report.pace.mean_ms, None);
    assert_eq!(report.pace.excluded_laps, 10);
    assert!(report.to_bounded_json().unwrap().len() < MAX_REPORT_BYTES);
    let mut oversized = report;
    oversized.stints[0].compound = "x".repeat(MAX_REPORT_BYTES);
    assert!(oversized.to_bounded_json().is_err());
}
