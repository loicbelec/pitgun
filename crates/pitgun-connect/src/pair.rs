//! Explicit loopback or pinned hosted exchange. No bearer on disk.
use super::{
    ollama, parse, participant,
    settings::{self, Profile},
    transport::now,
    Access, Adapter, Connection, Identity, Mission, TeamTarget, LIMIT, LOCAL, REMOTE, STAGING_URL,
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

fn prompt_short_code() -> Result<String> {
    use std::io::IsTerminal;
    if io::stdin().is_terminal() {
        let line = zeroize::Zeroizing::new(rpassword::read_password()?);
        read_code(line.as_bytes())
    } else {
        read_code(io::stdin().lock())
    }
}

fn production_code(value: &str) -> Result<String> {
    let code = value.trim_end_matches(['\n', '\r']);
    ensure!(
        code.strip_prefix("pc1-").is_some_and(|s| s.len() == 32
            && s.bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))),
        "Expected a production pairing code from HQ."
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
    routes: &[AdviceRoute],
) -> Result<Connection> {
    let request = client.post(endpoint);
    let request = if let Some(digest) = digest {
        request
            .header("x-pitgun-pair", "redeem")
            .json(&serde_json::json!({"model":model,"modelDigest":digest,"code":code}))
    } else {
        let mut body = serde_json::json!({"model":model,"code":code,"scoped_advice":true});
        if !routes.is_empty() {
            body["advice_routes"] = serde_json::to_value(routes)?;
        }
        request.json(&body)
    };
    redeem(request, model, digest)
}

fn redeem(
    request: reqwest::blocking::RequestBuilder,
    model: &str,
    digest: Option<&str>,
) -> Result<Connection> {
    assigned(&exchange_bytes(request)?, now()?, model, digest)
}
fn exchange_bytes(request: reqwest::blocking::RequestBuilder) -> Result<Vec<u8>> {
    let reply = request
        .send()
        .map_err(|_| anyhow!("Pairing service unavailable. Check HQ."))?;
    ensure!(
        reply.status().as_u16() != 429,
        "Pairing is temporarily limited. Wait before requesting a fresh code in HQ."
    );
    ensure!(
        reply.status() == 200,
        "Pairing failed. Check the model and request a new code in HQ."
    );
    let mut raw = Vec::new();
    reply.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= LIMIT, "Invalid pairing response");
    Ok(raw)
}

// Discovery contains neither connection credentials nor a destination. Only the
// configured loopback port can receive a local pairing code.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AdviceRoute {
    pub mission: Mission,
    pub identity: Identity,
}

// A route selects a model for an already authorized mission. It grants
// neither execution access nor any tool. Never substitute the default model.
pub(super) enum AdvicePolicy {
    Disabled,
    Single,
    Routed(Vec<AdviceRoute>),
    Selectable {
        models: Vec<Identity>,
        missions: Vec<Mission>,
    },
}

impl AdvicePolicy {
    fn routes(&self) -> &[AdviceRoute] {
        match self {
            Self::Routed(routes) => routes,
            _ => &[],
        }
    }

    pub(super) fn allowed<'a>(
        &'a self,
        requested: &Identity,
        mission: Option<&Mission>,
        primary: &'a Identity,
    ) -> Result<&'a Identity> {
        if let Self::Selectable { models, missions } = self {
            if let Some(m) = mission {
                ensure!(missions.contains(m), "Unassigned paired mission");
            }
            return models
                .iter()
                .find(|id| *id == requested)
                .ok_or_else(|| anyhow!("Model outside paired roster"));
        }
        match mission {
            Some(m) => self.select(m, primary),
            None => Ok(primary),
        }
    }

    fn select<'a>(&'a self, mission: &Mission, primary: &'a Identity) -> Result<&'a Identity> {
        ensure!(
            mission.access == Access::Advice,
            "Expected read-only mission"
        );
        match self {
            Self::Disabled | Self::Selectable { .. } => anyhow::bail!("Fixed advice is disabled"),
            Self::Single => Ok(primary),
            Self::Routed(routes) => routes
                .iter()
                .find(|r| &r.mission == mission)
                .map(|r| &r.identity)
                .ok_or_else(|| anyhow!("Unassigned paired mission")),
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "schema", deny_unknown_fields)]
enum Offer {
    #[serde(rename = "pitgun.local-pairing-offer/v1")]
    Single {
        identity: Identity,
        scoped_advice: bool,
    },
    #[serde(rename = "pitgun.local-pairing-offer/v2")]
    Routed {
        identity: Identity,
        advice_routes: Vec<AdviceRoute>,
    },
}

