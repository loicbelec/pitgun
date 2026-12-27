use super::{
    read_private,
    transport::{now, Transport},
    Access, Connection, Grant, Identity,
};
use anyhow::{anyhow, ensure, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

const DISCOVERY: &str = "local-runner-discovery";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Job {
    pub(super) run_id: String,
    pub(super) job_id: String,
    pub(super) request_digest: String,
    pub(super) expires_at_ms: u64,
    controller_identity: Identity,
    #[serde(default, deserialize_with = "super::optional_grant")]
    grant: Option<Grant>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    jobs: Vec<Job>,
}
pub(super) fn valid_id(id: &str) -> bool {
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
    fn authorize(&self, assigned: Option<&Grant>) -> Result<()> {
        ensure!(
            self.grant.as_ref() == assigned
                && assigned.is_none_or(|g| g.execution.to_string() == self.run_id),
            "Job outside assignment"
        );
        Ok(())
    }
    fn paired_mission(&self, adapters: &[super::Adapter], allow_proposal: bool) -> Result<&Grant> {
        let grant = self
            .grant
            .as_ref()
            .ok_or_else(|| anyhow!("Missing mission"))?;
        ensure!(
            (grant.mission.access == Access::Advice || allow_proposal)
                && grant.execution.to_string() == self.run_id,
            "Invalid paired assignment"
        );
        super::contract::scoped_adapter(adapters, &grant.mission, true)?;
        Ok(grant)
    }
    fn check(&self, view: &Value) -> Result<()> {
        let identity = serde_json::from_value::<Identity>(view["controller_identity"].clone())
            .map_err(|_| anyhow!("Invalid job identity"))?;
        let schema = match &self.grant {
            Some(g) => {
                ensure!(view["grant"] == json!(g), "Changed mission");
                "pitgun.local-controller-job/v1"
            }
            None => {
                ensure!(view.get("grant").is_none(), "Unexpected mission");
                "pitgun.local-controller-job/v0"
            }
        };
        ensure!(
            view["schema"] == schema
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

enum Source<'a> {
    File(&'a Path, &'a [u8]),
    Paired(&'a Path, &'a super::pair::AdvicePolicy),
}
pub(super) struct Session<'a> {
    source: Source<'a>,
    profile: Option<&'a super::settings::Profile>,
    verbose: bool,
}
impl<'a> Session<'a> {
    pub(super) fn paired(
        dir: &'a Path,
        advice: &'a super::pair::AdvicePolicy,
        profile: &'a super::settings::Profile,
        verbose: bool,
    ) -> Self {
        Self {
            source: Source::Paired(dir, advice),
            profile: Some(profile),
            verbose,
        }
    }
    pub(super) fn file(
        path: &'a Path,
        original: &'a [u8],
        profile: Option<&'a super::settings::Profile>,
        verbose: bool,
    ) -> Self {
        Self {
            source: Source::File(path, original),
            profile,
            verbose,
        }
    }

    fn check(&self) -> Result<()> {
        if let Some(profile) = self.profile {
            profile.unchanged()?;
        }
        if let Source::File(path, original) = &self.source {
            ensure!(
                read_private(path)? == *original,
                "Participant file changed. Restart to use new assignment."
            );
        }
        Ok(())
    }
    fn directory(&self) -> &Path {
        match &self.source {
            Source::File(path, _) => path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
            Source::Paired(directory, _) => directory,
        }
    }
}
// Created only after the mission and model have passed local authorization.
// All labels come from the validated contract and the local inventory.
struct Progress<'a> {
    job: &'a Job,
    verbose: bool,
    started: Instant,
    phase: &'static str,
    previous: Instant,
}

impl Job {
    fn label(&self) -> String {
        let mission = self
            .grant
            .as_ref()
            .map(|g| format!("{}/{}", g.mission.role, g.mission.operation))
            .unwrap_or_else(|| "controller".into());
        let model = match &self.controller_identity {
            Identity::Reference { .. } => "reference",
            Identity::Ollama { label, .. } => label,
        };
        format!("{mission} · {model}")
    }
}

impl Progress<'_> {
    fn event(&mut self, phase: &'static str, inference: Option<u64>) {
        if self.verbose {
            let job = self.job;
            let remaining = job.expires_at_ms.saturating_sub(now().unwrap_or(u64::MAX));
            let timing = inference
                .map(|ms| format!(" · inference {ms} ms"))
                .unwrap_or_default();
            let digest = match &job.controller_identity {
                Identity::Reference { .. } => "",
                Identity::Ollama { model_digest, .. } => model_digest.get(7..19).unwrap_or(""),
            };
            eprintln!(
                "{phase:<10} {} {} · request {} · {} {} ms · {remaining} ms left{timing}",
                job.label(),
                digest,
                &job.request_digest[7..19],
                self.phase,
                self.previous.elapsed().as_millis()
            );
        }
        self.phase = phase;
        self.previous = Instant::now();
    }

    fn failure(&self, err: &anyhow::Error) -> String {
        let cause = if err.is::<super::transport::Revoked>() {
            "Authorization ended".to_string()
        } else if err.is::<super::transport::AdviceEnded>() {
            "Mission closed".to_string()
        } else if let Some(cause) = err.downcast_ref::<super::ollama::ModelFailure>() {
            cause.to_string()
        } else if now().is_ok_and(|n| n >= self.job.expires_at_ms) {
            "Deadline reached".to_string()
        } else {
            "Request failed".to_string()
        };
        format!(
            "{} · {} · {cause} · {} ms",
            self.job.label(),
            self.phase,
            self.started.elapsed().as_millis()
        )
    }
}

