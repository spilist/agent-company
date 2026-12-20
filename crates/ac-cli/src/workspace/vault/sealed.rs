use super::{LIMIT, Result};
use crate::storage;
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Payload},
};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

// Each envelope starts with its key slot and a 96-bit nonce, followed by
// AES-256-GCM ciphertext and tag. A key is used for one encryption only.
pub(super) struct Vault {
    scope: String,
    id: String,
    keys: PathBuf,
    data: PathBuf,
    _lock: File,
}

impl Vault {
    pub fn open(slug: &str, destination: &str, create: bool) -> Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?);
        Self::under(&home, slug, destination, create, false, None)
    }

    // While another writer holds the lock, `cancelled` waits briefly and
    // reports whether the caller gave up, so the wait can end with no change.
    pub fn open_unless(
        slug: &str,
        destination: &str,
        cancelled: &mut dyn FnMut() -> bool,
    ) -> Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?);
        Self::under(&home, slug, destination, true, false, Some(cancelled))
    }

    pub fn open_for_reading(home: &Path, slug: &str, destination: &str) -> Result<Self> {
        Self::under(home, slug, destination, false, true, None)
    }

    #[cfg(test)]
    pub(super) fn open_for_test(home: &Path, slug: &str, destination: &str) -> Result<Self> {
        Self::under(home, slug, destination, true, false, None)
    }

    fn under(
        home: &Path,
        slug: &str,
        destination: &str,
        create: bool,
        shared: bool,
        cancelled: Option<&mut dyn FnMut() -> bool>,
    ) -> Result<Self> {
        if !home.is_absolute() {
            return Err("Expected absolute HOME".into());
        }
        let keys = home.join(".config/agent-company/vault");
        let data = home.join(".local/share/ac-vault");
        for dir in [&keys, &data] {
            if create {
                storage::create_directory(dir)?;
            }
            private(dir, true)?;
        }
        if fs::canonicalize(&keys)? == fs::canonicalize(&data)? {
            return Err("Separate key storage required".into());
        }
        let lock = File::open(&keys)?;
        match (shared, cancelled) {
            (true, _) => lock.lock_shared()?,
            (false, None) => lock.lock()?,
            (false, Some(cancelled)) => loop {
                match lock.try_lock() {
                    Ok(()) => break,
                    Err(std::fs::TryLockError::WouldBlock) if !cancelled() => (),
                    Err(std::fs::TryLockError::WouldBlock) => {
                        return Err(super::hidden::CANCELLED.into());
                    }
                    Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
                }
            },
        }
        let scope = format!("ac-vault-v1/{slug}/{destination}");
        let id = storage::digest(scope.as_bytes());
        Ok(Self {
            scope,
            id,
            keys,
            data,
            _lock: lock,
        })
    }

    fn key(&self, slot: u8) -> PathBuf {
        self.keys.join(format!("{}.{}", self.id, slot))
    }

    fn current(&self) -> Result<(u8, Vec<u8>)> {
        let body = read(&self.data.join(&self.id), LIMIT + 29)?;
        let [slot @ 0..=1, rest @ ..] = body.as_slice() else {
            return Err("Invalid encrypted settings".into());
        };
        let (nonce, msg) = rest.split_at_checked(12).ok_or("Missing nonce")?;
        let nonce: [u8; 12] = nonce.try_into()?;
        let key = read(&self.key(*slot), 32)?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "Invalid local key")?;
        let plain = cipher
            .decrypt(
                &nonce.into(),
                Payload {
                    msg,
                    aad: self.scope.as_bytes(),
                },
            )
            .map_err(|_| "Cannot authenticate vault entry")?;
        Ok((*slot, plain))
    }

    pub fn exists(&self) -> bool {
        self.data.join(&self.id).symlink_metadata().is_ok()
    }

    pub fn read(&self) -> Result<Vec<u8>> {
        Ok(self.current()?.1)
    }

    // Stage and sync the inactive key before switching the envelope by rename.
    // The previous key remains usable until that switch is durable. A crash
    // leaves at most one unused key per scope and one staging file per root.
    pub fn replace(&self, input: Option<&[u8]>) -> Result<Vec<u8>> {
        let path = self.data.join(&self.id);
        let (slot, old) = match path.symlink_metadata() {
            Ok(_) => {
                let (active, plain) = self.current()?;
                (1 - active, plain)
            }
            Err(e) if e.kind() == ErrorKind::NotFound && input.is_some() => {
                if fs::read_dir(&self.data)?.take(256).count() == 256
                    || fs::read_dir(&self.keys)?.take(512).count() == 512
                {
                    return Err("Vault full, remove an unused destination first".into());
                }
                (0, Vec::new())
            }
            Err(e) => return Err(e.into()),
        };
        let msg = input.unwrap_or(&old);
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|_| "Random key generation failed")?;
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|_| "Random nonce generation failed")?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "Invalid key")?;
        let encrypted = cipher
            .encrypt(
                &nonce.into(),
                Payload {
                    msg,
                    aad: self.scope.as_bytes(),
                },
            )
            .map_err(|_| "Vault encryption failed")?;
        let body = [&[slot][..], &nonce, &encrypted].concat();
        atomic(&self.key(slot), &key)?;
        atomic(&path, &body)?;
        let checked = self.read()?;
        if checked != msg {
            return Err("Vault read-back failed".into());
        }
        remove(&self.key(1 - slot))?;
        File::open(&self.keys)?.sync_all()?;
        Ok(checked)
    }

    pub fn delete(&self) -> Result<()> {
        remove(&self.data.join(&self.id))?;
        File::open(&self.data)?.sync_all()?;
        for slot in 0..=1 {
            remove(&self.key(slot))?;
        }
        File::open(&self.keys)?.sync_all()?;
        Ok(())
    }
}

fn private(path: &Path, dir: bool) -> Result<()> {
    let meta = path.symlink_metadata()?;
    if meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
        || if dir {
            !meta.is_dir()
        } else {
            !meta.is_file() || meta.nlink() != 1
        }
    {
        return Err("Expected private vault paths owned by this account".into());
    }
    Ok(())
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    private(path, false)?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err("Oversized vault file".into());
    }
    Ok(bytes)
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap();
    let tmp = dir.join(".pending");
    remove(&tmp)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, path)?;
    File::open(dir)?.sync_all()?;
    Ok(())
}
