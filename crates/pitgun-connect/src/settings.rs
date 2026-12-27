//! Local consent to use installed weights. Never grants a domain mission.
use super::{
    credentials,
    ollama::{self, Inventory},
    Adapter, Identity,
};
use anyhow::{anyhow, ensure, Context, Result};
use serde::Deserialize;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, Item};

const MAX_BYTES: u64 = 64 * 1024;
const MAX_MODELS: usize = 128;

#[derive(Debug, clap::Subcommand)]
pub(super) enum Command {
    /// Create a private profile. Select interactively or repeat --model TAG
    Init {
        #[arg(long = "model", value_name = "TAG")]
        models: Vec<String>,
    },
    /// Show installed and configured tags, including missing or changed weights
    Models,
    /// Authorize an installed model by exact tag and fingerprint
    Enable {
        tag: String,
        /// Approve replacement of the old pin with the installed weights
        #[arg(long)]
        accept_change: bool,
    },
    /// Disable a configured tag, even when Ollama is offline
    Disable { tag: String },
    /// Inspect the local profile, installed models and optional host offer, without inference
    #[command(visible_alias = "doctor")]
    Mechanic,
    /// Check host compatibility without sending model names or claiming a job
    Status {
        #[arg(long, conflicts_with = "staging")]
        local: bool,
        #[arg(long)]
        staging: bool,
    },
    /// Manage personal provider credentials in the OS credential store
    #[command(subcommand)]
    Credentials(credentials::Command),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u32,
    providers: Providers,
    execution: Execution,
    models: Vec<Model>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Providers {
    ollama: Provider,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Provider {
    enabled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Execution {
    max_concurrent_inferences: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    provider: String,
    model: String,
    digest: String,
    enabled: bool,
}

impl Config {
    fn decode(doc: &DocumentMut) -> Result<Self> {
        let cfg: Self = toml_edit::de::from_document(doc.clone())
            .map_err(|_| anyhow!("Unexpected connect.toml fields. Use the version 1 schema."))?;
        ensure!(cfg.version == 1, "Unsupported connect.toml version");
        ensure!(
            cfg.execution.max_concurrent_inferences == 1,
            "Only one active inference is supported"
        );
        ensure!(
            !cfg.models.is_empty()
                && cfg.models.len() <= MAX_MODELS
                && doc.get("models").is_some_and(Item::is_array_of_tables),
            "Expected 1–128 [[models]] entries"
        );
        for (i, m) in cfg.models.iter().enumerate() {
            ensure!(
                m.provider == "ollama"
                    && ollama::valid_name(&m.model)
                    && m.digest
                        .strip_prefix("sha256:")
                        .is_some_and(|d| d.len() == 64
                            && d.bytes()
                                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))),
                "Invalid model or fingerprint at entry {}",
                i + 1
            );
            ensure!(
                !cfg.models[..i].iter().any(|other| other.model == m.model),
                "Duplicate model entry"
            );
        }
        Ok(cfg)
    }
}

fn entry(tag: &str, digest: &str, enabled: bool) -> toml_edit::Table {
    let mut row = toml_edit::Table::new();
    row["provider"] = toml_edit::value("ollama");
    row["model"] = toml_edit::value(tag);
    row["digest"] = toml_edit::value(digest);
    row["enabled"] = toml_edit::value(enabled);
    row
}
fn initial(inventory: &Inventory, selected: &[String]) -> Result<DocumentMut> {
    let names = inventory.names()?;
    ensure!(
        !selected.is_empty() && selected.iter().all(|s| names.contains(s)),
        "Select at least one installed local model"
    );
    let mut doc = DocumentMut::new();
    doc["version"] = toml_edit::value(1);
    let mut providers = toml_edit::Table::new();
    providers.set_implicit(true);
    providers["ollama"] = Item::Table(toml_edit::Table::new());
    doc["providers"] = Item::Table(providers);
    doc["execution"] = Item::Table(toml_edit::Table::new());
    doc["providers"]["ollama"]["enabled"] = toml_edit::value(true);
    doc["execution"]["max_concurrent_inferences"] = toml_edit::value(1);
    let mut rows = toml_edit::ArrayOfTables::new();
    for tag in names {
        rows.push(entry(
            &tag,
            &inventory.digest(&tag)?,
            selected.contains(&tag),
        ));
    }
    doc["models"] = Item::ArrayOfTables(rows);
    Ok(doc)
}

fn directory() -> Result<PathBuf> {
    let path =
        PathBuf::from(std::env::var_os("HOME").ok_or_else(|| anyhow!("Missing home directory"))?)
            .join(".pitgun");
    ensure!(path.is_absolute(), "Expected an absolute home directory");
    Ok(path)
}

#[cfg(unix)]
fn validate_dir(path: &Path, create: bool) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    if create {
        match fs::DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    let stat = match fs::symlink_metadata(path) {
        Err(e) if !create && e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    ensure!(
        stat.is_dir()
            && stat.uid() == rustix::process::getuid().as_raw()
            && stat.mode() & 0o077 == 0,
        "Expected a private ~/.pitgun directory (0700)"
    );
    Ok(())
}
#[cfg(not(unix))]
fn validate_dir(_: &Path, _: bool) -> Result<()> {
    anyhow::bail!("Local profiles require Unix")
}

pub(super) fn private_directory() -> Result<PathBuf> {
    let dir = directory()?;
    validate_dir(&dir, true)?;
    Ok(dir)
}

fn contents(dir: &Path) -> Result<Option<Vec<u8>>> {
    validate_dir(dir, false)?;
    let path = dir.join("connect.toml");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(_) => super::read_private_bounded(&path, MAX_BYTES)
            .map(Some)
            .map_err(|_| anyhow!("Expected a private regular connect.toml (0600, at most 64 KiB)")),
        Err(e) => Err(e.into()),
    }
}

// Missing profiles preserve the original guided pairing. An unreadable or
// invalid file is never treated as missing. A session owns an immutable snapshot.
pub(super) struct Profile {
    dir: PathBuf,
    original: Option<Vec<u8>>,
    config: Option<Config>,
}

fn document(raw: &[u8]) -> Result<DocumentMut> {
    std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("Malformed connect.toml. Check TOML syntax."))
}

