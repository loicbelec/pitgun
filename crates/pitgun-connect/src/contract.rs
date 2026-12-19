//! A fixed application allowlist. An observation identifies data, never
//! permission to consult a model or an executable to fetch from a catalog.
use anyhow::{anyhow, ensure, Result};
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
    Legacy(&'static str),
    Payload(ArtifactIdentity),
}
pub struct Adapter {
    selector: Selector,
    project: Option<Project>,
    reference: Option<Reference>,
}
impl Adapter {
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

/// Resolve a single authorized job before claiming it. One mission per input
/// schema per assignment for now. Never guess between multiple candidates.
pub fn prepare(
    adapters: &[Adapter],
    raw: &RawValue,
    expected: &str,
    execution: &str,
    model: bool,
) -> Result<Request> {
    let bytes =
        canonicalize_json_str(raw.get()).map_err(|_| anyhow!("Invalid observation JSON"))?;
    ensure!(
        Digest::from_bytes(&bytes).to_string() == expected,
        "Changed observation"
    );
    let value: Value = serde_json::from_slice(&bytes)?;
    let typed = if value.get("schema_version").is_some() {
        let observation: SimulationObservationV1<Value> = serde_json::from_value(value.clone())?;
        ensure!(
            observation.metadata().execution_id.to_string() == execution,
            "Wrong observation execution"
        );
        Some(observation)
    } else {
        None
    };
    let mut matches = adapters
        .iter()
        .filter(|a| match (&a.selector, typed.as_ref()) {
            (Selector::Legacy(tag), None) => value["version"].as_str() == Some(*tag),
            (Selector::Payload(schema), Some(o)) => &o.metadata().payload_schema == schema,
            _ => false,
        });
    let adapter = matches
        .next()
        .ok_or_else(|| anyhow!("Unsupported observation contract"))?;
    ensure!(matches.next().is_none(), "Ambiguous observation contract");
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
