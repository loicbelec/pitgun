//! A second embedding of the real Connect participant. This test controller
//! has no hosted modes, no model access and no dependency on the game.
use anyhow::{ensure, Result};
use clap::FromArgMatches;
use pitgun_connect::{Access, Adapter, ConnectArgs, Mission};
use pitgun_contract::{canonical_json_digest, ArtifactIdentity, SimulationObservationV1};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Measurement {
    line_kw: i32,
    threshold_kw: i32,
    discharge_limit_kw: u32,
    stored_wh: u32,
}

fn schema() -> Result<ArtifactIdentity> {
    let document: Value = serde_json::from_str(include_str!("measurement.json"))?;
    Ok(ArtifactIdentity {
        id: "experiment.ieee14.storage".parse()?,
        version: "0.1.0".parse()?,
        digest: canonical_json_digest(&document)?,
    })
}

fn measurement(raw: &RawValue) -> Result<Measurement> {
    let event: SimulationObservationV1<Measurement> = serde_json::from_str(raw.get())?;
    let m = event.payload();
    ensure!(
        event.metadata().stream_id.as_str() == "line-1-2"
            && event.metadata().observed_through_tick == 1
            && event.metadata().coverage.end_tick == 1
            && m.line_kw.unsigned_abs() <= 999_999
            && m.threshold_kw == 160_000
            && matches!(m.discharge_limit_kw, 0 | 15_000)
            && (1_000_000..=5_000_000).contains(&m.stored_wh),
        "Unsupported experiment measurement"
    );
    Ok(m.clone())
}

fn assess(raw: &RawValue) -> Result<Value> {
    let m = measurement(raw)?;
    Ok(json!({"above_threshold":m.line_kw > m.threshold_kw}))
}

fn decide(raw: &RawValue) -> Result<Value> {
    let m = measurement(raw)?;
    let discharge = if m.line_kw > m.threshold_kw {
        m.discharge_limit_kw
    } else {
        0
    };
    Ok(json!({"discharge_kw":discharge}))
}

fn adapters() -> Result<[Adapter; 2]> {
    let mission =
        |role: &str, operation: &str, access, id: &str, document: &str| -> Result<Mission> {
            Ok(Mission {
                role: role.parse()?,
                operation: operation.parse()?,
                access,
                input: schema()?,
                output: ArtifactIdentity {
                    id: id.parse()?,
                    version: "0.1.0".parse()?,
                    digest: canonical_json_digest(&serde_json::from_str::<Value>(document)?)?,
                },
            })
        };
    Ok([
        Adapter::scoped(
            mission(
                "analyst",
                "assess",
                Access::Advice,
                "experiment.ieee14.assessment",
                include_str!("assessment.json"),
            )?,
            None,
            Some(assess),
        ),
        Adapter::scoped(
            mission(
                "controller",
                "dispatch",
                Access::Propose,
                "experiment.ieee14.discharge",
                include_str!("discharge.json"),
            )?,
            None,
            Some(decide),
        ),
    ])
}

fn main() -> Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("Expected loopback assignment path"))?;
    let command = <ConnectArgs as clap::Args>::augment_args(clap::Command::new("grid-controller"));
    let flags = command.try_get_matches_from([
        std::ffi::OsString::from("grid-controller"),
        "--reference".into(),
        "--once".into(),
        "--config".into(),
        path,
    ])?;
    let args = ConnectArgs::from_arg_matches(&flags)?;
    pitgun_connect::run(args, &adapters()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pitgun_connect::{prepare, Request};
    fn fixture() -> Value {
        serde_json::from_str::<Value>(include_str!("record.json")).unwrap()["observation"].take()
    }
    fn answer(v: &Value, execution: &str) -> Result<Value> {
        let request = prepare(
            &[Adapter::observation(schema()?, None, Some(decide))],
            &serde_json::value::to_raw_value(v)?,
            &canonical_json_digest(v)?.to_string(),
            execution,
            false,
        )?;
        let Request::Reference(action) = request else {
            anyhow::bail!("Unexpected model")
        };
        Ok(action)
    }

    #[test]
    fn replay_observation_uses_only_the_allowed_discharge() {
        let mut v = fixture();
        let id = v["metadata"]["execution_id"].as_str().unwrap().to_string();
        assert_eq!(answer(&v, &id).unwrap(), json!({"discharge_kw":15000}));
        for (line, limit) in [(160_000, 15_000), (159_999, 15_000), (169_746, 0)] {
            v["payload"]["line_kw"] = json!(line);
            v["payload"]["discharge_limit_kw"] = json!(limit);
            v["payload_digest"] = json!(canonical_json_digest(&v["payload"]).unwrap());
            assert_eq!(answer(&v, &id).unwrap(), json!({"discharge_kw":0}));
        }
    }

    #[test]
    fn valid_outer_digest_cannot_hide_changed_schema_scope_or_payload() {
        let v = fixture();
        let id = v["metadata"]["execution_id"].as_str().unwrap();
        assert!(answer(&v, "wrong").is_err());
        for (field, bad) in [
            (
                "/metadata/payload_schema/digest",
                v["payload_digest"].clone(),
            ),
            ("/metadata/payload_schema/version", json!("1.0.0")),
            ("/metadata/payload_schema/id", json!("other")),
            ("/metadata/coverage/end_tick", json!(2)),
            ("/payload/line_kw", json!(123)),
        ] {
            let mut wrong = v.clone();
            *wrong.pointer_mut(field).unwrap() = bad;
            assert!(answer(&wrong, id).is_err());
        }
        let mut invalid = v.clone();
        invalid["payload"]["discharge_limit_kw"] = json!(30_000);
        invalid["payload_digest"] = json!(canonical_json_digest(&invalid["payload"]).unwrap());
        assert!(answer(&invalid, id).is_err());
        assert!(prepare(
            &[Adapter::observation(schema().unwrap(), None, Some(decide))],
            &serde_json::value::to_raw_value(&v).unwrap(),
            &canonical_json_digest(&v).unwrap().to_string(),
            id,
            true
        )
        .is_err());
    }
}
