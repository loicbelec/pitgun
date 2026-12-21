//! Experimental Racing composition only. The participant never receives a
//! strategy tool for this assignment, even if the same model also drives.
use anyhow::{ensure, Result};
use pitgun_connect::{Access, Adapter, Mission, Projection};
use pitgun_contract::{canonical_json_digest, ArtifactIdentity, SimulationObservationV1};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};

mod performance;
const INPUT: &str = include_str!("analyst-input.json");
const OUTPUT: &str = include_str!("analyst-output.json");
const LIVE_OUTPUT: &str = include_str!("trackside-output.json");
const LIVE_PROMPT: &str = "You are the Trackside Engineer during an ongoing session. The event began on trigger_lap and was still active at the last crossing. Both laps may be affected. Explain what to monitor in relation to the event. The event does not establish the cause of a lap-time change. Use only these two revealed laps. Select one focus: pace (lap time), speed (peak speed), or wear (wear used per lap when available). Wear used is the percentage points lost within each lap. Compare only adjacent laps. A rising cumulative counter alone is not evidence of faster degradation. The display adds exact figures, so use no numbers in your text. Write concise English. In watch, name one thing to monitor on the next lap. State a tentative hypothesis, how to check it and a limitation. Equal readings cannot identify a cause. No prediction, pit instruction, setup change or race order. No opponent or fuel information is available. Return JSON.";
const PROMPT: &str = "You are the Performance Analyst reviewing a completed session. Use only the supplied measurements. Write concise English. Compare lap times in seconds or quote the only lap. Give a tentative hypothesis. Suggest an A/B test of one control, measuring a delta under matched conditions. Do not infer which direction is faster or prescribe numeric settings. If times are identical, acknowledge that the data does not isolate a cause. State one limitation. Opponent setups, fuel loads and tyre history are unknown. Never invent missing evidence, issue race orders or promise gains. One short sentence per field. Return JSON.";

pub(super) fn artifact(id: &str, schema: &str) -> Result<ArtifactIdentity> {
    Ok(ArtifactIdentity {
        id: id.parse()?,
        version: "0.1.0".parse()?,
        digest: canonical_json_digest(&serde_json::from_str::<Value>(schema)?)?,
    })
}
pub(super) fn adapter() -> Result<Adapter> {
    Ok(Adapter::scoped(
        Mission {
            role: "performance-analyst".parse()?,
            operation: "post-session".parse()?,
            access: Access::Advice,
            input: artifact("experiment.racing.session-summary", INPUT)?,
            output: artifact("experiment.racing.session-advice", OUTPUT)?,
        },
        Some(project),
        None,
    ))
}

fn performance_input() -> Result<ArtifactIdentity> {
    let mut input = artifact(
        "experiment.racing.session-summary",
        include_str!("performance-input.json"),
    )?;
    input.version = "0.3.0".parse()?;
    Ok(input)
}

pub(super) fn performance_adapter() -> Result<Adapter> {
    let input = performance_input()?;
    Ok(Adapter::scoped(
        Mission {
            role: "performance-analyst".parse()?,
            operation: "post-session".parse()?,
            access: Access::Advice,
            input,
            output: artifact("experiment.racing.session-advice", OUTPUT)?,
        },
        Some(project_performance),
        None,
    ))
}

fn trackside_input() -> Result<ArtifactIdentity> {
    let mut input = artifact(
        "experiment.racing.trackside-context",
        include_str!("trackside-input.json"),
    )?;
    input.version = "0.2.0".parse()?;
    Ok(input)
}

