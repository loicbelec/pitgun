//! Credential provisioning only. No provider credential enters a job or profile.
#[cfg(any(test, target_os = "macos"))]
use anyhow::ensure;
use anyhow::Result;
#[cfg(any(test, target_os = "macos"))]
use std::io::Read;
#[cfg(target_os = "macos")]
use std::io::{self, IsTerminal};
#[cfg(any(test, target_os = "macos"))]
use zeroize::Zeroizing;

#[derive(Debug, clap::Subcommand)]
pub(super) enum Command {
    /// Save or replace a credential. Prompts without echo by default
    Set {
        provider: Provider,
        /// Read one secret from a pipe instead of prompting
        #[arg(long)]
        stdin: bool,
    },
    /// Check presence without displaying the credential
    Status { provider: Provider },
    /// Delete the personal credential for this provider
    Remove { provider: Provider },
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(super) enum Provider {
    Openai,
    #[value(alias = "gemini")]
    Google,
}

#[cfg(any(test, target_os = "macos"))]
fn validate(value: &[u8]) -> Result<()> {
    ensure!(
        (1..=4096).contains(&value.len()) && value.iter().all(u8::is_ascii_graphic),
        "Expected one non-empty provider key (at most 4096 bytes)"
    );
    Ok(())
}

#[cfg(any(test, target_os = "macos"))]
fn from_pipe(reader: impl Read) -> Result<Zeroizing<Vec<u8>>> {
    let mut value = Zeroizing::new(Vec::with_capacity(4099));
    reader.take(4099).read_to_end(&mut value)?;
    if value.last() == Some(&b'\n') {
        value.pop();
        if value.last() == Some(&b'\r') {
            value.pop();
        }
    }
    validate(&value)?;
    Ok(value)
}

#[cfg(target_os = "macos")]
pub(super) fn run(cmd: Command) -> Result<()> {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    const SERVICE: &str = "io.pitgun.connect";
    const NOT_FOUND: i32 = -25300; // errSecItemNotFound
    let account = match cmd {
        Command::Set { provider, .. }
        | Command::Status { provider }
        | Command::Remove { provider } => match provider {
            Provider::Openai => "openai",
            Provider::Google => "google",
        },
    };
    let state = match cmd {
        Command::Set { stdin, .. } => {
            let key = if stdin {
                ensure!(
                    !io::stdin().is_terminal(),
                    "Pipe a key or omit --stdin for a hidden prompt"
                );
                from_pipe(io::stdin().lock())?
            } else {
                let key =
                    Zeroizing::new(rpassword::prompt_password("Provider key: ")?.into_bytes());
                validate(&key)?;
                key
            };
            set_generic_password(SERVICE, account, &key)?;
            "stored"
        }
        Command::Status { .. } => {
            match get_generic_password(SERVICE, account).map(Zeroizing::new) {
                Ok(_) => "stored",
                Err(e) if e.code() == NOT_FOUND => "absent",
                Err(e) => return Err(e.into()),
            }
        }
        Command::Remove { .. } => match delete_generic_password(SERVICE, account) {
            Ok(()) => "removed",
            Err(e) if e.code() == NOT_FOUND => "absent",
            Err(e) => return Err(e.into()),
        },
    };
    println!("{account} credential: {state}");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(super) fn run(_: Command) -> Result<()> {
    anyhow::bail!("Credential storage currently requires macOS Keychain. No file fallback.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_malformed_credentials_without_echoing_them() {
        assert_eq!(&**from_pipe(&b"sample\r\n"[..]).unwrap(), b"sample");
        for input in [
            "",
            "\n",
            "sample\nextra",
            "sample secret",
            "sample\0",
            &"x".repeat(4097),
        ] {
            let err = from_pipe(input.as_bytes()).unwrap_err();
            assert!(!err.to_string().contains("sample"));
        }
    }
}