impl Profile {
    pub(super) fn load() -> Result<Self> {
        Self::at(directory()?)
    }
    fn at(dir: PathBuf) -> Result<Self> {
        let original = contents(&dir)?;
        let config = original
            .as_deref()
            .map(|raw| Config::decode(&document(raw)?))
            .transpose()?;
        Ok(Self {
            dir,
            original,
            config,
        })
    }

    pub(super) fn for_pairing(&self) -> Result<Self> {
        use std::io::IsTerminal;
        self.unchanged()?;
        if self.original.is_none() {
            ensure!(
                io::stdin().is_terminal(),
                "Select models first with pitgun connect init --model TAG"
            );
            let inventory = Inventory::load()?;
            println!("Choose which installed models Pitgun Connect may use.");
            let selected = choose(&inventory, io::stdin().lock())?;
            ensure!((1..=16).contains(&selected.len()), "Select 1 to 16 models.");
            self.write(initial(&inventory, &selected)?)?;
            println!("Saved ~/.pitgun/connect.toml. Review later with pitgun connect models.");
        }
        Self::at(self.dir.clone())
    }

    pub(super) fn unchanged(&self) -> Result<()> {
        ensure!(
            contents(&self.dir)? == self.original,
            "Connect profile changed. Disconnect and pair again."
        );
        Ok(())
    }

    pub(super) fn allow(&self, model: &str, digest: &str) -> Result<()> {
        let Some(cfg) = &self.config else {
            return Ok(());
        };
        ensure!(
            cfg.providers.ollama.enabled,
            "Ollama disabled in connect.toml"
        );
        let entry = cfg
            .models
            .iter()
            .find(|entry| entry.model == model && entry.enabled)
            .ok_or_else(|| anyhow!("Model not enabled. Inspect with pitgun connect models."))?;
        ensure!(
            entry.digest == digest,
            "Model fingerprint changed. Review it with pitgun connect models."
        );
        Ok(())
    }
    // Never export an unconfigured inventory, including in legacy guided mode.
    pub(super) fn enabled(&self, inventory: &Inventory) -> Result<Vec<Identity>> {
        let cfg = self
            .config
            .as_ref()
            .context("Run pitgun connect init to select models for this host")?;
        let mut models = Vec::new();
        for m in cfg.models.iter().filter(|m| m.enabled) {
            self.allow(&m.model, &m.digest)?;
            let identity = Identity::Ollama {
                label: m.model.clone(),
                model_digest: m.digest.clone(),
            };
            inventory.check(&identity)?;
            models.push(identity);
        }
        ensure!(
            (1..=16).contains(&models.len()),
            "Enable 1 to 16 installed models for this host"
        );
        Ok(models)
    }