struct LocalPlan {
    model: String,
    digest: String,
    advice: AdvicePolicy,
}

fn parse_offer(bytes: &[u8], adapters: &[Adapter]) -> Result<LocalPlan> {
    let offer: Offer =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Invalid local HQ offer"))?;
    let (identity, advice) = match offer {
        Offer::Single {
            identity,
            scoped_advice,
        } => (
            identity,
            if scoped_advice {
                AdvicePolicy::Single
            } else {
                AdvicePolicy::Disabled
            },
        ),
        Offer::Routed {
            identity,
            advice_routes,
        } => {
            ensure!(
                (1..=8).contains(&advice_routes.len()),
                "Invalid route count"
            );
            for (i, route) in advice_routes.iter().enumerate() {
                let mission = &route.mission;
                ensure!(
                    mission.access == Access::Advice
                        && matches!(route.identity, Identity::Ollama { .. }),
                    "Only local advice models can be routed"
                );
                super::contract::scoped_adapter(adapters, mission, true)?;
                ensure!(
                    !advice_routes[..i].iter().any(|r| r.mission == *mission),
                    "Duplicate advice route"
                );
            }
            (identity, AdvicePolicy::Routed(advice_routes))
        }
    };
    let Identity::Ollama {
        label,
        model_digest,
    } = identity
    else {
        anyhow::bail!("Expected a local Ollama model")
    };
    Ok(LocalPlan {
        model: label,
        digest: model_digest,
        advice,
    })
}

fn local_base() -> Result<String> {
    let port = env::var("PITGUN_MCP_LOCAL_PORT")
        .unwrap_or_else(|_| "5316".into())
        .parse::<u16>()?;
    ensure!(port >= 1024, "Invalid local playtest port");
    Ok(format!("http://127.0.0.1:{port}/__pitgun-connect"))
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(5))
        .build()?)
}

enum Discovery {
    Offline,
    Paired,
    Offered(LocalPlan),
    Selectable(Vec<Mission>),
}

fn discover(client: &Client, url: &str, adapters: &[Adapter]) -> Result<Discovery> {
    let response = client
        .post(format!("{url}/describe"))
        .json(&serde_json::json!({}))
        .send();
    let response = match response {
        Ok(r) => r,
        Err(e) if e.is_connect() => return Ok(Discovery::Offline),
        Err(_) => anyhow::bail!("Pairing service did not respond"),
    };
    if response.status() == 409 {
        return Ok(Discovery::Paired);
    }
    ensure!(
        response.status() == 200,
        "Pairing service unavailable. Check your target and access."
    );
    let mut raw = Vec::new();
    response.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= LIMIT, "Oversized HQ offer");
    parse_discovery(&raw, adapters)
}

fn parse_discovery(raw: &[u8], adapters: &[Adapter]) -> Result<Discovery> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Selectable {
        schema: String,
        advice_missions: Vec<Mission>,
        proposal_mission: Option<Mission>,
    }
    if let Ok(offer) = serde_json::from_slice::<Selectable>(raw) {
        let mut missions = offer.advice_missions;
        ensure!(
            offer.schema
                == if offer.proposal_mission.is_some() {
                    "pitgun.local-pairing-offer/v4"
                } else {
                    "pitgun.local-pairing-offer/v3"
                }
                && (1..=8).contains(&missions.len()),
            "Invalid selectable offer"
        );
        for (i, m) in missions.iter().enumerate() {
            ensure!(
                m.access == Access::Advice && !missions[..i].contains(m),
                "Invalid advice mission"
            );
            super::contract::scoped_adapter(adapters, m, true)?;
        }
        if let Some(proposal) = offer.proposal_mission {
            ensure!(
                proposal.access == Access::Propose,
                "Expected a proposal mission"
            );
            super::contract::scoped_adapter(adapters, &proposal, true)?;
            missions.push(proposal);
        }
        return Ok(Discovery::Selectable(missions));
    }
    parse_offer(raw, adapters).map(Discovery::Offered)
}

