//! Small stateless MCP JSON subset negotiated with the Pitgun gateway.
//! No provider-specific vocabulary or workload decisions belong here.
use super::Connection;
use anyhow::{anyhow, ensure, Result};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{json, Value};
use std::{
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const VERSION: &str = "2026-07-28";
const RESPONSE_LIMIT: u64 = 256 * 1024;
pub(super) fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64)
}

pub(super) struct Transport<'a> {
    config: &'a Connection,
    http: Client,
    sequence: u64,
}

impl<'a> Transport<'a> {
    pub fn new(config: &'a Connection) -> Result<Self> {
        let http = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .build()?;
        Ok(Self {
            config,
            http,
            sequence: 0,
        })
    }

    fn send(&mut self, run: &str, tool: Option<&str>, args: Value, expires: u64) -> Result<Value> {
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
        if let Some(name) = tool {
            params["name"] = json!(name);
            params["arguments"] = args;
            req = req.header("mcp-name", name);
        }
        self.sequence += 1;
        let id = self.sequence;
        let deadline = expires.min(self.config.expires_at_ms.unwrap_or(u64::MAX));
        let budget = deadline.saturating_sub(now()?).min(3000);
        ensure!(budget > 0, "Participant or observation expired");
        let response = req
            .timeout(Duration::from_millis(budget))
            .json(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .send()
            .map_err(|_| anyhow!("MCP connection unavailable"))?;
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
        let mut reply: Value =
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("Invalid MCP reply"))?;
        ensure!(
            reply["jsonrpc"] == "2.0"
                && reply["id"] == id
                && reply.get("error").is_none()
                && reply["result"]["resultType"] == "complete",
            "Unexpected MCP envelope"
        );
        let result = &mut reply["result"];
        if tool.is_none() {
            ensure!(
                result["supportedVersions"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|s| s == VERSION))
                    && result["capabilities"]["tools"].is_object(),
                "Incompatible MCP server"
            );
            return Ok(Value::Null);
        }
        ensure!(
            result.get("isError").is_none_or(|e| e == false)
                && result["structuredContent"].is_object(),
            "MCP tool refused request"
        );
        Ok(result["structuredContent"].take())
    }
    pub fn discover(&mut self, run: &str, expires: u64) -> Result<()> {
        self.send(run, None, Value::Null, expires)?;
        Ok(())
    }
    pub fn call(&mut self, run: &str, name: &str, args: Value, expires: u64) -> Result<Value> {
        self.send(run, Some(name), args, expires)
    }
}