    pub(super) fn check(&self, identity: &Identity) -> Result<()> {
        if let Identity::Ollama {
            label,
            model_digest,
        } = identity
        {
            self.allow(label, model_digest)?;
        }
        Ok(())
    }

    fn write(&self, doc: DocumentMut) -> Result<()> {
        use tempfile::NamedTempFile;
        let text = doc.to_string();
        ensure!(text.len() as u64 <= MAX_BYTES, "Profile too large");
        Config::decode(&document(text.as_bytes())?)?;
        validate_dir(&self.dir, true)?;
        let path = self.dir.join("connect.toml");
        let directory = fs::File::open(&self.dir)?;
        directory.try_lock().context("Profile is being updated")?;
        self.unchanged()?;
        let mut file = NamedTempFile::new_in(&self.dir)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        if self.original.is_none() {
            file.persist_noclobber(path)?;
        } else {
            file.persist(path)?;
        }
        directory.sync_all()?;
        Ok(())
    }

    fn set(&self, tag: &str, inventory: Option<&Inventory>, accept_change: bool) -> Result<()> {
        let cfg = self
            .config
            .as_ref()
            .context("Run pitgun connect init first")?;
        let mut doc = document(self.original.as_deref().context("Missing profile")?)?;
        let entries = doc["models"]
            .as_array_of_tables_mut()
            .context("Invalid models")?;
        let pin = inventory.map(|i| i.digest(tag)).transpose()?;
        if let Some(index) = cfg.models.iter().position(|m| m.model == tag) {
            let entry = entries.get_mut(index).context("Missing model entry")?;
            if let Some(digest) = pin.as_ref().filter(|d| **d != cfg.models[index].digest) {
                ensure!(accept_change,
                    "Changed fingerprint. Inspect with pitgun connect models, then enable with --accept-change."
                );
                entry["digest"] = toml_edit::value(digest.as_str());
            }
            entry["enabled"] = toml_edit::value(pin.is_some());
        } else {
            let digest = pin.context("Unknown model in connect.toml")?;
            entries.push(entry(tag, &digest, true));
        }
        self.write(doc)
    }
}

fn choose(inventory: &Inventory, input: impl io::BufRead) -> Result<Vec<String>> {
    let names = inventory.names()?;
    ensure!(
        !names.is_empty(),
        "No eligible local Ollama models installed"
    );
    for (i, name) in names.iter().enumerate() {
        println!("  {}  {name}", i + 1);
    }
    print!("Enable models by number (comma-separated, e.g. 1,2): ");
    io::stdout().flush()?;
    let mut selection = String::new();
    use std::io::BufRead;
    input.take(1025).read_line(&mut selection)?;
    ensure!(selection.len() <= 1024, "Selection too long");
    selection
        .trim()
        .split(',')
        .map(|s| {
            s.trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| names.get(i))
                .cloned()
                .context("Invalid selection. No file written.")
        })
        .collect()
}