const READY: &str = "Ready. No pending job.";

fn poll(
    t: &mut Transport,
    config: &Connection,
    source: &Session<'_>,
    adapters: &[super::Adapter],
) -> Result<&'static str> {
    t.discover(DISCOVERY, u64::MAX)?;
    let pending: Pending =
        serde_json::from_value(t.call(DISCOVERY, "list_pending_jobs", json!({}), u64::MAX)?)
            .map_err(|_| anyhow!("Invalid pending job list"))?;
    ensure!(pending.jobs.len() <= 1, "Ambiguous assignment");
    let Some(job) = pending.jobs.first() else {
        return Ok(READY);
    };
    // A hosted team accepts only explicitly scoped jobs.
    // No legacy strategy job or private file can widen this grant.
    if matches!(config.schema.as_str(), super::TEAM | super::PRODUCTION_TEAM) {
        ensure!(
            job.grant.is_some()
                && matches!(
                    source.source,
                    Source::Paired(_, super::pair::AdvicePolicy::Selectable { .. })
                ),
            "Missing team assignment"
        );
    }
    if let Source::Paired(_, advice) = &source.source {
        if matches!(
            config.schema.as_str(),
            super::LOCAL | super::TEAM | super::PRODUCTION_TEAM
        ) && job.grant.is_some()
        {
            // Only an explicitly offered, confirmed mission may carry proposal rights.
            let authorized = match (advice, job.grant.as_ref()) {
                (super::pair::AdvicePolicy::Selectable { missions, .. }, Some(grant)) => {
                    missions.contains(&grant.mission)
                }
                _ => false,
            };
            let grant = job.paired_mission(adapters, authorized)?;
            job.validate(advice.allowed(
                &job.controller_identity,
                Some(&grant.mission),
                &config.identity,
            )?)?;
            let mut channel = t.for_advice(&job.job_id);
            return handle(&mut channel, config, source, adapters, job, true);
        }
        job.validate(advice.allowed(&job.controller_identity, None, &config.identity)?)?;
    } else {
        job.validate(&config.identity)?;
    }
    job.authorize(config.grant.as_ref())?;
    handle(t, config, source, adapters, job, false)
}

