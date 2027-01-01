//! Local model preflight. No participant credentials are passed to this adapter.
use super::Identity;
use anyhow::{anyhow, bail, ensure, Result};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::Value;
use std::{io::Read, time::Duration};

/// Only fixed classifications may be shown to the operator. Never include
/// provider response text, HTTP bodies, identifiers or prompts.
#[derive(Debug, PartialEq)]
pub(super) enum ModelFailure {
    Timeout,
    Unavailable,
    Truncated,
    Invalid,
}
impl std::fmt::Display for ModelFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Timeout => "Ollama timeout",
            Self::Unavailable => "Ollama unavailable",
            Self::Truncated => "Generation limit reached",
            Self::Invalid => "Response failed validation",
        })
    }
}
impl std::error::Error for ModelFailure {}
fn transport_error(error: reqwest::Error) -> ModelFailure {
    if error.is_timeout() {
        ModelFailure::Timeout
    } else {
        ModelFailure::Unavailable
    }
}

const MAX: u64 = 32768;
fn matches_inventory(inventory: &Value, label: &str, digest: &str) -> bool {
    let Some(models) = inventory["models"].as_array() else {
        return false;
    };
    let mut found = models.iter().filter(|m| m["name"] == label);
    let Some(model) = found.next() else {
        return false;
    };
    let Some(installed) = model["digest"].as_str() else {
        return false;
    };
    found.next().is_none()
        && model["remote_host"].is_null()
        && model["remote_model"].is_null()
        && (installed == digest || digest.strip_prefix("sha256:") == Some(installed))
}

pub(super) fn valid_name(label: &str) -> bool {
    label.len() <= 128
        && !label.contains(":cloud")
        && label
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b))
}
fn inventory() -> Result<Value> {
    let response = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(2))
        .build()?
        .get("http://127.0.0.1:11434/api/tags")
        .send()
        .map_err(|_| anyhow!("Local Ollama unavailable"))?;
    ensure!(
        response.status() == 200,
        "Cannot read local Ollama inventory"
    );
    let mut raw = Vec::new();
    response.take(MAX + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= MAX, "Ollama inventory too large");
    serde_json::from_slice(&raw).map_err(|_| anyhow!("Invalid local Ollama inventory"))
}
// One inventory snapshot for all routes during pairing. Refresh it before
// each inference so a moved tag cannot silently replace the assigned model.
pub(super) struct Inventory(Value);
impl Inventory {
    pub(super) fn load() -> Result<Self> {
        inventory().map(Self)
    }
    pub(super) fn digest(&self, label: &str) -> Result<String> {
        let raw = self.0["models"]
            .as_array()
            .and_then(|models| models.iter().find(|m| m["name"] == label))
            .and_then(|m| m["digest"].as_str())
            .ok_or_else(|| anyhow!("Missing model"))?;
        let hex = raw.strip_prefix("sha256:").unwrap_or(raw);
        let digest = format!("sha256:{hex}");
        ensure!(
            valid_name(label)
                && hex.len() == 64
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                && matches_inventory(&self.0, label, &digest),
            "Invalid local model"
        );
        Ok(digest)
    }
    pub(super) fn check(&self, identity: &Identity) -> Result<()> {
        let Identity::Ollama {
            label,
            model_digest,
        } = identity
        else {
            bail!("Expected an Ollama assignment")
        };
        ensure!(
            self.digest(label)? == *model_digest,
            "Missing, remote or changed model"
        );
        Ok(())
    }
}
impl Inventory {
    pub(super) fn names(&self) -> Result<Vec<String>> {
        let models = self.0["models"]
            .as_array()
            .ok_or_else(|| anyhow!("Invalid local inventory"))?;
        Ok(models
            .iter()
            .filter_map(|m| m["name"].as_str())
            .filter(|name| self.digest(name).is_ok())
            .map(str::to_owned)
            .collect())
    }
    #[cfg(test)]
    pub(super) fn fixture(data: Value) -> Self {
        Self(data)
    }
}
pub(super) fn installed() -> Result<Vec<String>> {
    Inventory::load()?.names()
}
pub(super) fn check(identity: &Identity) -> Result<()> {
    ensure!(
        matches!(identity, Identity::Ollama { .. }),
        "Expected an Ollama assignment"
    );
    Inventory::load()?.check(identity)
}
// This adapter receives only the local model identity and the bounded projection.
// The MCP bearer token, run identifier and lease cannot enter the prompt.
use super::{transport::now, Projection};
use pitgun_contract::Digest;
use serde_json::json;
use std::time::Instant;