fn check_plan(
    profile: &Profile,
    inventory: &ollama::Inventory,
    model: &str,
    expected: Option<&str>,
    advice: &AdvicePolicy,
) -> Result<String> {
    let digest = inventory.digest(model)?;
    ensure!(
        expected.is_none_or(|d| d == digest),
        "The local model has changed. Restart the paired HQ before requesting a code."
    );
    profile.allow(model, &digest)?;
    for route in advice.routes() {
        inventory.check(&route.identity)?;
        profile.check(&route.identity)?;
        if let Identity::Ollama { label, .. } = &route.identity {
            println!(
                "{} / {} → {label}",
                route.mission.role, route.mission.operation
            );
        }
    }
    Ok(digest)
}

pub(super) fn inspect(
    adapters: &[Adapter],
    check: Option<(&Profile, &ollama::Inventory)>,
) -> Result<()> {
    let base = local_base()?;
    match discover(&client()?, &base, adapters)? {
        Discovery::Offline => println!("Local host         Offline. Pairing not tested."),
        Discovery::Paired => {
            println!("Local host         Already paired. Live readiness not tested.")
        }
        Discovery::Selectable(_) => {
            println!("Local host         Awaiting pairing · model selection");
            if let Some((profile, inventory)) = check {
                println!("Eligible models    {}", profile.enabled(inventory)?.len());
            }
        }
        Discovery::Offered(plan) => {
            println!("Local host         Awaiting pairing");
            if let Some((profile, inventory)) = check {
                check_plan(
                    profile,
                    inventory,
                    &plan.model,
                    Some(&plan.digest),
                    &plan.advice,
                )?;
                println!(
                    "Host offer         Compatible with {} and local permissions",
                    plan.model
                );
            }
        }
    }
    Ok(())
}

pub(super) fn inspect_team(adapters: &[Adapter], target: TeamTarget) -> Result<()> {
    let missions = missions_at(&client()?, target, adapters)?;
    println!(
        "{} · {} compatible missions. Pairing and capacity not tested.",
        target.endpoint(),
        missions.len()
    );
    Ok(())
}

fn missions_at(client: &Client, target: TeamTarget, adapters: &[Adapter]) -> Result<Vec<Mission>> {
    match discover(client, target.endpoint(), adapters)? {
        Discovery::Selectable(m) if m.iter().any(|x| x.access == Access::Propose) => Ok(m),
        Discovery::Paired => anyhow::bail!("Hosted pairing is busy. Check your HQ."),
        _ => {
            anyhow::bail!("The selected team service is unavailable. You can still race manually.")
        }
    }
}

#[cfg(unix)]
pub(super) fn run_team(adapters: &[Adapter], verbose: bool, target: TeamTarget) -> Result<()> {
    let profile = Profile::load()?;
    let client = client()?;
    println!(
        "Connecting to {}. Use --local for a loopback playtest.",
        target.endpoint()
    );
    let missions = missions_at(&client, target, adapters)?;
    pair_models(
        &client,
        &format!("{}/redeem", target.endpoint()),
        &profile,
        missions,
        adapters,
        verbose,
    )
}
#[cfg(not(unix))]
pub(super) fn run_team(_: &[Adapter], _: bool, _: TeamTarget) -> Result<()> {
    anyhow::bail!("Pairing requires Unix")
}