fn handle(
    t: &mut Transport,
    config: &Connection,
    source: &Session<'_>,
    adapters: &[super::Adapter],
    job: &Job,
    interruptible: bool,
) -> Result<&'static str> {
    let started = Instant::now();
    let mut progress = Progress {
        job,
        verbose: source.verbose,
        started,
        previous: started,
        phase: "CHECK",
    };
    let result = perform(
        t,
        config,
        source,
        adapters,
        job,
        interruptible,
        &mut progress,
    );
    match &result {
        Ok(status)
            if progress.phase == "RECORDED" && matches!(source.source, Source::Paired(..)) =>
        {
            println!(
                "{} · {status} · {} ms",
                job.label(),
                started.elapsed().as_millis()
            );
            // Print each completed assignment, even for consecutive equal statuses.
            return Ok(READY);
        }
        Err(error) => eprintln!("{}", progress.failure(error)),
        _ => {}
    }
    result
}

fn perform(
    t: &mut Transport,
    config: &Connection,
    source: &Session<'_>,
    adapters: &[super::Adapter],
    job: &Job,
    interruptible: bool,
    progress: &mut Progress<'_>,
) -> Result<&'static str> {
    if job.expires_at_ms <= now()? {
        return Ok("Expired. No proposal sent.");
    }
    let run = &job.run_id;
    t.discover(run, job.expires_at_ms)?;
    let initial_raw = t.call_raw(
        run,
        "get_resolution",
        json!({"run_id":run}),
        job.expires_at_ms,
    )?;
    let initial: Value = serde_json::from_str(initial_raw.get())?;
    job.check(&initial)?;
    if closed(&initial) {
        return Ok("Already closed.");
    }
    let identity = &job.controller_identity;
    let model = matches!(identity, Identity::Ollama { .. });
    // Validate identity, contract and payload before taking a lease or
    // consuming the single on-disk attempt. Preserve exact JSON member order.
    #[derive(Deserialize)]
    struct Payload<'a> {
        #[serde(borrow)]
        observation: &'a serde_json::value::RawValue,
    }
    let original: Payload = serde_json::from_str(initial_raw.get())?;
    let prepared = super::contract::prepare_job(
        adapters,
        original.observation,
        &job.request_digest,
        run,
        model,
        job.grant.as_ref(),
    )?;
    source.check()?;
    progress.event("RECEIVED", None);
    let claim_id = if model {
        if !super::attempt::reserve(source.directory(), job)? {
            return Ok("Prior attempt found. Original deadline retained.");
        }
        uuid::Uuid::now_v7().to_string()
    } else {
        "reference-claim".to_owned()
    };
    let mut claim_args = json!({"run_id":run,"job_id":job.job_id,"request_id":claim_id});
    if let Some(grant) = &job.grant {
        claim_args["grant"] = json!(grant);
    }
    let raw = t.call_raw(run, "claim_observation", claim_args, job.expires_at_ms)?;
    let claim: Value = serde_json::from_str(raw.get())?;
    job.check(&claim)?;
    if closed(&claim) {
        return Ok("Closed before proposal.");
    }
    let lease = claim["claim"]["lease_id"]
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or_else(|| anyhow!("Missing lease"))?;
    let mut proposal = json!({"run_id":run,"job_id":job.job_id,"lease_id":lease,"request_digest":job.request_digest});
    let claimed: Payload = serde_json::from_str(raw.get())?;
    ensure!(
        original.observation.get() == claimed.observation.get(),
        "Observation changed before proposal"
    );
    let output = match prepared {
        super::Request::Model(projection) => {
            let until = job
                .expires_at_ms
                .min(config.expires_at_ms.unwrap_or(u64::MAX));
            progress.event("INVENTORY", None);
            super::ollama::check(identity)?;
            source.check()?;
            let mut check_open = || {
                source.check()?;
                let state = job.rpc(t, "get_resolution", json!({"run_id":run}))?;
                ensure!(
                    !closed(&state)
                        && state["observation"] == claim["observation"]
                        && state["claim"] == claim["claim"],
                    "Advice superseded"
                );
                Ok(())
            };
            let monitor: Option<&mut dyn FnMut() -> Result<()>> = if interruptible {
                if matches!(
                    &source.source,
                    Source::Paired(_, super::pair::AdvicePolicy::Selectable { .. })
                ) {
                    progress.event("PREPARE", None);
                    super::ollama::prepare_advice(identity, until, &mut check_open)?;
                }
                Some(&mut check_open)
            } else {
                None
            };
            progress.event("INFERENCE", None);
            let (answer, provenance) =
                super::ollama::infer(identity, &projection, &job.request_digest, until, monitor)?;
            progress.event("SUBMIT", None);
            // A newer decision, cancellation or expired grant can supersede local work.
            let current = job.rpc(t, "get_resolution", json!({"run_id":run}))?;
            if closed(&current) {
                return Ok("Closed during inference. No proposal sent.");
            }
            source.check()?;
            ensure!(
                current["observation"] == claim["observation"],
                "Observation changed during inference"
            );
            proposal["request_id"] = json!("runner-proposal");
            proposal["provenance"] = provenance;
            answer
        }
        super::Request::Reference(answer) => {
            proposal["request_id"] = json!("reference-proposal");
            answer
        }
    };
    proposal["output"] = output.clone();
    let provenance = proposal["provenance"].clone();
    if let Some(grant) = &job.grant {
        proposal["grant"] = json!(grant);
    }
    // Unscoped v0 jobs exist only on the original controller route.
    let access = job.grant.as_ref().map(|g| g.mission.access);
    let (tool, kind) = match access {
        Some(Access::Advice) => ("record_advice", "advice-recorded"),
        Some(Access::Propose) | None => ("propose_action", "proposal-recorded"),
    };
    source.check()?;
    let accepted = job.rpc(t, tool, proposal)?;
    let record = &accepted["resolution"];
    ensure!(
        record["kind"] == kind
            && record["request_digest"] == job.request_digest
            && record["output"] == output
            && record["applied"] == false
            && record["record_id"].as_str().is_some_and(valid_id),
        "No matching recorded response"
    );
    if model {
        ensure!(
            accepted["model_provenance"] == provenance,
            "Model record was not preserved"
        );
    }
    progress.event("RECORDED", provenance["elapsed_ms"].as_u64());
    if access == Some(Access::Advice) {
        return Ok("Advice recorded. No action proposed.");
    }
    if model {
        return Ok("Model proposal recorded. Native application pending.");
    }
    Ok("Reference proposal recorded. Native application pending.")
}

