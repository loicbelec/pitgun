//! Same checks on native Rust and the WASM target. No wall clock or I/O.
use pitgun_contract::{
    ArtifactIdentity, Digest, LogicalClockV1, ObservationCoverageV1, ObservationMetadataV1,
    SimulationObservationV1,
    mission::{Access, FallbackReason, Grant, Mission},
};
use pitgun_runtime::decision::{Binding, DecisionError::*, DecisionWindow, Resolution};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test;

fn fixture() -> (Grant, SimulationObservationV1<u32>) {
    let identity = |id: &str| ArtifactIdentity {
        id: id.parse().unwrap(),
        version: "1.0.0".parse().unwrap(),
        digest: Digest::from_bytes(id.as_bytes()),
    };
    let grant = Grant {
        execution: "019b0000-0000-7000-8000-000000000001".parse().unwrap(),
        mission: Mission {
            role: "controller".parse().unwrap(),
            operation: "adjust".parse().unwrap(),
            access: Access::Propose,
            input: identity("measurement"),
            output: identity("setting"),
        },
    };
    let observation = SimulationObservationV1::new(
        ObservationMetadataV1 {
            execution_id: grant.execution,
            run_digest: Digest::from_bytes(b"input"),
            stream_id: "stream".parse().unwrap(),
            sequence: 2,
            clock: LogicalClockV1::new(0, 300_000_000, 1).unwrap(),
            observed_through_tick: 6,
            coverage: ObservationCoverageV1 {
                start_tick: 6,
                end_tick: 6,
            },
            payload_schema: grant.mission.input.clone(),
            source_records: vec![Digest::from_bytes(b"released")],
        },
        42u32,
    )
    .unwrap();
    (grant, observation)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn advice_and_unrelated_assignments_cannot_open_a_control_window() {
    let (grant, obs) = fixture();
    let mut wrong = grant.clone();
    wrong.mission.access = Access::Advice;
    assert!(wrong.covers(&obs)); // valid for advice only
    assert!(matches!(
        DecisionWindow::<i32>::scoped(&wrong, &obs, 10, 7),
        Err(NotAuthorized)
    ));
    wrong = grant.clone();
    wrong.execution = "019b0000-0000-7000-8000-000000000002".parse().unwrap();
    assert!(matches!(
        DecisionWindow::<i32>::scoped(&wrong, &obs, 10, 7),
        Err(NotAuthorized)
    ));
    wrong = grant.clone();
    wrong.mission.input.digest = Digest::from_bytes(b"another schema");
    assert!(matches!(
        DecisionWindow::<i32>::scoped(&wrong, &obs, 10, 7),
        Err(NotAuthorized)
    ));
    for (budget, effect) in [(0, 7), (10, 6), (10, 5)] {
        assert!(matches!(
            DecisionWindow::<i32>::scoped(&grant, &obs, budget, effect),
            Err(InvalidWindow)
        ));
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn only_the_full_request_binds_and_rejection_does_not_consume_the_slot() {
    let (grant, obs) = fixture();
    let mut window = DecisionWindow::scoped(&grant, &obs, 10_000, 7).unwrap();
    let digest = obs.digest().unwrap();
    let mut wrong = grant.clone();
    wrong.mission.output.digest = Digest::from_bytes(b"changed");
    for binding in [
        Binding::Host(digest),
        Binding::Scoped {
            grant: &wrong,
            observation: digest,
        },
        Binding::Scoped {
            grant: &grant,
            observation: obs.payload_digest(),
        },
    ] {
        assert_eq!(
            window.propose(binding, 1, 1, |_| panic!("wrong scope")),
            Err(WrongBinding)
        );
    }
    let ok = Binding::Scoped {
        grant: &grant,
        observation: digest,
    };
    let permitted = |n: &u32| *n <= 10;
    assert_eq!(window.propose(ok, 10_000, 3, permitted), Err(OutsideWindow));
    assert_eq!(window.propose(ok, 8, 11, permitted), Err(InvalidAction));
    assert_eq!(window.take_effect(7), Err(Unresolved));
    window.propose(ok, 9_999, 3, permitted).unwrap();
    assert_eq!(
        window.propose(ok, 9_999, 3, permitted),
        Err(AlreadyResolved)
    );
    assert_eq!(
        window.fallback(ok, 10_000, FallbackReason::Timeout),
        Err(AlreadyResolved)
    );
    for tick in [6, 8] {
        assert_eq!(window.take_effect(tick), Err(WrongEffectTick));
    }

    // Resume from the recorded prefix. Neither the controller nor a clock is consulted.
    let saved = window.pending().unwrap().clone();
    let mut resumed = DecisionWindow::scoped(&grant, &obs, 10_000, 7).unwrap();
    assert_eq!(
        resumed.restore(ok, saved.clone(), |_| false),
        Err(InvalidAction)
    );
    resumed.restore(ok, saved.clone(), permitted).unwrap();
    assert_eq!(window.take_effect(7).unwrap(), saved);
    assert_eq!(resumed.take_effect(7).unwrap(), saved);
    assert_eq!(resumed.take_effect(7), Err(AlreadyReleased));
    assert!(resumed.pending().is_none());
    assert_eq!(resumed.restore(ok, saved, permitted), Err(AlreadyResolved));
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn timeout_is_a_host_outcome_not_a_late_action() {
    use FallbackReason::*;
    let digest = Digest::from_bytes(b"host observation");
    let key = Binding::Host(digest);
    for (open, close, effect) in [(4, 4, 8), (5, 4, 8), (1, 9, 8)] {
        assert!(matches!(
            DecisionWindow::<u32>::host(digest, open, close, effect),
            Err(InvalidWindow)
        ));
    }
    let open = || DecisionWindow::<u32>::host(digest, 10, 20, 20).unwrap();
    let mut window = open();
    assert_eq!(window.propose(key, 9, 1, |_| true), Err(OutsideWindow));
    assert_eq!(window.propose(key, 20, 1, |_| true), Err(OutsideWindow));
    assert_eq!(
        window.fallback(key, 20, InvalidResponse),
        Err(OutsideWindow)
    );
    assert_eq!(window.fallback(key, 19, Timeout), Err(OutsideWindow));
    assert_eq!(window.fallback(key, 21, Timeout), Err(OutsideWindow));
    window.fallback(key, 20, Timeout).unwrap();
    let mut resumed = open();
    resumed
        .restore(key, window.pending().unwrap().clone(), |_| {
            panic!("no participant")
        })
        .unwrap();
    assert_eq!(
        resumed.take_effect(20),
        Ok(Resolution::Fallback {
            at: 20,
            reason: Timeout
        })
    );
    assert_eq!(resumed.take_effect(20), Err(AlreadyReleased));
    open().propose(key, 10, 1, |_| true).unwrap();
    open().fallback(key, 10, ProviderUnavailable).unwrap();
}