fn show(profile: &Profile, inventory: &Inventory, diagnostic: bool) -> Result<()> {
    let mut names = inventory.names()?;
    println!("Ollama             {} installed local models", names.len());
    if let Some(cfg) = &profile.config {
        for entry in &cfg.models {
            if !names.contains(&entry.model) {
                names.push(entry.model.clone());
            }
        }
    }
    let mut available = 0;
    let mut broken = false;
    for name in names {
        let entry = profile
            .config
            .as_ref()
            .and_then(|c| c.models.iter().find(|m| m.model == name));
        let installed = inventory.digest(&name).ok();
        let state = match entry {
            None if profile.config.is_none() => {
                available += 1;
                "guided"
            }
            None => "not enabled",
            Some(m) if !m.enabled => "disabled",
            Some(_) if installed.is_none() => {
                broken = true;
                "missing"
            }
            Some(m) if Some(&m.digest) != installed.as_ref() => {
                broken = true;
                "changed"
            }
            Some(_)
                if profile
                    .config
                    .as_ref()
                    .is_some_and(|cfg| !cfg.providers.ollama.enabled) =>
            {
                "provider disabled"
            }
            _ => {
                available += 1;
                "enabled"
            }
        };
        println!(
            "  {name:<24} {state:<18} {}",
            installed.as_deref().map(|s| &s[7..19]).unwrap_or("-")
        );
        if let (Some(entry), Some(installed), "changed") = (entry, installed, state) {
            println!(
                "    pinned     {}\n    installed  {}",
                entry.digest, installed
            );
        }
    }
    if diagnostic {
        ensure!(!broken, "Review missing or changed models before pairing.");
        ensure!(
            available > 0,
            "No local model enabled. Check Ollama and pitgun connect models."
        );
    }
    Ok(())
}

