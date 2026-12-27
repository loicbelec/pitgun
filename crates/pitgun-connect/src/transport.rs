//! Small stateless MCP JSON subset negotiated with the Pitgun gateway.
//! No provider-specific vocabulary or workload decisions belong here.
use super::Connection;
use anyhow::{anyhow, ensure, Result};
use reqwest::{blocking::Client, redirect::Policy};
use serde::Deserialize;
use serde_json::{json, value::RawValue, Value};
use std::{
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug)]
pub(super) struct Revoked;
impl std::fmt::Display for Revoked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Participant authorization ended.")
    }
}
impl std::error::Error for Revoked {}
// An individual review can end without revoking the participant.
#[derive(Debug)]
pub(super) struct AdviceEnded;
impl std::fmt::Display for AdviceEnded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Advice window closed.")
    }
}
impl std::error::Error for AdviceEnded {}
const VERSION: &str = "2026-07-28";
const RESPONSE_LIMIT: u64 = 256 * 1024;
pub(super) fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64)
}

pub(super) struct Transport<'a> {
    config: &'a Connection,
    http: Client,
    sequence: u64,
    discovered: bool,
    advice_job: Option<String>,
}

impl<'a> Transport<'a> {
    pub fn new(config: &'a Connection) -> Result<Self> {
        let http = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .build()?;
        Ok(Self::with_client(config, http))
    }

    pub(super) fn with_client(config: &'a Connection, http: Client) -> Self {
        Self {
            config,
            http,
            sequence: 0,
            discovered: false,
            advice_job: None,
        }
    }

    // Same authenticated loopback endpoint. A separate transport keeps the
    // advice selector off all later discovery and action requests.
    pub fn for_advice(&self, job: &str) -> Self {
        let mut channel = Self::with_client(self.config, self.http.clone());
        channel.advice_job = Some(job.to_owned());
        channel
    }

    fn send(
        &mut self,
        run: &str,
        tool: Option<&str>,
        args: Value,
        expires: u64,
    ) -> Result<Vec<u8>> {
        let method = if tool.is_some() {
            "tools/call"
        } else {
            "server/discover"
        };
        let mut params = json!({"_meta":{
            "io.modelcontextprotocol/protocolVersion":VERSION,
            "io.modelcontextprotocol/clientInfo":{"name":"pitgun-connect","version":env!("CARGO_PKG_VERSION")},
            "io.modelcontextprotocol/clientCapabilities":{}
        }});
        let mut req = self
            .http
            .post(&self.config.url)
            .bearer_auth(&self.config.token)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-method", method)
            .header("mcp-protocol-version", VERSION)
            .header("x-pitgun-execution", run);
        if let Some(job) = &self.advice_job {
            req = req.header("x-pitgun-advice", job);
        }
        if let Some(name) = tool {
            params["name"] = json!(name);
            params["arguments"] = args;
            req = req.header("mcp-name", name);
        }
        self.sequence += 1;
        let id = self.sequence;
        let deadline = expires.min(self.config.expires_at_ms.unwrap_or(u64::MAX));
        // Optional HTTP preference. A legacy host may reply immediately.
        // Never extend a job's own deadline or delay claims and submissions.
        let waiting = self.config.schema == super::PRODUCTION_TEAM
            && self.advice_job.is_none()
            && tool == Some("list_pending_jobs");
        if waiting {
            req = req.header("prefer", "wait=4");
        }
        let budget = deadline
            .saturating_sub(now()?)
            .min(if waiting { 6500 } else { 3000 });
        ensure!(budget > 0, "Participant or observation expired");
        let response = req
            .timeout(Duration::from_millis(budget))
            .json(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .send()
            .map_err(|_| anyhow!("MCP connection unavailable"))?;
        if self.advice_job.is_some() && response.status().as_u16() == 410 {
            return Err(AdviceEnded.into());
        }
        if matches!(response.status().as_u16(), 401 | 403) {
            return Err(Revoked.into());
        }
        ensure!(
            response.status() == 200,
            "MCP request refused ({})",
            response.status().as_u16()
        );
        ensure!(
            response
                .headers()
                .get("content-type")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.split(';').next())
                == Some("application/json"),
            "Expected MCP JSON response"
        );
        let mut bytes = Vec::new();
        response
            .take(RESPONSE_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| anyhow!("MCP reply interrupted"))?;
        ensure!(bytes.len() as u64 <= RESPONSE_LIMIT, "MCP reply too large");
        let reply: Value =
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("Invalid MCP reply"))?;
        ensure!(
            reply["jsonrpc"] == "2.0"
                && reply["id"] == id
                && reply.get("error").is_none()
                && reply["result"]["resultType"] == "complete",
            "Unexpected MCP envelope"
        );
        let result = &reply["result"];
        if tool.is_none() {
            ensure!(
                result["supportedVersions"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|s| s == VERSION))
                    && result["capabilities"]["tools"].is_object(),
                "Incompatible MCP server"
            );
            return Ok(bytes);
        }
        ensure!(
            result.get("isError").is_none_or(|e| e == false)
                && result["structuredContent"].is_object(),
            "MCP tool refused request"
        );
        Ok(bytes)
    }
    pub fn discover(&mut self, run: &str, expires: u64) -> Result<()> {
        // The discovery channel has stable capabilities for one pairing.
        // Each job still uses a fresh, independently checked transport.
        let cache = self.config.schema == super::PRODUCTION_TEAM && self.advice_job.is_none();
        if !cache || !self.discovered {
            self.send(run, None, Value::Null, expires)?;
            self.discovered = true;
        }
        Ok(())
    }
    pub fn call(&mut self, run: &str, name: &str, args: Value, expires: u64) -> Result<Value> {
        let raw = self.call_raw(run, name, args, expires)?;
        serde_json::from_str(raw.get()).map_err(|_| anyhow!("Invalid tool content"))
    }
    // Some versioned provider projections bind the original JSON member order.
    pub fn call_raw(
        &mut self,
        run: &str,
        name: &str,
        args: Value,
        expires: u64,
    ) -> Result<Box<RawValue>> {
        #[derive(Deserialize)]
        struct Response {
            result: Body,
        }
        #[derive(Deserialize)]
        struct Body {
            #[serde(rename = "structuredContent")]
            content: Box<RawValue>,
        }
        let bytes = self.send(run, Some(name), args, expires)?;
        let reply: Response =
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("Invalid tool envelope"))?;
        Ok(reply.result.content)
    }
}
