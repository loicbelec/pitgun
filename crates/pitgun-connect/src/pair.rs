//! Explicit loopback or assigned staging exchange. No bearer on disk.
use super::{
    ollama, parse, participant, transport::now, Connection, Identity, LIMIT, LOCAL, REMOTE,
    STAGING_URL,
};
use anyhow::{anyhow, ensure, Result};
use reqwest::{blocking::Client, redirect::Policy};
use std::{
    env,
    io::{self, BufRead, Read},
    time::Duration,
};

fn read_code(input: impl BufRead) -> Result<String> {
    let mut line = String::new();
    input.take(11).read_line(&mut line)?;
    let code = line.trim_end_matches(['\n', '\r']);
    ensure!(
        code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()),
        "Expected the eight digits from HQ."
    );
    Ok(code.to_owned())
}

fn assigned(
    raw: &[u8],
    time: u64,
    model: &str,
    staging_digest: Option<&str>,
) -> Result<Connection> {
    let (config, _) = parse(raw, time)?;
    let expected = if staging_digest.is_some() {
        REMOTE
    } else {
        LOCAL
    };
    ensure!(
        config.schema == expected
            && matches!(&config.identity,
        Identity::Ollama{label,model_digest} if label==model && staging_digest.is_none_or(|d|d==model_digest))
            && config
                .expires_at_ms
                .is_some_and(|expires| expires <= time + 86_400_000),
        "Unexpected pairing assignment"
    );
    Ok(config)
}

fn exchange(
    client: &Client,
    endpoint: &str,
    model: &str,
    code: &str,
    digest: Option<&str>,
) -> Result<Connection> {
    let request = client.post(endpoint);
    let request = if let Some(digest) = digest {
        request
            .header("x-pitgun-pair", "redeem")
            .json(&serde_json::json!({"model":model,"modelDigest":digest,"code":code}))
    } else {
        request.json(&serde_json::json!({"model":model,"code":code,"scoped_advice":true}))
    };
    let reply = request
        .send()
        .map_err(|_| anyhow!("Pairing service unavailable. Check HQ."))?;
    ensure!(
        reply.status() == 200,
        "Pairing failed. Check the model and request a new code in HQ."
    );
    let mut raw = Vec::new();
    reply.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= LIMIT, "Invalid pairing response");
    assigned(&raw, now()?, model, digest)
}

// Discovery contains neither connection credentials nor a destination. Only the
// configured loopback port can receive a local pairing code.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    schema: String,
    identity: Identity,
    scoped_advice: bool,
}

fn parse_offer(bytes: &[u8]) -> Result<(String, String, bool)> {
    let offer: Offer =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Invalid local HQ offer"))?;
    ensure!(
        offer.schema == "pitgun.local-pairing-offer/v1",
        "Unsupported local HQ offer"
    );
    let Identity::Ollama {
        label,
        model_digest,
    } = offer.identity
    else {
        anyhow::bail!("Expected a local Ollama model")
    };
    Ok((label, model_digest, offer.scoped_advice))
}

fn local_offer(client: &Client, url: &str) -> Result<(String, String, bool)> {
    let response = client
        .post(format!("{url}/describe"))
        .json(&serde_json::json!({}))
        .send()
        .map_err(|_| {
            anyhow!("Local HQ unavailable. Start the paired playtest on this computer first.")
        })?;
    ensure!(
        response.status() != 409,
        "A participant is already paired. Disconnect in HQ before pairing again."
    );
    ensure!(
        response.status() == 200,
        "Open a paired local HQ before connecting."
    );
    let mut raw = Vec::new();
    response.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= LIMIT, "Oversized HQ offer");
    parse_offer(&raw)
}

