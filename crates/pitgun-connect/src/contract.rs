//! A fixed application allowlist. An observation identifies data, never
//! permission to consult a model or an executable to fetch from a catalog.
use anyhow::{anyhow, ensure, Result};
pub(crate) use pitgun_contract::mission::Grant;
pub use pitgun_contract::mission::{Access, Mission};
use pitgun_contract::{canonicalize_json_str, ArtifactIdentity, Digest, SimulationObservationV1};
use serde_json::{value::RawValue, Value};

type Decoder = Box<dyn Fn(&str) -> Result<Value>>;
type Project = fn(&RawValue) -> Result<Projection>;
type Reference = fn(&RawValue) -> Result<Value>;

/// Only these fields enter the provider adapter. The validator captures
/// the allowed answers for this observation, without seeing the MCP grant.
pub struct Projection {
    pub prompt_version: &'static str,
    pub context: String,
    pub instructions: String,
    pub format: Value,
    decode: Decoder,
}
impl Projection {
    pub fn new(
        prompt_version: &'static str,
        context: String,
        instructions: String,
        format: Value,
        decode: impl Fn(&str) -> Result<Value> + 'static,
    ) -> Self {
        Self {
            prompt_version,
            context,
            instructions,
            format,
            decode: Box::new(decode),
        }
    }
    pub fn output(&self, text: &str) -> Result<Value> {
        (self.decode)(text)
    }
}

enum Selector {
    Scoped(Box<Mission>),
    Legacy(&'static str),
    Payload(ArtifactIdentity),
}
pub struct Adapter {
    selector: Selector,
    project: Option<Project>,
    reference: Option<Reference>,
}
impl Adapter {
    /// Only eligible for the matching scoped assignment. No v0 fallback.
    pub fn scoped(
        mission: Mission,
        project: Option<Project>,
        reference: Option<Reference>,
    ) -> Self {
        Self {
            selector: Selector::Scoped(Box::new(mission)),
            project,
            reference,
        }
    }

    /// Compatibility for standalone observations with an exact version tag.
    pub const fn legacy(
        version: &'static str,
        project: Option<Project>,
        reference: Option<Reference>,
    ) -> Self {
        Self {
            selector: Selector::Legacy(version),
            project,
            reference,
        }
    }
    /// Bind a typed observation to a pinned schema. Callbacks receive the
    /// validated envelope and must enforce domain constraints.
    pub fn observation(
        schema: ArtifactIdentity,
        project: Option<Project>,
        reference: Option<Reference>,
    ) -> Self {
        Self {
            selector: Selector::Payload(schema),
            project,
            reference,
        }
    }
}

pub enum Request {
    Model(Projection),
    Reference(Value),
}

/// Validate the private assignment before opening the transport or warming a model.
pub(crate) fn scoped_adapter<'a>(
    adapters: &'a [Adapter],
    mission: &Mission,
    model: bool,
) -> Result<&'a Adapter> {
    let mut matches = adapters
        .iter()
        .filter(|a| matches!(&a.selector, Selector::Scoped(m) if m.as_ref() == mission));
    let adapter = matches
        .next()
        .ok_or_else(|| anyhow!("Unsupported mission"))?;
    ensure!(matches.next().is_none(), "Ambiguous mission");
    ensure!(
        if model {
            adapter.project.is_some()
        } else {
            adapter.reference.is_some()
        },
        "Unsupported mission participant"
    );
    Ok(adapter)
}

/// Compatibility entry point for jobs without a mission.
pub fn prepare(
    adapters: &[Adapter],
    raw: &RawValue,
    expected: &str,
    execution: &str,
    model: bool,
) -> Result<Request> {
    prepare_job(adapters, raw, expected, execution, model, None)
}

pub(crate) fn prepare_job(
    adapters: &[Adapter],
    raw: &RawValue,
    expected: &str,
    execution: &str,
    model: bool,
    grant: Option<&Grant>,
) -> Result<Request> {
    let bytes =
        canonicalize_json_str(raw.get()).map_err(|_| anyhow!("Invalid observation JSON"))?;
    ensure!(
        Digest::from_bytes(&bytes).to_string() == expected,
        "Changed observation"
    );
    let value: Value = serde_json::from_slice(&bytes)?;
    // Keep only the legacy tag or the typed view. No second JSON tree.
    let (typed, legacy) = if value.get("schema_version").is_some() {
        let observation: SimulationObservationV1<Value> = serde_json::from_value(value)?;
        ensure!(
            observation.metadata().execution_id.to_string() == execution,
            "Wrong observation execution"
        );
        (Some(observation), None)
    } else {
        (None, value["version"].as_str().map(str::to_owned))
    };
    let adapter = if let Some(g) = grant {
        let adapter = scoped_adapter(adapters, &g.mission, model)?;
        let observation = typed
            .as_ref()
            .ok_or_else(|| anyhow!("Expected typed observation"))?;
        ensure!(g.covers(observation), "Observation outside mission");
        adapter
    } else {
        let mut matches = adapters
            .iter()
            .filter(|a| match (&a.selector, typed.as_ref()) {
                (Selector::Legacy(tag), None) => legacy.as_deref() == Some(*tag),
                (Selector::Payload(schema), Some(o)) => &o.metadata().payload_schema == schema,
                _ => false,
            });
        let adapter = matches
            .next()
            .ok_or_else(|| anyhow!("Unsupported observation contract"))?;
        ensure!(matches.next().is_none(), "Ambiguous observation contract");
        adapter
    };
    if model {
        let project = adapter
            .project
            .ok_or_else(|| anyhow!("Model not admitted for this contract"))?;
        Ok(Request::Model(project(raw)?))
    } else {
        let reference = adapter
            .reference
            .ok_or_else(|| anyhow!("No reference controller for this contract"))?;
        Ok(Request::Reference(reference(raw)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project(_: &RawValue) -> Result<Projection> {
        Ok(Projection::new(
            "demo/v1",
            "{}".into(),
            "Pick".into(),
            json!({}),
            |text| {
                ensure!(text == "hold", "Unknown command");
                Ok(json!({"choice":"hold"}))
            },
        ))
    }

    #[test]
    fn explicit_contract_and_controller_mode_required() {
        let raw = serde_json::value::to_raw_value(&json!({"version":"test/v1"})).unwrap();
        let digest = Digest::from_bytes(raw.get().as_bytes()).to_string();
        let adapter = || Adapter::legacy("test/v1", Some(project), None);
        let check = |list: &[Adapter], model| prepare(list, &raw, &digest, "local", model);
        assert!(check(&[], true).is_err());
        assert!(check(&[adapter(), adapter()], true).is_err());
        assert!(check(&[adapter()], false).is_err());
        assert!(check(&[Adapter::legacy("test/v2", Some(project), None)], true).is_err());
        assert!(prepare(&[adapter()], &raw, "changed", "local", true).is_err());
        let Request::Model(p) = check(&[adapter()], true).unwrap() else {
            panic!()
        };
        assert_eq!(p.prompt_version, "demo/v1");
        assert!(p.output("execute").is_err());
        assert_eq!(p.output("hold").unwrap(), json!({"choice":"hold"}));
    }
}
