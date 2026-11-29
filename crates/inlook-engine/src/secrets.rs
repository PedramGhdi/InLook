//! Where account passwords live: the system keychain, never the database.

use std::collections::HashMap;
use std::sync::Mutex;

const SERVICE: &str = "InLook";

#[derive(Debug, thiserror::Error)]
#[error("couldn't use the system keychain: {0}")]
pub struct SecretError(String);

pub trait Secrets: Send + Sync {
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError>;
    fn get(&self, account: &str) -> Result<Option<String>, SecretError>;
}

/// macOS Keychain, Windows Credential Manager or the Secret Service on Linux.
pub struct Keychain;

impl Secrets for Keychain {
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        keyring::Entry::new(SERVICE, account)
            .and_then(|e| e.set_password(secret))
            .map_err(|e| SecretError(e.to_string()))
    }

    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        let entry = keyring::Entry::new(SERVICE, account).map_err(|e| SecretError(e.to_string()))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretError(e.to_string())),
        }
    }
}

/// Keeps secrets in memory for tests, so they never touch the real keychain.
#[derive(Default)]
pub struct InMemory(Mutex<HashMap<String, String>>);

impl Secrets for InMemory {
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .map_err(|_| SecretError("lock poisoned".into()))?
            .insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        Ok(self
            .0
            .lock()
            .map_err(|_| SecretError("lock poisoned".into()))?
            .get(account)
            .cloned())
    }
}