#[cfg(unix)]
pub(super) fn run(
    requested: Option<String>,
    staging: bool,
    adapters: &[super::Adapter],
) -> Result<()> {
    use std::{
        fs::{self, DirBuilder},
        os::unix::fs::{DirBuilderExt, MetadataExt},
        path::PathBuf,
    };
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(5))
        .build()?;
    let (endpoint, model, expected, target) = if staging {
        ensure!(
            requested.as_deref() == Some("mistral:7b"),
            "Unsupported pilot model"
        );
        (
            STAGING_URL.to_owned(),
            "mistral:7b".to_owned(),
            None,
            "the assigned staging session",
        )
    } else {
        let port = env::var("PITGUN_MCP_LOCAL_PORT")
            .unwrap_or_else(|_| "5316".into())
            .parse::<u16>()?;
        ensure!(port >= 1024, "Invalid local playtest port");
        let base = format!("http://127.0.0.1:{port}/__pitgun-connect");
        let endpoint = format!("{base}/redeem");
        if let Some(model) = requested {
            (endpoint, model, None, "the local playtest")
        } else {
            let (label, model_digest, advice) = local_offer(&client, &base)?;
            let target = if advice {
                "local advice and decisions"
            } else {
                "local decisions"
            };
            (endpoint, label, Some(model_digest), target)
        }
    };
    let digest = ollama::installed_digest(&model)?;
    ensure!(
        expected.as_ref().is_none_or(|d| d == &digest),
        "The local model has changed. Restart the paired HQ before requesting a code."
    );
    let dir = PathBuf::from(env::var_os("HOME").ok_or_else(|| anyhow!("Missing home directory"))?)
        .join(".pitgun");
    ensure!(dir.is_absolute(), "Invalid home directory");
    match DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    let stat = fs::symlink_metadata(&dir)?;
    ensure!(
        stat.is_dir()
            && stat.uid() == rustix::process::getuid().as_raw()
            && stat.mode() & 0o077 == 0,
        "Expected a private ~/.pitgun directory"
    );
    println!(
        "Pair {model} for {target}. Enter the code from HQ → Engineering Team → Pitgun Connect."
    );
    let code = read_code(io::stdin().lock())?;
    let config = exchange(
        &client,
        &endpoint,
        &model,
        &code,
        staging.then_some(digest.as_str()),
    )?;
    ensure!(
        matches!(&config.identity, Identity::Ollama{model_digest,..} if model_digest==&digest),
        "Assigned model changed during pairing. Disconnect in HQ and pair again."
    );
    ollama::prepare(&config.identity)?;
    println!("Local model prepared. Keep this window open. Disconnect in HQ to revoke access.");
    participant::run(config, false, participant::Source::Paired(&dir), adapters)
}
#[cfg(not(unix))]
pub(super) fn run(_: Option<String>, _: bool, _: &[super::Adapter]) -> Result<()> {
    anyhow::bail!("Pairing requires Unix")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_offer_cannot_redirect_the_exchange_or_deliver_a_credential() {
        let digest = format!("sha256:{}", "a".repeat(64));
        let offer = serde_json::json!({"schema":"pitgun.local-pairing-offer/v1","scoped_advice":true,
          "identity":{"provider":"ollama-local","label":"example:local","modelDigest":digest}});
        let read = |v: &serde_json::Value| parse_offer(&serde_json::to_vec(v).unwrap());
        assert_eq!(
            read(&offer).unwrap(),
            ("example:local".into(), digest, true)
        );
        for (k, v) in [
            ("schema", serde_json::json!(REMOTE)),
            ("url", serde_json::json!(STAGING_URL)),
            ("token", serde_json::json!("credential")),
            (
                "identity",
                serde_json::json!({"provider":"mcp-reference","label":"abc"}),
            ),
            ("scoped_advice", serde_json::json!("true")),
        ] {
            let mut bad = offer.clone();
            bad[k] = v;
            assert!(read(&bad).is_err());
        }
    }

    #[test]
    fn pilot_exchange_is_bound_to_mode_endpoint_and_installed_weights() {
        let digest = format!("sha256:{}", "a".repeat(64));
        let mut c = serde_json::json!({"schema":REMOTE,"url":STAGING_URL,"token":"t".repeat(64),
            "identity":{"label":"mistral:7b","provider":"ollama-local","modelDigest":digest},"expires_at_ms":200});
        let check = |v: &serde_json::Value, d: Option<&str>| {
            assigned(&serde_json::to_vec(v).unwrap(), 100, "mistral:7b", d).is_ok()
        };
        assert!(check(&c, Some(&digest)));
        assert!(!check(&c, None));
        assert!(!check(&c, Some("changed")));
        c["url"] = serde_json::json!("http://127.0.0.1:5316/mcp");
        assert!(!check(&c, Some(&digest)));
        c["schema"] = serde_json::json!(LOCAL);
        assert!(!check(&c, Some(&digest)));
        assert!(check(&c, None));
    }
    #[test]
    #[ignore = "requires the local PHP/TLS/PostgreSQL relay fixture"]
    fn closed_relay_rehearsal() -> Result<()> {
        // Only the test binary can trust the disposable CA and override DNS.
        let port = env::var("PITGUN_TEST_TLS_PORT")?.parse::<u16>()?;
        ensure!(port > 1023, "Expected a local ephemeral port");
        let ca = reqwest::Certificate::from_pem(&std::fs::read(env::var("PITGUN_TEST_CA")?)?)?;
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .tls_built_in_root_certs(false)
            .add_root_certificate(ca)
            .resolve(
                reqwest::Url::parse(STAGING_URL)?.host_str().unwrap(),
                ([127, 0, 0, 1], port).into(),
            )
            .timeout(Duration::from_secs(5))
            .build()?;
        let code = read_code(io::stdin().lock())?;
        let digest = env::var("PITGUN_TEST_MODEL_DIGEST")?;
        let config = exchange(&client, STAGING_URL, "mistral:7b", &code, Some(&digest))?;
        let mut transport = super::super::transport::Transport::with_client(&config, client);
        let scope = "local-runner-discovery";
        transport.discover(scope, u64::MAX)?;
        let reply = transport.call(scope, "list_pending_jobs", serde_json::json!({}), u64::MAX)?;
        ensure!(
            reply["jobs"] == serde_json::json!([]),
            "Expected an idle test assignment"
        );
        Ok(())
    }
    #[test]
    fn bounded_code_keeps_leading_zeroes() {
        assert_eq!(read_code(&b"00123456\r\n"[..]).unwrap(), "00123456");
        for code in ["", "123", "123456789", "12abcd34", " 12345678"] {
            assert!(read_code(code.as_bytes()).is_err());
        }
    }
}