pub(super) fn trackside_adapter() -> Result<Adapter> {
    Ok(Adapter::scoped(
        Mission {
            role: "trackside-engineer".parse()?,
            operation: "live-review".parse()?,
            access: Access::Advice,
            input: trackside_input()?,
            output: artifact("experiment.racing.trackside-advice", LIVE_OUTPUT)?,
        },
        Some(project_live),
        None,
    ))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lap {
    lap: u16,
    time_ms: u32,
    max_speed_kph: u16,
    end_wear_bp: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wear_used_bp: Option<u16>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    aero_points: u16,
    engine_points: u16,
    chassis_points: u16,
    cooling_points: u16,
    downforce_permille: u16,
    gear_ratio_permille: u16,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Summary {
    track: String,
    session: String,
    setup: Setup,
    laps: Vec<Lap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    performance: Option<performance::Facts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trigger_lap: Option<u16>,
}

fn project(raw: &RawValue) -> Result<Projection> {
    projection(raw, false, false)
}
fn project_live(raw: &RawValue) -> Result<Projection> {
    projection(raw, true, false)
}
fn project_performance(raw: &RawValue) -> Result<Projection> {
    projection(raw, false, true)
}
fn projection(raw: &RawValue, live: bool, enriched: bool) -> Result<Projection> {
    let event: SimulationObservationV1<Summary> = serde_json::from_str(raw.get())?;
    let m = event.metadata();
    let s = event.payload();
    ensure!(
        live == s.trigger.is_some()
            && live == s.trigger_lap.is_some()
            && enriched == s.performance.is_some()
            && m.payload_schema
                == if live {
                    trackside_input()?
                } else if enriched {
                    performance_input()?
                } else {
                    artifact("experiment.racing.session-summary", INPUT)?
                },
        "Unexpected performance contract"
    );
    let setup = &s.setup;
    if live {
        ensure!(
            s.laps.len() == 2
                && s.laps[1].lap >= 2
                && m.stream_id.as_str() == "trackside-events-v3"
                && matches!(
                    s.trigger.as_deref(),
                    Some("engine_derating" | "tyres_hot" | "tyres_cold")
                )
                && (s.trigger_lap == Some(s.laps[1].lap)
                    || (s.laps[0].lap == 1 && s.trigger_lap == Some(1)))
                && s.laps[1].lap <= 128
                && s.laps[0].lap == s.laps[1].lap - 1
                && m.sequence == u64::from(s.laps[1].lap - 1),
            "Unexpected live event"
        );
    } else {
        ensure!(
            m.stream_id.as_str() == "post-session" && m.sequence == 0,
            "Expected post-session observation"
        );
    }
    ensure!(
        m.coverage.end_tick == m.observed_through_tick
            && m.coverage.start_tick < m.coverage.end_tick
            && (1..=80).contains(&s.track.len())
            && s.track
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && matches!(s.session.as_str(), "FP1" | "FP2" | "FP3" | "RACE")
            && [
                setup.aero_points,
                setup.engine_points,
                setup.chassis_points,
                setup.cooling_points,
                setup.downforce_permille,
                setup.gear_ratio_permille
            ]
            .iter()
            .all(|v| *v <= 1000)
            && (1..=2).contains(&s.laps.len())
            && s.laps.windows(2).all(|p| p[0].lap < p[1].lap),
        "Invalid session summary"
    );
    let mut laps = Vec::new();
    for l in &s.laps {
        ensure!(
            (1..=1000).contains(&l.lap)
                && (1..=3600000).contains(&l.time_ms)
                && l.max_speed_kph <= 1000
                && l.end_wear_bp.is_none_or(|v| v <= 10000)
                && l.wear_used_bp.is_none_or(
                    |used| (live || enriched) && l.end_wear_bp.is_some_and(|end| used <= end)
                ),
            "Invalid lap"
        );
        let mut row = json!({"lap":l.lap, "seconds":f64::from(l.time_ms)/1000.0,"max_speed_kph":l.max_speed_kph});
        if live || enriched {
            row["wear_used_pp"] = json!(l.wear_used_bp.map(|v| f64::from(v) / 100.0));
        } else {
            row["end_wear_percent"] = json!(l.end_wear_bp.map(|v| f64::from(v) / 100.0));
        }
        laps.push(row);
    }
    let mut context = json!({"track":s.track,"session":s.session,"laps":laps,"setup":{
        "aero_points":setup.aero_points, "engine_points":setup.engine_points,
        "chassis_points":setup.chassis_points,"cooling_points":setup.cooling_points,
        "downforce_slider":f64::from(setup.downforce_permille)/1000.0,
        "gear_ratio_slider":f64::from(setup.gear_ratio_permille)/1000.0,
    }});
    if live {
        context["trigger"] = json!(s.trigger);
        context["trigger_lap"] = json!(s.trigger_lap);
        let wear = s.laps.iter().all(|l| l.wear_used_bp.is_some());
        let mut format: Value = serde_json::from_str(LIVE_OUTPUT)?;
        if !wear {
            format["properties"]["focus"]["enum"] = json!(["pace", "speed"]);
        }
        let constraints = format.clone();
        return Ok(Projection::new(
            "pitgun.racing-trackside-advice/v3",
            serde_json::to_string(&context)?,
            LIVE_PROMPT.into(),
            format,
            move |text| {
                let reply: LiveAdvice = serde_json::from_str(text)?;
                validate_fields(serde_json::to_value(reply)?, &constraints)
            },
        ));
    }
    let (version, instructions) = if let Some(facts) = &s.performance {
        context["performance"] = facts.project(&s.laps)?;
        ("pitgun.racing-session-advice/v3", facts.instructions())
    } else {
        ("pitgun.racing-session-advice/v1", PROMPT.to_owned())
    };
    Ok(Projection::new(
        version,
        serde_json::to_string(&context)?,
        instructions,
        serde_json::from_str(OUTPUT)?,
        decode,
    ))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Advice {
    title: String,
    observation: String,
    hypothesis: String,
    control: String,
    follow_up: String,
    limitation: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LiveAdvice {
    focus: String,
    watch: String,
    hypothesis: String,
    follow_up: String,
    limitation: String,
}

fn decode(text: &str) -> Result<Value> {
    let answer: Advice = serde_json::from_str(text)?;
    let schema: Value = serde_json::from_str(OUTPUT)?;
    validate_fields(serde_json::to_value(answer)?, &schema)
}
pub(super) fn validate_fields(note: Value, schema: &Value) -> Result<Value> {
    for (field, rule) in schema["properties"].as_object().unwrap() {
        let s = note[field].as_str().unwrap_or_default();
        ensure!(
            !s.trim().is_empty()
                && !s.chars().any(char::is_control)
                && rule["maxLength"]
                    .as_u64()
                    .is_none_or(|max| s.encode_utf16().count() <= max as usize)
                && rule["enum"]
                    .as_array()
                    .is_none_or(|choices| choices.contains(&note[field])),
            "Invalid advice"
        );
    }
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(stream: &str, lap: u16, sequence: u64) -> Box<RawValue> {
        sample_session(stream, lap, sequence, "FP1")
    }
    fn sample_session(stream: &str, lap: u16, sequence: u64, session: &str) -> Box<RawValue> {
        let meta = pitgun_contract::ObservationMetadataV1 {
            execution_id: "019b0000-0000-7000-8000-000000000001".parse().unwrap(),
            run_digest: pitgun_contract::Digest::from_bytes(b"career"),
            stream_id: stream.parse().unwrap(),
            sequence,
            clock: pitgun_contract::LogicalClockV1::new(0, 1, 1).unwrap(),
            observed_through_tick: 120000000,
            coverage: pitgun_contract::ObservationCoverageV1 {
                start_tick: 0,
                end_tick: 120000000,
            },
            payload_schema: artifact("experiment.racing.session-summary", INPUT).unwrap(),
            source_records: vec![],
        };
        let payload = json!({"track":"BARCELONA","session":session,
            "setup":{"aero_points":2,"engine_points":7,"chassis_points":4,"cooling_points":1,
            "downforce_permille":500,"gear_ratio_permille":740},
            "laps":[{"lap":lap-1,"time_ms":80001,"max_speed_kph":250,"end_wear_bp":null},
            {"lap":lap,"time_ms":81000,"max_speed_kph":251,"end_wear_bp":3000}]});
        serde_json::value::to_raw_value(&SimulationObservationV1::new(meta, payload).unwrap())
            .unwrap()
    }

    #[test]
    fn published_examples_match_the_model_input() {
        let examples: Vec<Value> =
            serde_json::from_str(include_str!("analyst/session.examples.json")).unwrap();
        assert_eq!(examples.len(), 5);
        for case in examples {
            let live = case["version"] == "pitgun.racing-trackside-advice/v3";
            let stream = if live {
                "trackside-events-v3"
            } else {
                "post-session"
            };
            let base = sample(stream, 3, if live { 2 } else { 0 });
            let base: SimulationObservationV1<Value> = serde_json::from_str(base.get()).unwrap();
            let mut meta = base.metadata().clone();
            let mut format: Value =
                serde_json::from_str(if live { LIVE_OUTPUT } else { OUTPUT }).unwrap();
            if live {
                meta.payload_schema = trackside_input().unwrap();
            }
            if !live {
                meta.payload_schema = performance_input().unwrap();
            } else if case["context"]["laps"]
                .as_array()
                .unwrap()
                .iter()
                .any(|lap| lap["wear_used_pp"].is_null())
            {
                format["properties"]["focus"]["enum"] = json!(["pace", "speed"]);
            }
            let observation = SimulationObservationV1::new(meta, case["payload"].clone()).unwrap();
            let raw = serde_json::value::to_raw_value(&observation).unwrap();
            let projection = if live {
                project_live(&raw)
            } else {
                project_performance(&raw)
            }
            .unwrap();
            let context: Value = serde_json::from_str(&projection.context).unwrap();
            assert_eq!(context, case["context"]);
            assert_eq!(projection.instructions, case["instructions"]);
            assert_eq!(projection.prompt_version, case["version"]);
            assert_eq!(projection.format, format);
        }
    }

    #[test]
    fn enrichment_is_versioned_bounded_and_advisory() {
        let old = sample("post-session", 3, 0);
        assert!(project(&old).is_ok());
        assert!(project_performance(&old).is_err());
        let base: SimulationObservationV1<Value> = serde_json::from_str(old.get()).unwrap();
        let mut meta = base.metadata().clone();
        let mut payload = base.payload().clone();
        payload["performance"] = json!({"era":3,"installed":"v8_1970","peak_loss_bp":[null,325],
            "hq_check":"e3_turbocharger","straight":{"start_m":200,"end_m":800,
            "times":[{"player_ms":13935,"rival_ms":9114},{"player_ms":13935,"rival_ms":9114}]}});
        let raw = |meta, p: &Value| {
            serde_json::value::to_raw_value(&SimulationObservationV1::new(meta, p.clone()).unwrap())
                .unwrap()
        };
        assert!(project_performance(&raw(meta.clone(), &payload)).is_err());
        meta.payload_schema = performance_input().unwrap();
        let enriched = raw(meta.clone(), &payload);
        assert!(project(&enriched).is_err());
        assert!(project_live(&enriched).is_err());
        let result = project_performance(&enriched).unwrap();
        let context: Value = serde_json::from_str(&result.context).unwrap();
        let facts = &context["performance"];
        assert_eq!(
            facts["peak_thermal_power_loss_pct_by_lap"],
            json!([null, 3.25])
        );
        assert_eq!(facts["straight"]["times"][0]["gap_s"], 4.821);
        assert_eq!(
            facts["straight"]["times"][0]["player_relative_to_estimate"],
            "slower"
        );
        assert_eq!(facts["player_uninstalled_HQ_option"], "Turbocharger");
        assert!(!result.context.contains("019b0000"));
        for (key, bad) in [
            ("installed", json!("v6t")),
            ("peak_loss_bp", json!([0, 10001])),
            ("straight", Value::Null),
            ("hq_check", json!("buy")),
            ("unexpected", json!("private")),
        ] {
            let mut invalid = payload.clone();
            invalid["performance"][key] = bad;
            assert!(project_performance(&raw(meta.clone(), &invalid)).is_err());
        }
    }

    #[test]
    fn live_and_final_streams_cannot_substitute_for_each_other() {
        trackside_adapter().unwrap();
        let review = |kind: &str, sequence, session, lap, onset: u16| {
            let base = sample_session("trackside-events-v3", lap, sequence, session);
            let base: SimulationObservationV1<Value> = serde_json::from_str(base.get()).unwrap();
            let mut meta = base.metadata().clone();
            meta.payload_schema = trackside_input().unwrap();
            let mut facts = base.payload().clone();
            facts["trigger"] = json!(kind);
            facts["trigger_lap"] = json!(onset);
            serde_json::value::to_raw_value(&SimulationObservationV1::new(meta, facts).unwrap())
                .unwrap()
        };
        let opening = review("engine_derating", 1, "FP1", 2, 1);
        let context: Value =
            serde_json::from_str(&project_live(&opening).unwrap().context).unwrap();
        assert_eq!(context["trigger_lap"], 1);
        assert!(project_live(&review("engine_derating", 2, "FP1", 3, 2)).is_err());
        let event = |kind, sequence, session| review(kind, sequence, session, 3, 3);
        let raw = event("engine_derating", 2, "FP1");
        assert!(project(&raw).is_err());
        assert!(project_live(&sample("trackside", 5, 1)).is_err());
        assert!(project_live(&sample("post-session", 2, 0)).is_err());
        assert!(project_live(&event("tyres_hot", 2, "RACE")).is_ok());
        assert!(project_live(&event("tyres_cold", 1, "RACE")).is_err());
        assert!(project_live(&event("checkpoint", 2, "RACE")).is_err());
        let live = project_live(&raw).unwrap();
        assert!(!live.context.contains("019b0000"));
        let mut note = json!({"focus":"pace","watch":"Compare sector times.","hypothesis":"Traffic may vary.",
          "followUp":"Check the next lap.","limitation":"Rival setup unknown."});
        assert!(live.output(&note.to_string()).is_ok());
        note["control"] = json!("gear ratio");
        assert!(live.output(&note.to_string()).is_err());
        note.as_object_mut().unwrap().remove("control");
        note["focus"] = json!("wear");
        assert!(live.output(&note.to_string()).is_err());
    }

    #[test]
    fn advice_cannot_carry_orders_or_unlisted_controls() {
        adapter().unwrap();
        let mut note = json!({"title":"Pace","observation":"Lap 2 took 81 s.","hypothesis":"Possibly gearing.",
            "control":"gear ratio","followUp":"Compare speeds.","limitation":"Fuel unknown."});
        assert!(decode(&note.to_string()).is_ok());
        note["action"] = json!("pit_next_lap");
        assert!(decode(&note.to_string()).is_err());
        note.as_object_mut().unwrap().remove("action");
        note["control"] = json!("tyre wear");
        assert!(decode(&note.to_string()).is_err());
        assert!(decode(
            &note
                .to_string()
                .replace("tyre wear", "gear ratio")
                .replace("Pace", " ")
        )
        .is_err());
    }
}