fn direct_reply(label: &str) -> bool {
    matches!(label.split(':').next(), Some("qwen3" | "qwen3.5"))
}

const MAX_GENERATION_MS: u64 = 8000;

/// Read-only local inference for a frozen projection. No pairing, lease or actions.
pub struct BenchmarkModel {
    identity: Identity,
    budget_ms: u64,
    prediction_limit: u16,
}
impl BenchmarkModel {
    pub fn pin(label: &str, budget_ms: u64) -> Result<Self> {
        ensure!(
            (1000..=30000).contains(&budget_ms),
            "Invalid benchmark deadline"
        );
        let model_digest = Inventory::load()?.digest(label)?;
        Ok(Self {
            identity: Identity::Ollama {
                label: label.to_owned(),
                model_digest,
            },
            budget_ms,
            prediction_limit: 256,
        })
    }

    /// Offline campaigns can reserve more space for a complete explanation.
    pub fn with_prediction_limit(mut self, tokens: u16) -> Result<Self> {
        ensure!((1..=512).contains(&tokens), "Invalid benchmark token limit");
        self.prediction_limit = tokens;
        Ok(self)
    }

    pub fn settings(&self) -> Value {
        let Identity::Ollama {
            label,
            model_digest,
        } = &self.identity
        else {
            unreachable!()
        };
        json!({"model":label,"digest":model_digest,"options":options(self.prediction_limit),
            "think":direct_reply(label).then_some(false),"budget_ms":self.budget_ms})
    }
    pub fn warm(&self) -> Result<()> {
        prepare(&self.identity)
    }

    /// Only stable failure categories can enter the benchmark log.
    pub fn generate(
        &self,
        projection: &Projection,
        request: &Digest,
    ) -> std::result::Result<(Value, Value), &'static str> {
        check(&self.identity).map_err(|_| "inventory")?;
        let expires = now().map_err(|_| "clock")? + self.budget_ms + 1000;
        infer_bounded(
            &self.identity,
            projection,
            &request.to_string(),
            expires,
            None,
            self.budget_ms,
            self.prediction_limit,
        )
        .map_err(benchmark_failure)
    }
}

fn benchmark_failure(error: anyhow::Error) -> &'static str {
    match error.downcast_ref::<ModelFailure>() {
        Some(ModelFailure::Timeout) => "deadline",
        Some(ModelFailure::Unavailable) => "transport_or_deadline",
        Some(ModelFailure::Truncated) => "generation_limit",
        Some(ModelFailure::Invalid) => "invalid_response",
        None => match error.to_string().as_str() {
            "Local reply interrupted" => "transport_or_deadline",
            "Local Ollama refused request" => "refused",
            _ => "invalid_response",
        },
    }
}

fn options(tokens: u16) -> Value {
    json!({"temperature":0,"num_predict":tokens,"num_ctx":2048,"seed":7})
}

fn post(path: &str, wire: &[u8], budget: Duration) -> Result<Vec<u8>> {
    ensure!(
        wire.len() <= 20_000 && !budget.is_zero(),
        "Invalid local inference budget"
    );
    let response = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(budget)
        .build()?
        .post(format!("http://127.0.0.1:11434/api/{path}"))
        .header("content-type", "application/json")
        .body(wire.to_vec())
        .send()
        .map_err(transport_error)?;
    ensure!(response.status() == 200, "Local Ollama refused request");
    let mut bytes = Vec::new();
    response
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| anyhow!("Local reply interrupted"))?;
    ensure!(bytes.len() as u64 <= MAX, "Local reply too large");
    Ok(bytes)
}

pub(super) fn prepare(identity: &Identity) -> Result<()> {
    check(identity)?;
    warmup(identity, |wire| {
        post("generate", &wire, Duration::from_secs(30))
    })
}

// Use only the slack before an advice deadline. Never delay a control
// window or increase the generation budget recorded in model provenance.
pub(super) fn prepare_advice(
    identity: &Identity,
    until: u64,
    monitor: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    let slack = until.saturating_sub(now()?).saturating_sub(8250).min(10000);
    if slack < 250 {
        return Ok(());
    }
    warmup(identity, |wire| {
        monitored_post("generate", wire, Duration::from_millis(slack), monitor)
    })?;
    monitor()?;
    check(identity)
}

