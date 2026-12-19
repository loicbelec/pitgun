//! Single-user loopback rehearsal. No hosted exchange, no bearer on disk.
use super::{ollama, parse, participant, transport::now, Identity, LIMIT, LOCAL};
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

#[cfg(unix)]
pub(super) fn run(model: String) -> Result<()> {
    use std::{
        fs::{self, DirBuilder},
        os::unix::fs::{DirBuilderExt, MetadataExt},
        path::PathBuf,
    };
    ensure!(
        ollama::installed()?.contains(&model),
        "Choose an installed model with --list-models."
    );
    let port = env::var("PITGUN_MCP_LOCAL_PORT")
        .unwrap_or_else(|_| "5316".into())
        .parse::<u16>()?;
    ensure!(port >= 1024, "Invalid local playtest port");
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
    println!("Pair {model} for local strategy on port {port}. Enter the code from HQ → Engineering Team → Pitgun Connect.");
    let code = read_code(io::stdin().lock())?;
    let reply = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(3))
        .build()?
        .post(format!("http://127.0.0.1:{port}/__pitgun-connect/redeem"))
        .json(&serde_json::json!({"model":model,"code":code}))
        .send()
        .map_err(|_| anyhow!("Local playtest unavailable."))?;
    ensure!(
        reply.status() == 200,
        "Pairing failed. Check the model and request a new code in HQ."
    );
    let mut raw = Vec::new();
    reply.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 <= LIMIT, "Invalid pairing response");
    let time = now()?;
    let (config, _) = parse(&raw, time)?;
    ensure!(
        config.schema == LOCAL
            && matches!(&config.identity,Identity::Ollama{label,..} if label==&model)
            && config
                .expires_at_ms
                .is_some_and(|expires| expires <= time + 86_400_000),
        "Unexpected local assignment"
    );
    ollama::prepare(&config.identity)?;
    println!("Local model prepared. Keep this window open. Disconnect in HQ to revoke access.");
    participant::run(config, false, participant::Source::Paired(&dir))
}
#[cfg(not(unix))]
pub(super) fn run(_: String) -> Result<()> {
    anyhow::bail!("Pairing requires Unix")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_code_keeps_leading_zeroes() {
        assert_eq!(read_code(&b"00123456\r\n"[..]).unwrap(), "00123456");
        for code in ["", "123", "123456789", "12abcd34", " 12345678"] {
            assert!(read_code(code.as_bytes()).is_err());
        }
    }
}
