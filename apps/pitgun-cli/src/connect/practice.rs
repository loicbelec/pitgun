//! A new planning request is its own read-only execution, before the FP starts.
use super::analyst::{artifact, validate_fields};
use anyhow::{ensure, Result};
use pitgun_connect::{Access, Adapter, Mission, Projection};
use pitgun_contract::SimulationObservationV1;
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};

const INPUT: &str = include_str!("practice-input.json");
const OUTPUT: &str = include_str!("practice-output.json");
const PROMPT: &str = "You are the Performance Analyst. Pick ONE listed adjustment and ONE tyre experiment. 'keep' leaves car settings alone; 'current' retains the tyre draft. Settings exclude fixed bonuses. Each adjustment lists only changed final values. For unspent points choose a full allocation first. For FP1 establish a baseline. FP2/FP3 prefer a single testable change or keep when evidence is insufficient. Use prior measurements only. Downforce and gearRatio use ticks 0..100; do not assume slider direction. deltaMs is player minus estimated rival time on the given section, never a lap gap. No invented targets, causes, guaranteed gains or race orders. Choose the metric to monitor in measure. Give a short English reason consistent with your selected change. Peak power loss is thermal derating in percent. The player confirms. Return JSON.";

fn practice_artifact(id: &str, schema: &str) -> Result<pitgun_contract::ArtifactIdentity> {
    let mut identity = artifact(id, schema)?;
    identity.version = "0.2.0".parse()?;
    Ok(identity)
}