fn warmup(identity: &Identity, send: impl FnOnce(Vec<u8>) -> Result<Vec<u8>>) -> Result<()> {
    let Identity::Ollama { label, .. } = identity else {
        bail!("Missing model")
    };
    let wire = serde_json::to_vec(
        &json!({"model":label,"prompt":"","stream":false,"keep_alive":"30m","options":options(256)}),
    )?;
    let raw = send(wire)?;
    let reply: Value =
        serde_json::from_slice(&raw).map_err(|_| anyhow!("Invalid warmup response"))?;
    ensure!(
        reply["done"] == true && reply["model"] == *label && reply["response"] == "",
        "Model preparation failed"
    );
    Ok(())
}

fn parse_response(projection: &Projection, label: &str, bytes: &[u8]) -> Result<(Value, Value)> {
    let reply: Value =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Invalid model response"))?;
    let msg = &reply["message"];
    ensure!(
        reply["done"] == true
            && reply["done_reason"] == "stop"
            && reply["model"] == label
            && msg["role"] == "assistant"
            && msg
                .get("tool_calls")
                .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)),
        "Unexpected or incomplete model response"
    );
    let output = projection.output(
        msg["content"]
            .as_str()
            .ok_or_else(|| anyhow!("Missing model answer"))?,
    )?;
    let mut metrics = json!({});
    for key in [
        "prompt_eval_count",
        "eval_count",
        "total_duration",
        "load_duration",
    ] {
        if let Some(n) = reply.get(key) {
            ensure!(
                n.as_u64().is_some_and(|v| v <= 9_007_199_254_740_991),
                "Invalid model metrics"
            );
            metrics[key] = n.clone();
        }
    }
    Ok((output, metrics))
}