#[cfg(unix)]
fn pair_models(
    client: &Client,
    endpoint: &str,
    profile: &Profile,
    missions: Vec<Mission>,
    adapters: &[Adapter],
    verbose: bool,
) -> Result<()> {
    let selected = profile.for_pairing()?;
    let profile = &selected;
    let models = profile.enabled(&ollama::Inventory::load()?)?;
    let target = [TeamTarget::Staging, TeamTarget::Production]
        .into_iter()
        .find(|t| endpoint == format!("{}/redeem", t.endpoint()));
    let host = match target {
        Some(TeamTarget::Staging) => "api.staging.pitgun.io (protected staging, up to two hours)",
        Some(TeamTarget::Production) => "api.pitgun.io (production, up to two hours)",
        None => "this local host",
    };
    println!("Share the following models for decisions and advice with {host}:");
    for identity in &models {
        if let Identity::Ollama {
            label,
            model_digest,
        } = identity
        {
            println!("  {label} · {}", &model_digest[7..19]);
        }
    }
    for mission in &missions {
        println!(
            "  {} / {} ({:?})",
            mission.role, mission.operation, mission.access
        );
    }
    println!("In HQ → Engineering Team → Pitgun Connect, get a code and enter it here to confirm. Ctrl-C cancels.");
    let code = if target == Some(TeamTarget::Production) {
        use std::io::IsTerminal;
        if io::stdin().is_terminal() {
            production_code(&rpassword::read_password()?)?
        } else {
            let mut line = String::new();
            io::stdin().lock().take(39).read_line(&mut line)?;
            production_code(&line)?
        }
    } else {
        prompt_short_code()?
    };
    let dir = settings::private_directory()?;
    profile.unchanged()?;
    let inventory = ollama::Inventory::load()?;
    for identity in &models {
        inventory.check(identity)?;
    }
    let Some(Identity::Ollama { label, .. }) = models.first() else {
        anyhow::bail!("Missing model")
    };
    let mut selection = serde_json::json!({"schema":"pitgun.local-model-selection/v1",
        "code":code,"models":models,"advice_missions":missions.iter().filter(|m|m.access==Access::Advice).collect::<Vec<_>>()});
    if let Some(proposal) = missions.iter().find(|m| m.access == Access::Propose) {
        selection["schema"] = serde_json::json!("pitgun.local-model-selection/v2");
        selection["proposal_mission"] = serde_json::json!(proposal);
    }
    let request = client.post(endpoint).json(&selection);
    // The connection identity is the first tag for wire compatibility.
    // Every job must explicitly identify its own model, even for a single tag.
    let config = if let Some(target) = target {
        let (config, _) = parse(&exchange_bytes(request)?, now()?)?;
        ensure!(
            target.accepts(&config.schema, &config.url),
            "Unexpected hosted team assignment"
        );
        config
    } else {
        redeem(request, label, None)?
    };
    ensure!(config.identity == models[0], "Unexpected model assignment");
    profile.unchanged()?;
    let policy = AdvicePolicy::Selectable { models, missions };
    println!("Connected. Select a model per role in HQ. Keep this terminal open.");
    participant::run(
        config,
        false,
        participant::Session::paired(&dir, &policy, profile, verbose),
        adapters,
    )
}

