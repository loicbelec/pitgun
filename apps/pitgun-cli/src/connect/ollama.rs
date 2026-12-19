//! Local model preflight. No participant credentials are passed to this adapter.
use super::Identity;
use anyhow::{anyhow, bail, ensure, Result};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::Value;
use std::{io::Read, time::Duration};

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

pub(super) fn check(identity: &Identity) -> Result<()> {
    let Identity::Ollama {
        label,
        model_digest,
    } = identity
    else {
        bail!("Expected an Ollama assignment")
    };
    ensure!(
        !label.contains(":cloud")
            && label
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b)),
        "Expected a local model name"
    );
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
    let inventory =
        serde_json::from_slice(&raw).map_err(|_| anyhow!("Invalid local Ollama inventory"))?;
    ensure!(
        matches_inventory(&inventory, label, model_digest),
        "Missing, remote or changed model"
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
}
