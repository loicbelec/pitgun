//! Bounded MCP participant. The embedding application supplies a fixed set
//! of trusted adapters. No endpoint can provide executable code or select
//! an adapter outside that set.
mod contract;
use contract::Grant;
pub use contract::{prepare, Access, Adapter, Mission, Projection, Request};
mod attempt;
mod credentials;
mod ollama;
pub use ollama::BenchmarkModel;
mod pair;
mod participant;
mod settings;

mod transport;

use anyhow::{bail, ensure, Result};
use clap::Args;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Args, Debug)]
#[command(args_conflicts_with_subcommands = true, group(clap::ArgGroup::new("file_mode").args(["check","check_model","reference","ollama"]).requires("config")))]
pub struct ConnectArgs {
    #[command(subcommand)]
    command: Option<settings::Command>,
    /// Show mission, deadline, model fingerprint and receipt timing, without payloads
    #[arg(long, conflicts_with_all=["check","check_model"])]
    verbose: bool,
    /// Show installed local Ollama models without sending any prompts
    #[arg(long, exclusive = true)]
    list_models: bool,
    /// Pair a local model using a one-time code from the local HQ
    #[arg(long, conflicts_with_all=["config","pair_staging"], value_name = "MODEL")]
    pair: Option<String>,
    /// Pair Mistral for one assigned staging execution using a code from HQ
    #[arg(long, conflicts_with="config", value_parser = ["mistral:7b"], value_name = "MODEL")]
    pair_staging: Option<String>,
    /// Use the protected staging game instead of the official game
    #[arg(long="staging", alias="staging-team", conflicts_with_all=["config","pair","pair_staging","local"])]
    staging_team: bool,
    /// Explicitly select the official game (the default)
    #[arg(long="production", alias="production-team", conflicts_with_all=["config","pair","pair_staging","staging_team","local"])]
    production_team: bool,
    /// Use the loopback playtest only (PITGUN_MCP_LOCAL_PORT, default 5316)
    #[arg(long, conflicts_with_all=["config","pair","pair_staging"])]
    local: bool,
    /// Validate without connecting or claiming a job
    #[arg(long)]
    check: bool,
    /// Match the assigned model against the local Ollama inventory without inference
    #[arg(long)]
    check_model: bool,
    /// Run the assigned deterministic reference policy on local MCP jobs
    #[arg(long)]
    reference: bool,
    /// Prepare the assigned local Ollama model and answer eligible MCP jobs
    #[arg(long)]
    ollama: bool,
    /// Poll once and exit, even if no job is available
    #[arg(long, requires="config", conflicts_with_all = ["check","check_model"])]
    once: bool,
    /// Owner-only runner file issued for this participant
    #[arg(long, value_name = "PRIVATE_FILE", requires = "file_mode")]
    config: Option<PathBuf>,
}

impl ConnectArgs {
    /// Whether this invocation starts pairing rather than inspecting or running a saved assignment.
    pub fn is_pairing(&self) -> bool {
        self.command.is_none() && !self.list_models && self.config.is_none()
    }
}

const LOCAL: &str = "pitgun.local-mcp-runner-connection/v1";
const SCOPED: &str = "pitgun.local-mcp-runner-connection/v2";
const REMOTE: &str = "pitgun.staging-mcp-runner-connection/v1";
const TEAM: &str = "pitgun.staging-team-connection/v1";
const TEAM_URL: &str = "https://api.staging.pitgun.io/v1/team";
const PRODUCTION_TEAM: &str = "pitgun.team-connection/v1";
const PRODUCTION_URL: &str = "https://api.pitgun.io/v1/team";

