//! The `Secrets` port (spec 0013): values that must never sit in plain text
//! on disk. `sy-infra` implements it on the OS keychain. Blocking.

/// A secret store failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("secure storage: {0}")]
pub struct SecretError(pub String);

/// The OS secure storage.
pub trait Secrets: Send + Sync {
    /// Store `value` under `account`, replacing any value there.
    fn set(&self, account: &str, value: &str) -> Result<(), SecretError>;
    /// The value under `account`, if any.
    fn get(&self, account: &str) -> Result<Option<String>, SecretError>;
    /// Remove `account`; a missing one is fine.
    fn delete(&self, account: &str) -> Result<(), SecretError>;
}

/// The keychain account for a project variable.
pub fn env_account(project_id: &str, name: &str) -> String {
    format!("env/{project_id}/{name}")
}