// The participant normally blocks on inference. For paired advice only, keep
// the HTTP future cancellable. Run the blocking MCP check outside Tokio.
fn monitored_post(
    path: &str,
    wire: Vec<u8>,
    budget: Duration,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<u8>> {
    ensure!(
        wire.len() <= 20_000 && !budget.is_zero(),
        "Invalid local inference budget"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut request = std::pin::pin!(async move {
        let mut reply = reqwest::Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(budget)
            .build()?
            .post(format!("http://127.0.0.1:11434/api/{path}"))
            .header("content-type", "application/json")
            .body(wire)
            .send()
            .await
            .map_err(transport_error)?;
        ensure!(reply.status() == 200, "Local Ollama refused request");
        let mut bytes = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(transport_error)? {
            ensure!(
                bytes.len() + chunk.len() <= MAX as usize,
                "Local reply too large"
            );
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    });
    loop {
        if let Ok(result) = runtime.block_on(async {
            tokio::time::timeout(Duration::from_millis(250), &mut request).await
        }) {
            return result;
        }
        check()?;
    }
}

pub(super) fn infer(
    identity: &Identity,
    projection: &Projection,
    request_digest: &str,
    expires: u64,
    monitor: Option<&mut dyn FnMut() -> Result<()>>,
) -> Result<(Value, Value)> {
    infer_bounded(
        identity,
        projection,
        request_digest,
        expires,
        monitor,
        MAX_GENERATION_MS,
        256,
    )
}

// Only offline, unpaired jobs may use a different time limit.
fn infer_bounded(
    identity: &Identity,
    projection: &Projection,
    request_digest: &str,
    expires: u64,
    monitor: Option<&mut dyn FnMut() -> Result<()>>,
    limit_ms: u64,
    prediction_limit: u16,
) -> Result<(Value, Value)> {
    let Identity::Ollama {
        label,
        model_digest,
    } = identity
    else {
        bail!("Missing model")
    };
    let mut request = json!({"model":label,"stream":false,"keep_alive":"30m","format":projection.format,
        "options":options(prediction_limit),"messages":[{"role":"system","content":projection.instructions},
        {"role":"user","content":projection.context}]});
    // Thinking is an Ollama wire flag, separate from the sampling options.
    // Bounded JSON jobs need the available tokens for the structured response.
    if direct_reply(label) {
        request["think"] = json!(false);
    }
    let wire = serde_json::to_vec(&request)?;
    let budget = Duration::from_millis(
        expires
            .saturating_sub(now()?)
            .saturating_sub(250)
            .min(limit_ms),
    );
    let start = Instant::now();
    ensure!(!budget.is_zero(), ModelFailure::Timeout);
    let raw = match monitor {
        Some(check) => monitored_post("chat", wire.clone(), budget, check)?,
        None => post("chat", &wire, budget)?,
    };
    let elapsed = start.elapsed();
    ensure!(elapsed < budget && now()? < expires, ModelFailure::Timeout);
    let (output, metrics) = parse_response(projection, label, &raw).map_err(|_| {
        if serde_json::from_slice::<Value>(&raw).is_ok_and(|v| v["done_reason"] == "length") {
            ModelFailure::Truncated
        } else {
            ModelFailure::Invalid
        }
    })?;
    let provenance = json!({"schema":"pitgun.mcp-ollama-provenance/v1","model":label,"model_digest":model_digest,
        "request_digest":request_digest,"prompt_version":projection.prompt_version,
        "projection_digest":Digest::from_bytes(projection.context.as_bytes()).to_string(),
        "request_wire_digest":Digest::from_bytes(&wire).to_string(),"response_wire_digest":Digest::from_bytes(&raw).to_string(),
        "generation":options(prediction_limit),"elapsed_ms":elapsed.as_millis() as u64,"metrics":metrics,
        "identity_trust":"participant-local-server-report"});
    Ok((output, provenance))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_categories_survive_typed_errors_and_never_report_provider_text() {
        for (error, category) in [
            (ModelFailure::Timeout, "deadline"),
            (ModelFailure::Unavailable, "transport_or_deadline"),
            (ModelFailure::Truncated, "generation_limit"),
            (ModelFailure::Invalid, "invalid_response"),
        ] {
            assert_eq!(
                benchmark_failure(anyhow!(error).context("private")),
                category
            );
        }
        assert_eq!(benchmark_failure(anyhow!("private")), "invalid_response");
        assert_eq!(
            benchmark_failure(anyhow!("Local Ollama refused request")),
            "refused"
        );
    }

    #[test]
    fn direct_reply_is_specific_to_known_thinking_tags() {
        assert!(direct_reply("qwen3.5:9b-q4_K_M"));
        assert!(direct_reply("qwen3:8b"));
        assert!(!direct_reply("mistral:7b"));
        assert!(!direct_reply("my-qwen3:7b"));
    }
    use serde_json::json;
    #[test]
    fn only_one_installed_pinned_model_is_accepted() {
        let raw = "a".repeat(64);
        let digest = format!("sha256:{raw}");
        let model = json!({"name":"model","digest":raw});
        let check = |models: Value| matches_inventory(&json!({"models":models}), "model", &digest);
        assert!(check(json!([model])));
        assert!(check(json!([{"name":"model","digest":digest}])));
        assert!(!check(json!([model, model])));
        assert!(!check(
            json!([{"name":"model","digest":raw,"remote_host":"remote"}])
        ));
        assert!(!check(json!([{"name":"model","digest":"b".repeat(64)}])));
        assert!(!check(json!([{"name":"other","digest":raw}])));
    }

    #[test]
    fn roster_requires_an_exact_pin_for_each_model() {
        let inventory = Inventory(json!({"models":[
            {"name":"primary","digest":"a".repeat(64)},
            {"name":"other","digest":"b".repeat(64)},
            {"name":"remote","remote_model":"service","digest":"a".repeat(64)}
        ]}));
        let pin = |label: &str, hex: &str| Identity::Ollama {
            label: label.into(),
            model_digest: format!("sha256:{}", hex.repeat(64)),
        };
        inventory.check(&pin("primary", "a")).unwrap();
        inventory.check(&pin("other", "b")).unwrap();
        for invalid in [
            pin("primary", "b"),
            pin("other", "a"),
            pin("remote", "a"),
            pin("missing", "a"),
        ] {
            assert!(inventory.check(&invalid).is_err());
        }
    }

    #[test]
    fn reject_incomplete_wrong_model_or_tool_response() {
        let p = Projection::new("test/v1", "{}".into(), "Choose".into(), json!({}), |s| {
            Ok(serde_json::from_str(s)?)
        });
        let reply = json!({"model":"mistral:7b","done":true,"done_reason":"stop","eval_count":23,"message":{
            "role":"assistant","content":json!({"choice":"hold"}).to_string()}});
        let read = |v: &Value| parse_response(&p, "mistral:7b", &serde_json::to_vec(v).unwrap());
        assert_eq!(read(&reply).unwrap().1, json!({"eval_count":23}));
        for (k, v) in [
            ("done", json!(false)),
            ("model", json!("other")),
            ("done_reason", json!("length")),
            ("eval_count", json!(-1)),
        ] {
            let mut bad = reply.clone();
            bad[k] = v;
            assert!(read(&bad).is_err());
        }
        let mut bad = reply;
        bad["message"]["tool_calls"] = json!([{}]);
        assert!(read(&bad).is_err());
    }
}
