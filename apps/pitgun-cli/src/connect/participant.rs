use super::{
    read_private,
    transport::{now, Transport},
    Connection, Identity,
};
use anyhow::{anyhow, ensure, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::Path, thread::sleep, time::Duration};

const DISCOVERY: &str = "local-runner-discovery";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    run_id: String,
    job_id: String,
    request_digest: String,
    expires_at_ms: u64,
    controller_identity: Identity,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    jobs: Vec<Job>,
}
fn valid_id(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
impl Job {
    fn validate(&self, identity: &Identity) -> Result<()> {
        ensure!(
            valid_id(&self.run_id)
                && self.run_id != DISCOVERY
                && valid_id(&self.job_id)
                && self
                    .request_digest
                    .strip_prefix("sha256:")
                    .is_some_and(|d| d.len() == 64
                        && d.bytes()
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')))
                && &self.controller_identity == identity,
            "Invalid or reassigned job"
        );
        Ok(())
    }
    fn check(&self, view: &Value) -> Result<()> {
        let identity = serde_json::from_value::<Identity>(view["controller_identity"].clone())
            .map_err(|_| anyhow!("Invalid job identity"))?;
        ensure!(
            view["schema"] == "pitgun.local-controller-job/v0"
                && view["run_id"] == self.run_id
                && view["job_id"] == self.job_id
                && view["request_digest"] == self.request_digest
                && view["expires_at_ms"] == self.expires_at_ms
                && view.get("resolution").is_some()
                && view.get("decision_closed").is_none_or(Value::is_boolean)
                && identity == self.controller_identity,
            "Job changed after discovery"
        );
        Ok(())
    }
    fn rpc(&self, t: &mut Transport, name: &str, args: Value) -> Result<Value> {
        let view = t.call(&self.run_id, name, args, self.expires_at_ms)?;
        self.check(&view)?;
        Ok(view)
    }
}
fn closed(v: &Value) -> bool {
    v["decision_closed"] == true || !v["resolution"].is_null()
}

fn poll(t: &mut Transport, config: &Connection) -> Result<&'static str> {
    t.discover(DISCOVERY, u64::MAX)?;
    let pending: Pending =
        serde_json::from_value(t.call(DISCOVERY, "list_pending_jobs", json!({}), u64::MAX)?)
            .map_err(|_| anyhow!("Invalid pending job list"))?;
    ensure!(pending.jobs.len() <= 1, "Ambiguous assignment");
    let Some(job) = pending.jobs.first() else {
        return Ok("Ready. No pending job.");
    };
    job.validate(&config.identity)?;
    if job.expires_at_ms <= now()? {
        return Ok("Expired. No proposal sent.");
    }
    let run = &job.run_id;
    t.discover(run, job.expires_at_ms)?;
    let initial = job.rpc(t, "get_resolution", json!({"run_id":run}))?;
    if closed(&initial) {
        return Ok("Already closed.");
    }
    let claim = job.rpc(
        t,
        "claim_observation",
        json!({"run_id":run,"job_id":job.job_id,"request_id":"reference-claim"}),
    )?;
    if closed(&claim) {
        return Ok("Closed before proposal.");
    }
    let lease = claim["claim"]["lease_id"]
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or_else(|| anyhow!("Missing lease"))?;
    let output = super::racing_reference();
    // Stable request IDs match the reference SDK client. After a lost reply,
    // discovery reads durable state first. It never issues another observation.
    let proposal = json!({"run_id":run,"job_id":job.job_id,"request_id":"reference-proposal",
        "lease_id":lease,"request_digest":job.request_digest,"output":output});
    let accepted = job.rpc(t, "propose_action", proposal)?;
    let record = &accepted["resolution"];
    ensure!(
        record["kind"] == "proposal-recorded"
            && record["request_digest"] == job.request_digest
            && record["output"] == output
            && record["applied"] == false
            && record["record_id"].as_str().is_some_and(valid_id),
        "No matching recorded proposal"
    );
    Ok("Reference proposal recorded. Native application pending.")
}

pub(super) fn run(config: Connection, once: bool, path: &Path, original: &[u8]) -> Result<()> {
    let mut transport = Transport::new(&config)?;
    let mut failures = 0;
    let mut previous = "";
    loop {
        ensure!(
            config.expires_at_ms.unwrap_or(u64::MAX) > now()?,
            "Participant expired"
        );
        ensure!(
            read_private(path)? == original,
            "Participant file changed. Restart to use new assignment."
        );
        let status = match poll(&mut transport, &config) {
            Ok(status) => {
                failures = 0;
                status
            }
            Err(e) if once => return Err(e),
            Err(_) => {
                failures = (failures + 1).min(4);
                "MCP unavailable or job refused. Retrying discovery."
            }
        };
        if previous != status {
            println!("{status}");
            previous = status
        }
        if once {
            return Ok(());
        }
        let wait = (config.poll_ms.unwrap_or(500) << failures).min(5000);
        sleep(Duration::from_millis(wait));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn job() -> Value {
        json!({"run_id":"test","job_id":"sample","request_digest":format!("sha256:{}","a".repeat(64)),
            "controller_identity":{"provider":"mcp-reference","label":"demo"},"expires_at_ms":100})
    }
    #[test]
    fn rejects_stale_job_and_changed_controller_before_a_proposal() {
        let expected: Job = serde_json::from_value(job()).unwrap();
        expected.validate(&expected.controller_identity).unwrap();
        let mut v = job();
        v["schema"] = json!("pitgun.local-controller-job/v0");
        v["resolution"] = Value::Null;
        expected.check(&v).unwrap();
        for (k, value) in [
            ("job_id", json!("another")),
            ("run_id", json!("other")),
            ("expires_at_ms", json!(101)),
            ("request_digest", json!("changed")),
            (
                "controller_identity",
                json!({"provider":"mcp-reference","label":"other"}),
            ),
        ] {
            let mut changed = v.clone();
            changed[k] = value;
            assert!(expected.check(&changed).is_err());
        }
        assert!(!closed(&v));
        v["decision_closed"] = json!(true);
        assert!(closed(&v));
        v["decision_closed"] = json!(false);
        v["resolution"] = json!({"kind":"fallback-recorded"});
        assert!(closed(&v));
    }
    #[test]
    fn an_expired_job_cannot_open_a_connection() {
        let config = Connection {
            schema: String::from(super::super::LOCAL),
            identity: Identity::Reference {
                label: "demo".into(),
            },
            url: "http://127.0.0.1:1/mcp".into(),
            token: "unused".into(),
            expires_at_ms: None,
            poll_ms: None,
        };
        let mut t = Transport::new(&config).unwrap();
        assert_eq!(
            t.discover("test", 1).unwrap_err().to_string(),
            "Participant or observation expired"
        );
    }
}
