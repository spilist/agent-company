use super::{LIMIT, Result};
use crate::storage;
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Payload},
};
use std::{
    collections::{BTreeMap, BTreeSet},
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

    fn scope_path(&self) -> PathBuf {
        self.data.join(format!("{}.scope", self.id))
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
                let entries = fs::read_dir(&self.data)?
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| entry.file_name().to_str().is_some_and(is_id))
                    .count();
                if entries >= 256 || fs::read_dir(&self.keys)?.take(512).count() == 512 {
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
        atomic(&self.scope_path(), self.scope.as_bytes())?;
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
        remove(&self.scope_path())?;
        File::open(&self.data)?.sync_all()?;
        for slot in 0..=1 {
            remove(&self.key(slot))?;
        }
        File::open(&self.keys)?.sync_all()?;
        Ok(())
    }
}

pub fn secret_value_with_inventory_at(
    home: &Path,
    slug: &str,
    destination: &str,
    name: &str,
) -> Result<(String, Vec<String>)> {
    super::validate_target(slug, destination)?;
    if !super::valid_name(name) {
        return Err("Invalid .env name".into());
    }
    let vault = Vault::open_for_reading(home, slug, destination)?;
    let bytes = vault.read()?;
    let parsed = super::settings(&bytes)?;
    let setting = parsed
        .get(name)
        .ok_or("Vault entry lacks the requested setting")?;
    if !setting.ready {
        return Err("Vault setting is empty".into());
    }
    let value = super::decode(&bytes, name)?.ok_or("Vault setting is not a readable value")?;
    let inventory = all_values_under_shared_lock(home)?;
    Ok((value, inventory))
}

pub(super) fn all_values_under_shared_lock(home: &Path) -> Result<Vec<String>> {
    let keys = home.join(".config/agent-company/vault");
    let data = home.join(".local/share/ac-vault");
    if !keys.exists() && !data.exists() {
        return Ok(Vec::new());
    }
    private(&keys, true)?;
    private(&data, true)?;
    let lock = File::open(&keys)?;
    lock.lock_shared()?;

    let mut encrypted = BTreeSet::new();
    let mut scopes = BTreeMap::new();
    for entry in fs::read_dir(&data)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err("Invalid vault inventory name".into());
        };
        if name == ".pending" {
            continue;
        }
        if let Some(id) = name.strip_suffix(".scope") {
            if !is_id(id) {
                return Err("Invalid vault inventory scope".into());
            }
            let scope = String::from_utf8(read(&entry.path(), 256)?)
                .map_err(|_| "Invalid vault inventory scope")?;
            if storage::digest(scope.as_bytes()) != id {
                return Err("Vault inventory scope does not match its entry".into());
            }
            scopes.insert(id.to_owned(), scope);
        } else if is_id(name) {
            encrypted.insert(name.to_owned());
        } else {
            return Err("Unknown file in vault data store".into());
        }
    }
    if encrypted != scopes.keys().cloned().collect() {
        return Err("Vault inventory is incomplete; import or rotate each legacy vault entry before external use".into());
    }

    let mut values = Vec::new();
    for (id, scope) in scopes {
        let vault = Vault {
            scope,
            id,
            keys: keys.clone(),
            data: data.clone(),
            _lock: lock.try_clone()?,
        };
        let document = vault.read()?;
        let settings = super::settings(&document)?;
        for name in settings.keys() {
            if let Some(value) = super::decode(&document, name)? {
                values.push(value);
            }
        }
    }
    Ok(values)
}

fn is_id(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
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