#[derive(Clone, Copy, PartialEq, Eq)]
enum TeamTarget {
    Staging,
    Production,
}
impl TeamTarget {
    fn endpoint(self) -> &'static str {
        match self {
            Self::Staging => TEAM_URL,
            Self::Production => PRODUCTION_URL,
        }
    }
    fn schema(self) -> &'static str {
        match self {
            Self::Staging => TEAM,
            Self::Production => PRODUCTION_TEAM,
        }
    }
    fn accepts(self, schema: &str, url: &str) -> bool {
        schema == self.schema() && url == self.endpoint()
    }
}
const STAGING_URL: &str = "https://api.staging.pitgun.io/v1/mcp";
const LIMIT: u64 = 4096;

// Never derive Debug or display deserialization diagnostics for the private file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Connection {
    schema: String,
    url: String,
    token: String,
    identity: Identity,
    #[serde(default, deserialize_with = "optional_grant")]
    grant: Option<Grant>,
    #[serde(default, deserialize_with = "optional_integer")]
    expires_at_ms: Option<u64>,
    #[serde(default, deserialize_with = "optional_integer")]
    poll_ms: Option<u64>,
}

// Absence is allowed only on the old protocol. Never downgrade explicit null.
fn optional_grant<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Grant>, D::Error> {
    Grant::deserialize(d).map(Some)
}

fn optional_integer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    u64::deserialize(d).map(Some)
}

#[derive(Deserialize, serde::Serialize, PartialEq)]
#[serde(tag = "provider", deny_unknown_fields)]
enum Identity {
    #[serde(rename = "mcp-reference")]
    Reference { label: String },
    #[serde(rename = "ollama-local")]
    Ollama {
        label: String,
        #[serde(rename = "modelDigest")]
        model_digest: String,
    },
}

#[cfg(unix)]
fn read_private_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    use rustix::fs::{open, Mode, OFlags};
    use std::{fs::File, io::Read, os::unix::fs::MetadataExt};
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let file = File::from(fd);
    let m = file.metadata()?;
    ensure!(
        m.is_file()
            && m.uid() == rustix::process::getuid().as_raw()
            && m.mode() & 0o077 == 0
            && m.len() <= limit,
        "Expected a private runner file"
    );
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "Runner file too large");
    Ok(bytes)
}

#[cfg(not(unix))]
fn read_private_bounded(_: &Path, _: u64) -> Result<Vec<u8>> {
    bail!("Private file checks require Unix");
}

fn read_private(path: &Path) -> Result<Vec<u8>> {
    read_private_bounded(path, LIMIT)
}

fn local_url(url: &str) -> bool {
    if url == "http://127.0.0.1/mcp" {
        return true;
    }
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|s| s.strip_suffix("/mcp"))
        .is_some_and(|s| {
            s.bytes().all(|b| b.is_ascii_digit()) && matches!(s.parse::<u16>(), Ok(1..))
        })
}

fn parse(bytes: &[u8], now: u64) -> Result<(Connection, &'static str)> {
    let mut c: Connection = serde_json::from_slice(bytes)
        .map_err(|_| anyhow::anyhow!("Invalid runner configuration"))?;
    ensure!(
        (32..=256).contains(&c.token.len())
            && c.token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Invalid runner credential format"
    );
    ensure!(
        (250..=5000).contains(&c.poll_ms.unwrap_or(500)),
        "Invalid polling interval"
    );
    if let Some(end) = c.expires_at_ms {
        ensure!(
            end > now && end <= 9_007_199_254_740_991,
            "Expired or invalid runner deadline"
        );
    }
    let label = match &c.identity {
        Identity::Reference { label } => label,
        Identity::Ollama {
            label,
            model_digest,
        } => {
            ensure!(
                model_digest
                    .strip_prefix("sha256:")
                    .is_some_and(|d| d.len() == 64
                        && d.bytes()
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))),
                "Invalid model fingerprint"
            );
            label
        }
    };
    ensure!(
        (1..=128).contains(&label.encode_utf16().count()),
        "Invalid runner label"
    );
    let mode = match c.schema.as_str() {
        LOCAL if local_url(&c.url) && c.grant.is_none() => "loopback",
        SCOPED if local_url(&c.url) && c.grant.is_some() && c.expires_at_ms.is_some() => {
            "scoped loopback"
        }
        TEAM | PRODUCTION_TEAM
            if (TeamTarget::Staging.accepts(&c.schema, &c.url)
                || TeamTarget::Production.accepts(&c.schema, &c.url))
                && c.grant.is_none()
                && c.expires_at_ms
                    .is_some_and(|t| t <= now.saturating_add(7_205_000))
                && matches!(c.identity, Identity::Ollama { .. }) =>
        {
            // Allow five seconds of clock skew in the offer. Never extend
            // either the advertised deadline or the two-hour local grant.
            c.expires_at_ms = c
                .expires_at_ms
                .map(|t| t.min(now.saturating_add(7_200_000)));
            if c.schema == TEAM {
                "protected staging team"
            } else {
                "production team"
            }
        }
        REMOTE
            if c.grant.is_none()
                && c.url == STAGING_URL
                && c.expires_at_ms.is_some()
                && matches!(c.identity, Identity::Ollama { .. })
                && label == "mistral:7b" =>
        {
            "closed staging pilot"
        }
        _ => bail!("Unsupported runner schema, endpoint or assignment"),
    };
    Ok((c, mode))
}

