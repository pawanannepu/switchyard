//! sy-core's `Secrets` port on the OS keychain (spec 0013), plus a private
//! file store for tests and devtools builds (`SWITCHYARD_SECRETS=file`).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

use sy_core::secrets::{SecretError, Secrets};

/// The keychain service every switchyard secret is filed under.
pub const SERVICE: &str = "dev.switchyard.app";

/// The macOS Keychain (Windows Credential Manager, Secret Service elsewhere).
#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainSecrets;

fn err(e: &keyring::Error) -> SecretError {
    SecretError(e.to_string())
}

impl Secrets for KeychainSecrets {
    fn set(&self, account: &str, value: &str) -> Result<(), SecretError> {
        keyring::Entry::new(SERVICE, account)
            .and_then(|e| e.set_password(value))
            .map_err(|e| err(&e))
    }

    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(|e| err(&e))?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(err(&e)),
        }
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(|e| err(&e))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(err(&e)),
        }
    }
}

/// A `0600` JSON file of secrets, for tests and devtools only.
pub struct FileSecrets {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileSecrets {
    /// A store kept in `path`.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    fn read(&self) -> BTreeMap<String, String> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn write(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
        use std::os::unix::fs::OpenOptionsExt;
        let text = serde_json::to_string(map).map_err(|e| SecretError(e.to_string()))?;
        let tmp = self.path.with_extension("tmp");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| SecretError(e.to_string()))?;
        file.write_all(text.as_bytes())
            .map_err(|e| SecretError(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| SecretError(e.to_string()))
    }
}

impl Secrets for FileSecrets {
    fn set(&self, account: &str, value: &str) -> Result<(), SecretError> {
        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut map = self.read();
        map.insert(account.to_owned(), value.to_owned());
        self.write(&map)
    }

    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(self.read().get(account).cloned())
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut map = self.read();
        if map.remove(account).is_some() {
            self.write(&map)?;
        }
        Ok(())
    }
}