pub(super) fn run(
    config: Connection,
    once: bool,
    source: Session<'_>,
    adapters: &[super::Adapter],
) -> Result<()> {
    let mut transport = Transport::new(&config)?;
    let mut failures = 0;
    let mut previous = "";
    loop {
        ensure!(
            config.expires_at_ms.unwrap_or(u64::MAX) > now()?,
            "Participant expired"
        );
        source.check()?;
        let began = Instant::now();
        let status = match poll(&mut transport, &config, &source, adapters) {
            Ok(status) => {
                failures = 0;
                status
            }
            Err(e) if once || e.is::<super::transport::Revoked>() => return Err(e),
            Err(e) if e.is::<super::transport::AdviceEnded>() => {
                // A control window may already be running. Skip the normal
                // error backoff but bound rediscovery if the host keeps closing.
                failures = 0;
                println!("Advice window closed. Checking for pending work.");
                sleep(Duration::from_millis(50));
                continue;
            }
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
        let pause = Duration::from_millis(wait);
        // Renew an idle wait immediately. Old hosts which ignore Prefer
        // still get the normal minimum interval. Keep backoff on errors.
        sleep(
            if failures == 0 && config.schema == super::PRODUCTION_TEAM {
                pause.saturating_sub(began.elapsed())
            } else {
                pause
            },
        );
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
    fn diagnostic_reports_only_known_categories_and_no_raw_provider_error() {
        use crate::ollama::ModelFailure;
        let mut v = job();
        v["expires_at_ms"] = json!(u64::MAX);
        let job: Job = serde_json::from_value(v).unwrap();
        let started = Instant::now();
        let progress = Progress {
            job: &job,
            verbose: true,
            started,
            previous: started,
            phase: "INFERENCE",
        };
        for (err, reason) in [
            (anyhow!("secret payload"), "Request failed"),
            (
                anyhow!(ModelFailure::Timeout).context("secret payload"),
                "Ollama timeout",
            ),
            (anyhow!(ModelFailure::Truncated), "Generation limit reached"),
            (anyhow!(ModelFailure::Invalid), "Response failed validation"),
        ] {
            let text = progress.failure(&err);
            assert!(text.starts_with(&format!("controller · reference · INFERENCE · {reason} · ")));
            assert!(!text.contains("secret"));
            assert!(!text.contains(&job.request_digest));
        }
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
    fn grant_must_match_from_discovery_through_receipt() {
        let mut v = job();
        v["run_id"] = json!("01a28e5d-e99c-7b4f-9f72-fe718c32aff9");
        let contract = json!({"id":"test.data","version":"0.1.0","digest":v["request_digest"]});
        v["grant"] = json!({"execution":v["run_id"],"mission":{
            "role":"reader","operation":"summarize","access":"advice",
            "input":contract,"output":contract
        }});
        let assigned: Grant = serde_json::from_value(v["grant"].clone()).unwrap();
        let expected: Job = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(expected.label(), "reader/summarize · reference");
        expected.authorize(Some(&assigned)).unwrap();
        let adapter = |g: &Grant| {
            super::super::Adapter::scoped(
                g.mission.clone(),
                Some(|_| unreachable!("must not infer during admission")),
                None,
            )
        };
        expected
            .paired_mission(&[adapter(&assigned)], false)
            .unwrap();
        assert!(expected.paired_mission(&[], false).is_err());
        let mut wrong = assigned.clone();
        wrong.mission.access = Access::Propose;
        let mut proposal: Job = serde_json::from_value(v.clone()).unwrap();
        proposal.grant = Some(wrong.clone());
        assert!(proposal.paired_mission(&[adapter(&wrong)], false).is_err());
        assert!(proposal.paired_mission(&[adapter(&wrong)], true).is_ok());
        assert!(proposal
            .paired_mission(&[adapter(&assigned)], true)
            .is_err());
        assert!(expected
            .paired_mission(&[adapter(&assigned), adapter(&assigned)], false)
            .is_err());
        assert!(expected.authorize(None).is_err());
        assert!(serde_json::from_value::<Job>(job())
            .unwrap()
            .authorize(Some(&assigned))
            .is_err());

        let mut view = v.clone();
        view["schema"] = json!("pitgun.local-controller-job/v1");
        view["resolution"] = Value::Null;
        expected.check(&view).unwrap();
        for (field, replacement) in [
            (
                "/grant/execution",
                json!("01a28e5d-e99c-7b4f-9f72-fe718c32aff8"),
            ),
            ("/grant/mission/role", json!("other")),
            ("/grant/mission/operation", json!("dispatch")),
            ("/grant/mission/access", json!("propose")),
            ("/grant/mission/input/version", json!("1.0.0")),
            (
                "/grant/mission/output/digest",
                json!(format!("sha256:{}", "b".repeat(64))),
            ),
        ] {
            let mut changed = v.clone();
            *changed.pointer_mut(field).unwrap() = replacement.clone();
            let pending: Job = serde_json::from_value(changed).unwrap();
            assert!(pending.authorize(Some(&assigned)).is_err());
            assert!(pending
                .paired_mission(&[adapter(&assigned)], false)
                .is_err());
            let mut after = view.clone();
            *after.pointer_mut(field).unwrap() = replacement;
            assert!(expected.check(&after).is_err());
        }
        view["schema"] = json!("pitgun.local-controller-job/v0");
        assert!(expected.check(&view).is_err());
        v["grant"] = Value::Null;
        assert!(serde_json::from_value::<Job>(v).is_err());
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
            grant: None,
        };
        let mut t = Transport::new(&config).unwrap();
        assert_eq!(
            t.discover("test", 1).unwrap_err().to_string(),
            "Participant or observation expired"
        );
    }
}