// No environment setting or server offer may substitute an arbitrary remote URL.
// Preserve old playtest launchers with an explicitly configured loopback port.
fn destination(
    local: bool,
    staging: bool,
    production: bool,
    port: bool,
) -> Result<Option<TeamTarget>> {
    ensure!(
        !(port && (staging || production)),
        "Unset PITGUN_MCP_LOCAL_PORT before choosing a hosted game."
    );
    if local || port {
        return Ok(None);
    }
    Ok(Some(if staging {
        TeamTarget::Staging
    } else {
        TeamTarget::Production
    }))
}

pub fn run(args: ConnectArgs, adapters: &[Adapter]) -> Result<()> {
    use std::time::{SystemTime, UNIX_EPOCH};

    if let Some(command) = args.command {
        return settings::run(command, adapters);
    }
    if args.list_models {
        for model in ollama::installed()? {
            println!("{model}");
        }
        return Ok(());
    }
    if let Some(model) = args.pair {
        return pair::run(Some(model), false, adapters, args.verbose);
    }
    if let Some(model) = args.pair_staging {
        return pair::run(Some(model), true, adapters, args.verbose);
    }
    let Some(path) = args.config else {
        let legacy_local = std::env::var_os("PITGUN_MCP_LOCAL_PORT").is_some();
        let target = destination(
            args.local,
            args.staging_team,
            args.production_team,
            legacy_local,
        )?;
        if let Some(target) = target {
            use std::io::IsTerminal;
            ensure!(
                args.production_team || args.staging_team || std::io::stdin().is_terminal(),
                "Select --local, --staging or --production explicitly for non-interactive use."
            );
            return pair::run_team(adapters, args.verbose, target);
        }
        if legacy_local && !args.local {
            eprintln!(
                "Using local playtest (PITGUN_MCP_LOCAL_PORT). Add --local to make this explicit."
            );
        }
        return pair::run(None, false, adapters, args.verbose);
    };
    let bytes = read_private(&path)?;
    let (config, mode) = parse(
        &bytes,
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64,
    )?;
    ensure!(
        !matches!(config.schema.as_str(), TEAM | PRODUCTION_TEAM),
        "A hosted team requires interactive pairing"
    );
    if let Some(grant) = &config.grant {
        contract::scoped_adapter(
            adapters,
            &grant.mission,
            matches!(config.identity, Identity::Ollama { .. }),
        )?;
    }
    if args.check {
        println!("Configuration valid ({mode}). Offline check only. No connection attempted.");
        return Ok(());
    }
    let profile = if matches!(config.identity, Identity::Ollama { .. })
        && (args.ollama || args.check_model)
    {
        let profile = settings::Profile::load()?;
        profile.check(&config.identity)?;
        Some(profile)
    } else {
        None
    };
    if args.check_model {
        ollama::check(&config.identity)?;
        println!("Local model matches the assignment. No inference or MCP request.");
        return Ok(());
    }
    ensure!(
        matches!(config.schema.as_str(), LOCAL | SCOPED),
        "Native execution requires a loopback assignment"
    );
    if args.ollama {
        ollama::prepare(&config.identity)?;
        println!("Local model prepared. Awaiting assigned decisions.");
    } else {
        ensure!(
            args.reference && matches!(config.identity, Identity::Reference { .. }),
            "Reference mode requires a local reference assignment"
        );
    }
    participant::run(
        config,
        args.once,
        participant::Session::file(&path, &bytes, profile.as_ref(), args.verbose),
        adapters,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    #[test]
    fn hosted_default_cannot_redirect_a_configured_local_bench() {
        let prod = destination(false, false, false, false).unwrap().unwrap();
        assert_eq!(prod.endpoint(), "https://api.pitgun.io/v1/team");
        assert!(!prod.accepts(TEAM, TEAM_URL));
        assert!(destination(false, false, false, true).unwrap().is_none());
        assert!(destination(true, false, false, false).unwrap().is_none());
        assert!(destination(false, true, false, true).is_err());
        assert!(destination(false, false, true, true).is_err());
        assert!(destination(false, true, false, false)
            .unwrap()
            .unwrap()
            .accepts(TEAM, TEAM_URL));
    }
    fn staging() -> Value {
        json!({"schema":REMOTE,"url":STAGING_URL,"expires_at_ms":101,
            "token":"a".repeat(32),"identity":{"provider":"ollama-local","label":"mistral:7b","modelDigest":format!("sha256:{}","a".repeat(64))}})
    }
    fn run(v: &Value) -> Result<&'static str> {
        parse(&serde_json::to_vec(v).unwrap(), 100).map(|(_, mode)| mode)
    }
    #[test]
    fn team_grant_is_short_lived_and_distinct_from_the_pilot() {
        let mut c = staging();
        c["schema"] = json!(TEAM);
        assert!(run(&c).is_err());
        c["url"] = json!(TEAM_URL);
        c["identity"]["label"] = json!("qwen3.5:9b-q4_K_M");
        c["expires_at_ms"] = json!(7_200_100);
        assert_eq!(run(&c).unwrap(), "protected staging team");
        c["expires_at_ms"] = json!(7_200_450);
        let (team, _) = parse(&serde_json::to_vec(&c).unwrap(), 100).unwrap();
        assert_eq!(team.expires_at_ms, Some(7_200_100));
        for (k, v) in [
            ("expires_at_ms", json!(7_205_101)),
            ("expires_at_ms", json!(100)),
            ("expires_at_ms", Value::Null),
            ("schema", json!(REMOTE)),
            ("url", json!(format!("{TEAM_URL}?host=other"))),
            ("url", json!("http://127.0.0.1:5399/mcp")),
        ] {
            let mut invalid = c.clone();
            invalid[k] = v;
            assert!(run(&invalid).is_err());
        }
    }
    #[test]
    fn production_requires_its_own_host_schema_and_deadline() {
        let mut c = staging();
        c["schema"] = json!(PRODUCTION_TEAM);
        assert!(run(&c).is_err());
        c["url"] = json!(PRODUCTION_URL);
        assert_eq!(run(&c).unwrap(), "production team");
        assert!(!TeamTarget::Production.accepts(TEAM, TEAM_URL));
        assert!(!TeamTarget::Staging.accepts(PRODUCTION_TEAM, PRODUCTION_URL));
        for (k, v) in [
            ("schema", json!(TEAM)),
            ("url", json!(TEAM_URL)),
            ("url", json!(format!("{PRODUCTION_URL}/"))),
            ("url", json!(format!("{PRODUCTION_URL}?override=1"))),
            ("expires_at_ms", json!(7_205_101)),
            ("expires_at_ms", Value::Null),
            ("expires_at_ms", json!(100)),
        ] {
            let mut invalid = c.clone();
            invalid[k] = v;
            assert!(run(&invalid).is_err());
        }
    }
    #[test]
    fn remote_is_pinned_and_unexpired() {
        let c = staging();
        assert!(run(&c).is_ok());
        for (k, v) in [
            ("expires_at_ms", json!(100)),
            ("expires_at_ms", Value::Null),
            ("poll_ms", json!(249)),
            ("url", json!(format!("{STAGING_URL}?token=bad"))),
            (
                "url",
                json!("https://authority.staging.pitgun.io/v1/engineer/mcp"),
            ),
            (
                "url",
                json!("https://api.staging.pitgun.io/v1/engineer/mcp"),
            ),
            ("url", json!("https://api.pitgun.io/v1/mcp")),
            ("schema", json!(LOCAL)),
            ("token", json!("x")),
            ("unknown", json!(1)),
        ] {
            let mut bad = c.clone();
            bad[k] = v;
            assert!(run(&bad).is_err());
        }
        for k in ["modelDigest", "provider", "label", "extra"] {
            let mut bad = c.clone();
            bad["identity"][k] = json!("sensitive-data");
            assert!(!run(&bad)
                .unwrap_err()
                .to_string()
                .contains("sensitive-data"));
        }
    }
    #[test]
    fn local_reference_is_loopback_only() {
        let mut c = json!({"schema":LOCAL,"url":"http://127.0.0.1:8080/mcp","token":"_".repeat(32),"identity":{"provider":"mcp-reference","label":"Reference"}});
        assert!(run(&c).is_ok());
        for url in [
            STAGING_URL,
            "http://127.0.0.1:80@host/mcp",
            "http://127.0.0.1:65536/mcp",
            "http://localhost/mcp",
            "http://127.0.0.1/mcp#abc",
        ] {
            c["url"] = json!(url);
            assert!(run(&c).is_err());
        }
    }
    #[test]
    fn scoped_assignments_require_explicit_expiring_loopback_credentials() {
        let contract = json!({"id":"test.data","version":"0.1.0","digest":format!("sha256:{}", "a".repeat(64))});
        let mut c = staging();
        c["grant"] = json!({"execution":"01a28e5d-e99c-7b4f-9f72-fe718c32aff9","mission":{
            "role":"reader","operation":"read","access":"advice",
            "input":contract,"output":contract
        }});
        assert!(run(&c).is_err());
        c["schema"] = json!(SCOPED);
        assert!(run(&c).is_err());
        c["url"] = json!("http://127.0.0.1:8080/mcp");
        assert!(run(&c).is_ok());
        for (key, value) in [
            ("grant", Value::Null),
            ("expires_at_ms", json!(100)),
            ("schema", json!(LOCAL)),
        ] {
            let mut bad = c.clone();
            bad[key] = value;
            assert!(run(&bad).is_err());
        }
        for key in ["grant", "expires_at_ms"] {
            let mut bad = c.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(run(&bad).is_err());
        }
        c["grant"]["mission"]["access"] = json!("apply");
        assert!(run(&c).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn checks_the_open_file_and_rejects_symlinks() {
        use std::{
            fs,
            os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt},
        };
        let path = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        let link = path.with_extension("link");
        let f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        assert!(read_private(&path).is_ok());
        symlink(&path, &link).unwrap();
        assert!(read_private(&link).is_err());
        f.set_len(LIMIT + 1).unwrap();
        assert!(read_private(&path).is_err());
        f.set_len(0).unwrap();
        f.set_permissions(fs::Permissions::from_mode(0o644))
            .unwrap();
        assert!(read_private(&path).is_err());
        fs::remove_file(link).unwrap();
        fs::remove_file(path).unwrap();
    }
}