#[cfg(unix)]
pub(super) fn run(
    requested: Option<String>,
    staging: bool,
    adapters: &[super::Adapter],
    verbose: bool,
) -> Result<()> {
    let profile = Profile::load()?;
    let client = client()?;
    let mut advice = AdvicePolicy::Disabled;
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
        let base = local_base()?;
        let endpoint = format!("{base}/redeem");
        if let Some(model) = requested {
            advice = AdvicePolicy::Single;
            (endpoint, model, None, "the local playtest")
        } else {
            let plan = match discover(&client, &base, adapters)? {
                Discovery::Offline => anyhow::bail!(
                    "Local HQ unavailable. Start the paired playtest on this computer first."
                ),
                Discovery::Paired => anyhow::bail!(
                    "A participant is already paired. Disconnect in HQ before pairing again."
                ),
                Discovery::Offered(plan) => plan,
                Discovery::Selectable(missions) => {
                    return pair_models(&client, &endpoint, &profile, missions, adapters, verbose)
                }
            };
            advice = plan.advice;
            let target = if !matches!(advice, AdvicePolicy::Disabled) {
                "local advice and decisions"
            } else {
                "local decisions"
            };
            (endpoint, plan.model, Some(plan.digest), target)
        }
    };
    let inventory = ollama::Inventory::load()?;
    let digest = check_plan(&profile, &inventory, &model, expected.as_deref(), &advice)?;
    let dir = settings::private_directory()?;
    println!(
        "Pair {model} for {target}. Enter the code from HQ → Engineering Team → Pitgun Connect."
    );
    let code = prompt_short_code()?;
    profile.unchanged()?;
    let config = exchange(
        &client,
        &endpoint,
        &model,
        &code,
        staging.then_some(digest.as_str()),
        advice.routes(),
    )?;
    ensure!(
        matches!(&config.identity, Identity::Ollama{model_digest,..} if model_digest==&digest),
        "Assigned model changed during pairing. Disconnect in HQ and pair again."
    );
    profile.unchanged()?;
    ollama::prepare(&config.identity)?;
    println!("Local model prepared. Keep this window open. Disconnect in HQ to revoke access.");
    participant::run(
        config,
        false,
        participant::Session::paired(&dir, &advice, &profile, verbose),
        adapters,
    )
}
#[cfg(not(unix))]
pub(super) fn run(_: Option<String>, _: bool, _: &[super::Adapter], _: bool) -> Result<()> {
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
        let read = |v: &serde_json::Value| parse_offer(&serde_json::to_vec(v).unwrap(), &[]);
        assert_eq!(
            {
                let p = read(&offer).unwrap();
                (p.model, p.digest, matches!(p.advice, AdvicePolicy::Single))
            },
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
    fn routed_offer_is_an_exact_local_allowlist_without_control_or_default() {
        use serde_json::json;
        let pin = |name: &str| {
            json!({"provider":"ollama-local","label":name,
            "modelDigest":format!("sha256:{}","a".repeat(64))})
        };
        let contract = json!({"id":"test.data","version":"0.1.0","digest":pin("a")["modelDigest"]});
        let mission = json!({"role":"reader","operation":"summary","access":"advice",
            "input":contract,"output":contract});
        let route = json!({"identity":pin("report"),"mission":mission});
        let offer = json!({"schema":"pitgun.local-pairing-offer/v2","identity":pin("control"),
            "advice_routes":[route]});
        let primary: Identity = serde_json::from_value(pin("control")).unwrap();
        let mut binding: Mission = serde_json::from_value(mission).unwrap();
        let adapters = [Adapter::scoped(
            binding.clone(),
            Some(|_| unreachable!()),
            None,
        )];
        let read = |v: &serde_json::Value| parse_offer(&serde_json::to_vec(v).unwrap(), &adapters);
        let plan = read(&offer).unwrap();
        let dynamic = json!({"schema":"pitgun.local-pairing-offer/v3","advice_missions":[binding]});
        let parse =
            |v: &serde_json::Value| parse_discovery(&serde_json::to_vec(v).unwrap(), &adapters);
        let Discovery::Selectable(missions) = parse(&dynamic).unwrap() else {
            panic!()
        };
        let mut proposal = binding.clone();
        proposal.access = Access::Propose;
        proposal.role = serde_json::from_value(json!("race-strategist")).unwrap();
        let v4 = json!({"schema":"pitgun.local-pairing-offer/v4","advice_missions":[binding],"proposal_mission":proposal});
        assert!(parse(&v4).is_err());
        let both = [
            Adapter::scoped(binding.clone(), Some(|_| unreachable!()), None),
            Adapter::scoped(proposal.clone(), Some(|_| unreachable!()), None),
        ];
        let read_both =
            |v: &serde_json::Value| parse_discovery(&serde_json::to_vec(v).unwrap(), &both);
        let Discovery::Selectable(approved) = read_both(&v4).unwrap() else {
            panic!()
        };
        assert_eq!(approved, vec![binding.clone(), proposal]);
        let mut downgraded = v4.clone();
        downgraded["schema"] = dynamic["schema"].clone();
        assert!(read_both(&downgraded).is_err());
        assert!(read_both(
            &json!({"schema":"pitgun.local-pairing-offer/v4","advice_missions":[binding]})
        )
        .is_err());
        let report: Identity = serde_json::from_value(pin("report")).unwrap();
        let policy = AdvicePolicy::Selectable {
            missions,
            models: vec![serde_json::from_value(pin("report")).unwrap()],
        };
        assert!(policy.allowed(&report, None, &primary).unwrap() == &report);
        assert!(policy.allowed(&report, Some(&binding), &primary).unwrap() == &report);
        assert!(policy.allowed(&primary, None, &primary).is_err());
        let mut bad = dynamic.clone();
        bad["advice_missions"] = json!([binding, binding]);
        assert!(parse(&bad).is_err());
        bad["advice_missions"] = json!([binding]);
        bad["advice_missions"][0]["access"] = json!("propose");
        assert!(parse(&bad).is_err());
        let selected = plan.advice.select(&binding, &primary).unwrap();
        assert_eq!(serde_json::to_value(selected).unwrap(), pin("report"));
        assert!(AdvicePolicy::Disabled.select(&binding, &primary).is_err());
        assert!(AdvicePolicy::Single.select(&binding, &primary).unwrap() == &primary);
        binding.operation = "other".parse().unwrap();
        assert!(policy.allowed(&report, Some(&binding), &primary).is_err());
        assert!(plan.advice.select(&binding, &primary).is_err());
        for (path, value) in [
            ("/advice_routes", json!([])),
            ("/advice_routes", json!([route, route])),
            ("/advice_routes/0/mission/access", json!("propose")),
            ("/advice_routes/0/mission/output/version", json!("1.0.0")),
            (
                "/advice_routes/0/identity",
                json!({"provider":"mcp-reference","label":"other"}),
            ),
            ("/schema", json!("pitgun.local-pairing-offer/v1")),
        ] {
            let mut bad = offer.clone();
            *bad.pointer_mut(path).unwrap() = value;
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
    fn isolated_client(url: &str) -> Result<Client> {
        // Only the test binary can trust the disposable CA and override DNS.
        let port = env::var("PITGUN_TEST_TLS_PORT")?.parse::<u16>()?;
        ensure!(port > 1023, "Expected a local ephemeral port");
        let ca = reqwest::Certificate::from_pem(&std::fs::read(env::var("PITGUN_TEST_CA")?)?)?;
        Ok(Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .tls_built_in_root_certs(false)
            .add_root_certificate(ca)
            .resolve(
                reqwest::Url::parse(url)?.host_str().unwrap(),
                ([127, 0, 0, 1], port).into(),
            )
            .timeout(Duration::from_secs(5))
            .build()?)
    }

    #[test]
    #[ignore = "requires the isolated invited team TLS fixture"]
    fn production_team_rehearsal() -> Result<()> {
        let target = TeamTarget::Production;
        let endpoint = target.endpoint();
        let client = isolated_client(endpoint)?;
        let mut line = String::new();
        io::stdin().lock().take(40).read_line(&mut line)?;
        let code = production_code(&line)?;
        let offer: serde_json::Value = serde_json::from_slice(&exchange_bytes(
            client
                .post(format!("{endpoint}/describe"))
                .json(&serde_json::json!({})),
        )?)?;
        let selection = serde_json::json!({
            "schema":"pitgun.local-model-selection/v2", "code":code,
            "models":[{"label":"mistral:7b","provider":"ollama-local",
                       "modelDigest":format!("sha256:{}", "a".repeat(64))}],
            "advice_missions":offer["advice_missions"],
            "proposal_mission":offer["proposal_mission"],
        });
        let config = parse(
            &exchange_bytes(client.post(format!("{endpoint}/redeem")).json(&selection))?,
            now()?,
        )?
        .0;
        ensure!(
            target.accepts(&config.schema, &config.url),
            "Unexpected destination"
        );
        let mut transport = super::super::transport::Transport::with_client(&config, client);
        let scope = "local-runner-discovery";
        transport.discover(scope, u64::MAX)?;
        let reply = transport.call(scope, "list_pending_jobs", serde_json::json!({}), u64::MAX)?;
        ensure!(
            reply["jobs"] == serde_json::json!([]),
            "Expected an idle assignment"
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires the local PHP/TLS/PostgreSQL relay fixture"]
    fn closed_relay_rehearsal() -> Result<()> {
        let client = isolated_client(STAGING_URL)?;
        let code = prompt_short_code()?;
        let digest = env::var("PITGUN_TEST_MODEL_DIGEST")?;
        let config = exchange(
            &client,
            STAGING_URL,
            "mistral:7b",
            &code,
            Some(&digest),
            &[],
        )?;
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
        let pc = format!("pc1-{}", "a".repeat(32));
        assert_eq!(production_code(&format!("{pc}\r\n")).unwrap(), pc);
        assert!(read_code(pc.as_bytes()).is_err());
        for v in [
            "00123456",
            "pc1-",
            "pc1-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "pc1-ffffffffffffffffffffffffffffffff0",
        ] {
            assert!(production_code(v).is_err());
        }
        assert_eq!(read_code(&b"00123456\r\n"[..]).unwrap(), "00123456");
        for code in ["", "123", "123456789", "12abcd34", " 12345678"] {
            assert!(read_code(code.as_bytes()).is_err());
        }
    }
}
