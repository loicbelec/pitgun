//! One private write before any claim. A crash never authorizes another inference.
use super::participant::Job;
use anyhow::Result;
use std::path::Path;

#[cfg(unix)]
pub(super) fn reserve(parent: &Path, job: &Job) -> Result<bool> {
    use anyhow::{anyhow, ensure};
    use pitgun_contract::Digest;
    use rustix::fs::{open, openat, Mode, OFlags};
    use std::{
        fs::{DirBuilder, File},
        io::{ErrorKind, Write},
        os::unix::fs::{DirBuilderExt, MetadataExt},
    };
    let dir = parent.join("standalone-runner");
    match DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => File::open(parent)?.sync_all()?,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    let private = OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let directory = File::from(open(
        &dir,
        private | OFlags::DIRECTORY | OFlags::RDONLY,
        Mode::empty(),
    )?);
    let meta = directory.metadata()?;
    ensure!(
        meta.uid() == rustix::process::getuid().as_raw() && meta.mode() & 0o077 == 0,
        "Expected private attempt directory"
    );
    // Match the SDK participant key, independent of model, PID or connection token.
    let key = Digest::from_bytes(
        format!("{}:{}:{}", job.run_id, job.job_id, job.request_digest).as_bytes(),
    )
    .to_string();
    let name = format!("{}.attempt.json", &key[7..]);
    let mut file = match openat(
        &directory,
        name,
        private | OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY,
        Mode::RUSR | Mode::WUSR,
    ) {
        Ok(fd) => File::from(fd),
        Err(rustix::io::Errno::EXIST) => return Ok(false),
        Err(_) => return Err(anyhow!("Cannot reserve a single attempt")),
    };
    let marker = serde_json::json!({"schema":"pitgun.local-runner-attempt/v1","run_id":job.run_id,
        "job_id":job.job_id,"request_digest":job.request_digest,"expires_at_ms":job.expires_at_ms});
    writeln!(file, "{marker}")?;
    file.sync_all()?;
    directory.sync_all()?;
    Ok(true)
}

#[cfg(not(unix))]
pub(super) fn reserve(_: &Path, _: &Job) -> Result<bool> {
    anyhow::bail!("Private files require Unix")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    #[test]
    fn restart_cannot_create_a_second_attempt_even_after_a_partial_write() {
        let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        fs::create_dir(&root).unwrap();
        let job = serde_json::from_value(serde_json::json!({
            "run_id":"run","job_id":"one","request_digest":format!("sha256:{}","a".repeat(64)),
            "controller_identity":{"provider":"mcp-reference","label":"fixture"},"expires_at_ms":123
        }))
        .unwrap();
        assert!(reserve(&root, &job).unwrap());
        assert!(!reserve(&root, &job).unwrap());
        let dir = root.join("standalone-runner");
        let marker = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        assert_eq!(
            fs::metadata(&marker).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::write(&marker, "").unwrap();
        assert!(!reserve(&root, &job).unwrap());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(reserve(&root, &job).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