pub(super) fn adapter() -> Result<Adapter> {
    Ok(Adapter::scoped(
        Mission {
            role: "performance-analyst".parse()?,
            operation: "practice-plan".parse()?,
            access: Access::Advice,
            input: practice_artifact("experiment.racing.practice-context", INPUT)?,
            output: practice_artifact("experiment.racing.practice-advice", OUTPUT)?,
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
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Section {
    start_m: u32,
    end_m: u32,
    delta_ms: i32,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lap {
    lap: u8,
    time_ms: u32,
    end_wear_bp: Option<u16>,
    #[serde(rename = "topKph")]
    top_kph: Option<u16>,
    comparison: Option<Section>,
    #[serde(rename = "peakEngineC")]
    peak_engine_c: Option<i16>,
    #[serde(rename = "peakPowerLossPct")]
    peak_power_loss_pct: Option<u8>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Previous {
    session: String,
    stints: Vec<Stint>,
    measured: Vec<Lap>,
    settings: Option<Settings>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Settings {
    aero: i16,
    chassis: i16,
    engine: i16,
    cooling: i16,
    downforce: u8,
    gear_ratio: u8,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Points {
    aero: i16,
    engine: i16,
    chassis: i16,
    cooling: i16,
}
impl Points {
    fn values(&self) -> [i16; 4] {
        [self.aero, self.engine, self.chassis, self.cooling]
    }
}
impl Settings {
    fn valid(&self, budget: i16) -> bool {
        let points = [self.aero, self.chassis, self.engine, self.cooling];
        self.downforce <= 100
            && self.gear_ratio <= 100
            && points.iter().all(|p| (0..=budget).contains(p))
            && points.iter().sum::<i16>() <= budget
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Adjustable {
    downforce: bool,
    gear_ratio: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Car {
    era: u8,
    budget: i16,
    bonus: Points,
    settings: Settings,
    adjustable: Adjustable,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    id: String,
    settings: Settings,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    car: Car,
    options: Vec<Choice>,
    track: String,
    session: String,
    draft: Vec<Stint>,
    previous: Vec<Previous>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    choice: String,
    adjustment: String,
    measure: String,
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
    let car = &plan.car;
    ensure!(
        (1..=7).contains(&car.era)
            && (0..=1000).contains(&car.budget)
            && car
                .bonus
                .values()
                .iter()
                .all(|v| (-1000..=1000).contains(v))
            && car.settings.valid(car.budget)
            && (1..=17).contains(&plan.options.len()),
        "Invalid practice car"
    );
    let original = serde_json::to_value(&car.settings)?;
    let mut adjustments = serde_json::Map::new();
    for option in &plan.options {
        let next = &option.settings;
        ensure!(
            (1..=32).contains(&option.id.len())
                && option
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphabetic() || b == b'_')
                && next.valid(car.budget)
                && (car.adjustable.downforce || next.downforce == car.settings.downforce)
                && (car.adjustable.gear_ratio || next.gear_ratio == car.settings.gear_ratio),
            "Invalid practice option"
        );
        let mut changed = serde_json::to_value(next)?;
        changed
            .as_object_mut()
            .unwrap()
            .retain(|k, v| original[k] != *v);
        ensure!(
            adjustments.insert(option.id.clone(), changed).is_none(),
            "Repeated adjustment"
        );
    }
    ensure!(
        adjustments.get("keep") == Some(&json!({})),
        "No unchanged setup"
    );
    let mut previous = Vec::new();
    let mut last = "";
    for p in &plan.previous {
        let laps = length(&p.stints)?;
        ensure!(
            matches!(p.session.as_str(), "FP1" | "FP2")
                && p.session.as_str() > last
                && p.session < plan.session
                && p.settings.as_ref().is_none_or(|s| s.valid(1000))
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
                    && l.end_wear_bp.is_none_or(|w| w <= 10000)
                    && l.peak_engine_c.is_none_or(|v| (-100..=1000).contains(&v))
                    && l.peak_power_loss_pct.is_none_or(|v| v <= 100)
                    && l.top_kph.is_none_or(|v| v <= 1000)
                    && l.comparison.as_ref().is_none_or(|c| c.start_m < c.end_m
                        && c.end_m <= 100000
                        && c.delta_ms.unsigned_abs() <= 3600000),
                "Invalid practice lap"
            );
            measured.push(json!({"lap":l.lap,"comparison":l.comparison,"topKph":l.top_kph,"peakEngineC":l.peak_engine_c,"peakPowerLossPct":l.peak_power_loss_pct,"seconds":f64::from(l.time_ms)/1000.0,
                "end_wear_percent":l.end_wear_bp.map(|w|f64::from(w)/100.0)}));
        }
        previous.push(json!({"session":p.session,"stints":p.stints,"settings":p.settings,"measured":measured}));
    }
    let mut format: Value = serde_json::from_str(OUTPUT)?;
    let experiments = format["$defs"]["experiments"]["const"].take();
    format.as_object_mut().unwrap().remove("$defs");
    format["properties"]["adjustment"] =
        json!({"type":"string","enum":adjustments.keys().collect::<Vec<_>>()});
    let context = json!({"session":plan.session,"track":plan.track,"draft":plan.draft,
        "previous":previous,"experiments":experiments,"car":car,"adjustments":adjustments});
    let constraints = format.clone();
    Ok(Projection::new(
        "pitgun.racing-practice-advice/v2",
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
            payload_schema: practice_artifact("experiment.racing.practice-context", INPUT).unwrap(),
            source_records: payload["previous"]
                .as_array()
                .unwrap()
                .iter()
                .map(|prior| {
                    pitgun_contract::Digest::from_bytes(
                        prior["session"].as_str().unwrap().as_bytes(),
                    )
                })
                .collect(),
        };
        serde_json::value::to_raw_value(&SimulationObservationV1::new(meta, payload).unwrap())
            .unwrap()
    }

    #[test]
    fn practice_examples_preserve_measurements_and_choices() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("practice.examples.json")).unwrap();
        assert_eq!(cases.len(), 3);
        for case in cases {
            let p = project(&sample(case["payload"].clone())).unwrap();
            let context: Value = serde_json::from_str(&p.context).unwrap();
            assert_eq!(context, case["context"]);
            assert_eq!(p.prompt_version, case["version"]);
            assert_eq!(
                pitgun_contract::Digest::from_bytes(p.instructions.as_bytes()).to_string(),
                case["instructions_digest"]
            );
            assert_eq!(
                pitgun_contract::canonical_json_digest(&p.format)
                    .unwrap()
                    .to_string(),
                case["format_digest"]
            );
        }
    }

    #[test]
    fn only_earlier_practice_measurements_and_listed_experiments() {
        adapter().unwrap();
        let stints = json!([{"compound":"MEDIUM","laps":5}]);
        let settings =
            json!({"aero":2,"engine":4,"chassis":3,"cooling":1,"downforce":50,"gearRatio":40});
        let mut data = json!({"car":{"era":2,"budget":10,"bonus":{"aero":1,"chassis":0,"cooling":0,"engine":2},
            "adjustable":{"downforce":false,"gearRatio":true},"settings":settings},
            "options":[{"id":"keep","settings":settings}],"session":"FP2","track":"BARCELONA","draft":stints,"previous":[
            {"session":"FP1","stints":stints,"settings":null,"measured":[{"peakEngineC":110,"peakPowerLossPct":5,"topKph":null,"comparison":null,"lap":4,"time_ms":96080,"end_wear_bp":720}]}]});
        let projection = project(&sample(data.clone())).unwrap();
        assert!(projection.context.contains("96.08") && projection.context.contains("7.2"));
        assert!(!projection.context.contains("execution_id"));
        assert!(projection.context.contains(r#""peakPowerLossPct":5"#));
        for (key, value) in [("downforce", 51), ("engine", 5), ("gearRatio", 101)] {
            let mut bad = data.clone();
            bad["options"][0]["settings"][key] = json!(value);
            assert!(project(&sample(bad)).is_err());
        }
        assert!(projection
            .output(r#"{"adjustment":"engine_to_cooling","measure":"pace","choice":"baseline","reason":"test"}"#)
            .is_err());
        let mut reply = json!({"adjustment":"keep","measure":"pace","choice":"degradation","reason":"Check how pace changes."});
        assert!(projection.output(&reply.to_string()).is_ok());
        reply["action"] = json!("pit");
        assert!(projection.output(&reply.to_string()).is_err());
        assert!(projection
            .output(r#"{"choice":"race","adjustment":"keep","reason":"test"}"#)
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