pub(super) fn run(cmd: Command, adapters: &[Adapter]) -> Result<()> {
    use Command::*;
    if let Credentials(action) = cmd {
        return credentials::run(action);
    }
    if let Status { local, staging } = cmd {
        let target = super::destination(
            local,
            staging,
            false,
            std::env::var_os("PITGUN_MCP_LOCAL_PORT").is_some(),
        )?;
        return match target {
            None => super::pair::inspect(adapters, None),
            Some(target) => super::pair::inspect_team(adapters, target),
        };
    }
    let profile = Profile::load()?;
    match cmd {
        Init { models } => {
            ensure!(
                profile.original.is_none(),
                "connect.toml already exists. Use enable or disable."
            );
            let inventory = Inventory::load()?;
            let selected = if models.is_empty() {
                choose(&inventory, io::stdin().lock())?
            } else {
                models
            };
            profile.write(initial(&inventory, &selected)?)?;
            println!("Saved ~/.pitgun/connect.toml. Run pitgun connect mechanic.");
        }
        Enable { tag, accept_change } => {
            profile.set(&tag, Some(&Inventory::load()?), accept_change)?;
            println!("Enabled {tag}. Restart any active participant.");
        }
        Disable { tag } => {
            profile.set(&tag, None, false)?;
            println!("Disabled {tag}. Restart any active participant.");
        }
        Models | Mechanic => {
            let diagnostic = matches!(cmd, Mechanic);
            if diagnostic {
                println!("PITGUN CONNECT  /  Mechanical inspection");
            }
            println!(
                "Configuration      {}",
                if profile.config.is_some() {
                    "connect.toml v1"
                } else {
                    "Guided pairing (no profile)"
                }
            );
            let inventory = Inventory::load()?;
            show(&profile, &inventory, diagnostic)?;
            if diagnostic {
                super::pair::inspect(adapters, Some((&profile, &inventory)))?;
                println!("Local checks passed. No inference or job claim.");
            }
        }
        Status { .. } | Credentials(_) => unreachable!(),
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::{symlink, PermissionsExt};
    fn inventory() -> Inventory {
        Inventory::fixture(json!({"models":[
            {"name":"one:1","digest":"a".repeat(64)},
            {"name":"two:2","digest":"b".repeat(64)},
            {"name":"hidden:cloud","digest":"c".repeat(64)},
            {"name":"remote","remote_host":"remote","digest":"d".repeat(64)}
        ]}))
    }
    fn profile() -> DocumentMut {
        initial(&inventory(), &["one:1".to_string()]).unwrap()
    }

    #[test]
    fn selection_rejects_empty_partial_and_remote() {
        let inv = inventory();
        assert_eq!(choose(&inv, &b"2, 1\n"[..]).unwrap(), ["two:2", "one:1"]);
        for s in ["", "0", "1,", "1,3", "1,foo"] {
            assert!(choose(&inv, s.as_bytes()).is_err());
        }
        for name in ["remote", "hidden:cloud", "one", "typo"] {
            assert!(initial(&inv, &[name.into()]).is_err());
        }
    }

    #[test]
    fn strict_schema_and_errors_do_not_echo_untrusted_fields() {
        let raw = profile().to_string();
        assert!(raw.contains("[providers.ollama]"));
        assert!(raw.contains("[[models]]"));
        for bad in [
            raw.replace("version = 1", "version = 2"),
            raw.replace("inferences = 1", "inferences = 2"),
            raw.replace("two:2", "one:1"),
            raw.replace("sha256:", "bad:"),
            raw.replace("provider = \"ollama\"", "provider = \"external\""),
            format!("api_key = \"sensitive-value\"\n{raw}"),
            format!("{raw}\nunknown = \"sensitive-value"),
        ] {
            let err = document(bad.as_bytes())
                .and_then(|d| Config::decode(&d))
                .err()
                .expect("invalid");
            assert!(!format!("{err:#}").contains("sensitive-value"));
        }
    }

    #[test]
    fn permissions_pin_weights_and_revoke_stale_sessions() -> Result<()> {
        let home = tempfile::tempdir()?;
        let dir = home.path().join(".pitgun");
        let load = || Profile::at(dir.clone());
        let no_profile = load()?;
        let inv = inventory();
        let first = inv.digest("one:1")?;
        no_profile.allow("one:1", &first)?;
        assert!(no_profile.enabled(&inv).is_err());
        no_profile.write(profile())?;
        assert!(no_profile.unchanged().is_err());
        assert!(no_profile.write(profile()).is_err());
        assert_eq!(dir.metadata()?.permissions().mode() & 0o777, 0o700);
        let path = dir.join("connect.toml");
        assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
        let profile = load()?;
        profile.allow("one:1", &first)?;
        assert_eq!(profile.enabled(&inv)?.len(), 1);
        assert!(profile.allow("two:2", &inv.digest("two:2")?).is_err());
        assert!(profile.allow("unknown", &first).is_err());
        let changed = Inventory::fixture(json!({"models":[
            {"name":"one:1","digest":"c".repeat(64)},
            {"name":"new:3","digest":"e".repeat(64)}
        ]}));
        let second = changed.digest("one:1")?;
        assert!(profile.enabled(&changed).is_err());
        assert!(profile.allow("one:1", &second).is_err());
        assert!(show(&profile, &changed, true).is_err());
        assert!(profile.set("one:1", Some(&changed), false).is_err());
        profile.unchanged()?;
        profile.set("one:1", Some(&changed), true)?;
        assert!(profile.unchanged().is_err());
        assert!(profile.set("two:2", Some(&inv), false).is_err());
        load()?.allow("one:1", &second)?;
        load()?.set("new:3", Some(&changed), false)?;
        load()?.allow("new:3", &changed.digest("new:3")?)?;
        load()?.set("one:1", None, false)?;
        assert!(load()?.allow("one:1", &second).is_err());
        assert!(show(&load()?, &inv, true).is_err());
        let current = load()?;
        fs::remove_file(path)?;
        assert!(current.unchanged().is_err());
        Ok(())
    }

    #[test]
    fn unsafe_files_fail_closed_and_global_switch_wins() -> Result<()> {
        let home = tempfile::tempdir()?;
        let dir = home.path().join(".pitgun");
        let load = || Profile::at(dir.clone());
        let mut doc = profile();
        doc["providers"]["ollama"]["enabled"] = toml_edit::value(false);
        load()?.write(doc)?;
        assert!(load()?
            .allow("one:1", &inventory().digest("one:1")?)
            .is_err());
        let file = dir.join("connect.toml");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
        assert!(load().is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
        let other = dir.join("other");
        fs::rename(&file, &other)?;
        symlink(&other, &file)?;
        assert!(load().is_err());
        fs::remove_file(file)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?;
        assert!(load().is_err());
        assert!(Profile::at(home.path().join("alias")).is_ok());
        symlink(&dir, home.path().join("alias"))?;
        assert!(Profile::at(home.path().join("alias")).is_err());
        Ok(())
    }
}
