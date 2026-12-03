use std::sync::Arc;

use databuntu_core::{CoreError, CoreResult, ErrorKind, SecretStore};
use keyring_core::{CredentialStore, Entry, Error as KeyringError};
use secrecy::{ExposeSecret, SecretString};

const SERVICE: &str = "databuntu";

pub struct KeyringStore {
    store: Option<Arc<CredentialStore>>,
}

impl KeyringStore {
    pub fn system() -> Self {
        match zbus_secret_service_keyring_store::Store::new() {
            Ok(store) => Self { store: Some(store) },
            Err(err) => {
                tracing::warn!(error = %err, "secret service is not available");
                Self { store: None }
            }
        }
    }

    fn entry(&self, key: &str) -> CoreResult<Entry> {
        let store = self.store.as_ref().ok_or_else(|| {
            CoreError::new(
                ErrorKind::SecretStorageUnavailable,
                "secret service is not available",
            )
        })?;
        Entry::new_in_store(store, SERVICE, key).map_err(map_keyring_error)
    }
}

fn map_keyring_error(err: KeyringError) -> CoreError {
    let kind = match err {
        KeyringError::NoStorageAccess(_) | KeyringError::PlatformFailure(_) => {
            ErrorKind::SecretStorageUnavailable
        }
        _ => ErrorKind::Internal,
    };
    CoreError::new(kind, format!("keyring: {err}"))
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> CoreResult<Option<SecretString>> {
        match self.entry(key)?.get_password() {
            Ok(password) => Ok(Some(SecretString::from(password))),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(err) => Err(map_keyring_error(err)),
        }
    }

    fn set(&self, key: &str, secret: &SecretString) -> CoreResult<()> {
        self.entry(key)?
            .set_password(secret.expose_secret())
            .map_err(map_keyring_error)
    }

    fn delete(&self, key: &str) -> CoreResult<()> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(err) => Err(map_keyring_error(err)),
        }
    }
}
