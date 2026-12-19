//! A new planning request is its own read-only execution, before the FP starts.
use super::analyst::{artifact, validate_fields};
use anyhow::{ensure, Result};
use pitgun_connect::{Access, Adapter, Mission, Projection};
use pitgun_contract::SimulationObservationV1;
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};

const INPUT: &str = include_str!("practice-input.json");
const OUTPUT: &str = include_str!("practice-output.json");
const PROMPT: &str = "You are the Performance Analyst. Choose one listed free practice experiment. For FP1 establish a reference, for FP2 check race pace or wear, for FP3 test short-run pace. Use only supplied earlier runs. If the draft already fits, you may keep it. Give one brief English sentence explaining what to measure. Never claim a result, change settings or give race orders. The player decides whether to apply. Return JSON.";

pub(super) fn adapter() -> Result<Adapter> {
    Ok(Adapter::scoped(
        Mission {
            role: "performance-analyst".parse()?,
            operation: "practice-plan".parse()?,
            access: Access::Advice,
            input: artifact("experiment.racing.practice-context", INPUT)?,
            output: artifact("experiment.racing.practice-advice", OUTPUT)?,
        },
        Some(project),
        None,
    ))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stint {
    compound: String,
    laps: u8,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lap {
    lap: u8,
    time_ms: u32,
    end_wear_bp: Option<u16>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Previous {
    session: String,
    stints: Vec<Stint>,
    measured: Vec<Lap>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    track: String,
    session: String,
    draft: Vec<Stint>,
    previous: Vec<Previous>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    choice: String,
    reason: String,
}

fn length(stints: &[Stint]) -> Result<u16> {
    ensure!(
        (1..=3).contains(&stints.len())
            && stints
                .iter()
                .all(|s| matches!(s.compound.as_str(), "SOFT" | "MEDIUM" | "HARD") && s.laps > 0),
        "Invalid stint"
    );
    let total = stints.iter().map(|s| u16::from(s.laps)).sum::<u16>();
    ensure!(total <= 20, "Invalid practice length");
    Ok(total)
}

fn project(raw: &RawValue) -> Result<Projection> {
    let event: SimulationObservationV1<Plan> = serde_json::from_str(raw.get())?;
    let m = event.metadata();
    let plan = event.payload();
    ensure!(
        m.stream_id.as_str() == "practice-plan"
            && m.sequence == 0
            && m.observed_through_tick == 0
            && m.source_records.len() == plan.previous.len()
            && plan.previous.len() <= 2
            && matches!(plan.session.as_str(), "FP1" | "FP2" | "FP3")
            && (1..=80).contains(&plan.track.len())
            && plan
                .track
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Invalid practice request"
    );
    length(&plan.draft)?;
    let mut previous = Vec::new();
    let mut last = "";
    for p in &plan.previous {
        let laps = length(&p.stints)?;
        ensure!(
            matches!(p.session.as_str(), "FP1" | "FP2")
                && p.session.as_str() > last
                && p.session < plan.session
                && p.measured.len() <= 3
                && p.measured.windows(2).all(|w| w[0].lap < w[1].lap),
            "Unordered practices or laps"
        );
        last = &p.session;
        let mut measured = Vec::new();
        for l in &p.measured {
            ensure!(
                (1..=laps).contains(&u16::from(l.lap))
                    && (1..=3600000).contains(&l.time_ms)
                    && l.end_wear_bp.is_none_or(|w| w <= 10000),
                "Invalid practice lap"
            );
            measured.push(json!({"lap":l.lap,"seconds":f64::from(l.time_ms)/1000.0,
                "end_wear_percent":l.end_wear_bp.map(|w|f64::from(w)/100.0)}));
        }
        previous.push(json!({"session":p.session,"stints":p.stints,"measured":measured}));
    }
    let mut format: Value = serde_json::from_str(OUTPUT)?;
    let experiments = format["$defs"]["experiments"]["const"].take();
    format.as_object_mut().unwrap().remove("$defs");
    let context = json!({"session":plan.session,"track":plan.track,"draft":plan.draft,
        "previous":previous,"experiments":experiments});
    let constraints = format.clone();
    Ok(Projection::new(
        "pitgun.racing-practice-advice/v1",
        serde_json::to_string(&context)?,
        PROMPT.into(),
        format,
        move |text| {
            let reply: Suggestion = serde_json::from_str(text)?;
            validate_fields(serde_json::to_value(reply)?, &constraints)
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(payload: Value) -> Box<RawValue> {
        let meta = pitgun_contract::ObservationMetadataV1 {
            execution_id: "019b0000-0000-7000-8000-000000000001".parse().unwrap(),
            run_digest: pitgun_contract::Digest::from_bytes(b"career"),
            stream_id: "practice-plan".parse().unwrap(),
            sequence: 0,
            clock: pitgun_contract::LogicalClockV1::new(0, 1, 1).unwrap(),
            observed_through_tick: 0,
            coverage: pitgun_contract::ObservationCoverageV1 {
                start_tick: 0,
                end_tick: 0,
            },
            payload_schema: artifact("experiment.racing.practice-context", INPUT).unwrap(),
            source_records: vec![pitgun_contract::Digest::from_bytes(b"FP1")],
        };
        serde_json::value::to_raw_value(&SimulationObservationV1::new(meta, payload).unwrap())
            .unwrap()
    }

    #[test]
    fn only_earlier_practice_measurements_and_listed_experiments() {
        adapter().unwrap();
        let stints = json!([{"compound":"MEDIUM","laps":5}]);
        let mut data = json!({"session":"FP2","track":"BARCELONA","draft":stints,"previous":[
            {"session":"FP1","stints":stints,"measured":[{"lap":4,"time_ms":96080,"end_wear_bp":720}]}]});
        let projection = project(&sample(data.clone())).unwrap();
        assert!(projection.context.contains("96.08") && projection.context.contains("7.2"));
        assert!(!projection.context.contains("execution_id"));
        let mut reply = json!({"choice":"degradation","reason":"Check how pace changes."});
        assert!(projection.output(&reply.to_string()).is_ok());
        reply["action"] = json!("pit");
        assert!(projection.output(&reply.to_string()).is_err());
        assert!(projection
            .output(r#"{"choice":"race","reason":"test"}"#)
            .is_err());
        for session in ["FP1", "RACE"] {
            data["session"] = json!(session);
            assert!(project(&sample(data.clone())).is_err());
        }
        data["session"] = json!("FP2");
        data["previous"][0]["measured"][0]["lap"] = json!(6);
        assert!(project(&sample(data)).is_err());
    }
}
