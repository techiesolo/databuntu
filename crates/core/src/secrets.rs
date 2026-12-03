use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use secrecy::SecretString;

use crate::error::{CoreError, CoreResult, ErrorKind};

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> CoreResult<Option<SecretString>>;
    fn set(&self, key: &str, secret: &SecretString) -> CoreResult<()>;
    fn delete(&self, key: &str) -> CoreResult<()>;
}

#[derive(Default)]
pub struct MemoryStore {
    secrets: Mutex<HashMap<String, SecretString>>,
}

impl MemoryStore {
    fn lock(&self) -> CoreResult<std::sync::MutexGuard<'_, HashMap<String, SecretString>>> {
        self.secrets
            .lock()
            .map_err(|_| CoreError::new(ErrorKind::Internal, "secret store lock poisoned"))
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> CoreResult<Option<SecretString>> {
        Ok(self.lock()?.get(key).cloned())
    }

    fn set(&self, key: &str, secret: &SecretString) -> CoreResult<()> {
        self.lock()?.insert(key.to_owned(), secret.clone());
        Ok(())
    }

    fn delete(&self, key: &str) -> CoreResult<()> {
        self.lock()?.remove(key);
        Ok(())
    }
}

pub struct FallbackStore {
    primary: Box<dyn SecretStore>,
    memory: MemoryStore,
    primary_available: AtomicBool,
    primary_ever_worked: AtomicBool,
}

impl FallbackStore {
    pub fn new(primary: Box<dyn SecretStore>) -> Self {
        Self {
            primary,
            memory: MemoryStore::default(),
            primary_available: AtomicBool::new(true),
            primary_ever_worked: AtomicBool::new(false),
        }
    }

    pub fn primary_available(&self) -> bool {
        self.primary_available.load(Ordering::Relaxed)
    }

    fn attempt<T>(
        &self,
        on_primary: impl FnOnce(&dyn SecretStore) -> CoreResult<T>,
    ) -> Option<CoreResult<T>> {
        match on_primary(self.primary.as_ref()) {
            Err(err) if err.kind == ErrorKind::SecretStorageUnavailable => {
                if self.primary_available.swap(false, Ordering::Relaxed) {
                    tracing::warn!(error = %err, "system keyring unavailable, keeping passwords in memory only");
                }
                None
            }
            other => {
                self.primary_available.store(true, Ordering::Relaxed);
                self.primary_ever_worked.store(true, Ordering::Relaxed);
                Some(other)
            }
        }
    }
}

impl SecretStore for FallbackStore {
    fn get(&self, key: &str) -> CoreResult<Option<SecretString>> {
        if let Some(found) = self.memory.get(key)? {
            return Ok(Some(found));
        }
        self.attempt(|p| p.get(key)).unwrap_or(Ok(None))
    }

    fn set(&self, key: &str, secret: &SecretString) -> CoreResult<()> {
        match self.attempt(|p| p.set(key, secret)) {
            Some(result) => {
                self.memory.delete(key)?;
                result
            }
            None => self.memory.set(key, secret),
        }
    }

    fn delete(&self, key: &str) -> CoreResult<()> {
        self.memory.delete(key)?;
        match self.attempt(|p| p.delete(key)) {
            Some(result) => result,
            None if self.primary_ever_worked.load(Ordering::Relaxed) => Err(CoreError::new(
                ErrorKind::SecretStorageUnavailable,
                "the system keyring is unavailable, so the saved password could not be removed",
            )),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use secrecy::ExposeSecret;

    use super::*;

    struct UnavailableStore {
        calls: Arc<AtomicUsize>,
    }

    impl UnavailableStore {
        fn fail<T>(&self) -> CoreResult<T> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Err(CoreError::new(
                ErrorKind::SecretStorageUnavailable,
                "no secret service",
            ))
        }
    }

    impl SecretStore for UnavailableStore {
        fn get(&self, _: &str) -> CoreResult<Option<SecretString>> {
            self.fail()
        }
        fn set(&self, _: &str, _: &SecretString) -> CoreResult<()> {
            self.fail()
        }
        fn delete(&self, _: &str) -> CoreResult<()> {
            self.fail()
        }
    }

    struct BrokenStore;

    impl SecretStore for BrokenStore {
        fn get(&self, _: &str) -> CoreResult<Option<SecretString>> {
            Err(CoreError::new(ErrorKind::Internal, "corrupt entry"))
        }
        fn set(&self, _: &str, _: &SecretString) -> CoreResult<()> {
            Ok(())
        }
        fn delete(&self, _: &str) -> CoreResult<()> {
            Ok(())
        }
    }

    #[test]
    fn memory_store_round_trips_and_deletes() {
        let store = MemoryStore::default();
        assert!(store.get("a").expect("get").is_none());
        store.set("a", &SecretString::from("pw")).expect("set");
        assert_eq!(
            store
                .get("a")
                .expect("get")
                .expect("present")
                .expose_secret(),
            "pw"
        );
        store.delete("a").expect("delete");
        store.delete("a").expect("deleting a missing key is fine");
        assert!(store.get("a").expect("get").is_none());
    }

    #[test]
    fn unavailable_primary_falls_back_to_memory() {
        let calls = Arc::new(AtomicUsize::new(0));
        let store = FallbackStore::new(Box::new(UnavailableStore {
            calls: calls.clone(),
        }));
        assert!(store.primary_available());

        store
            .set("conn", &SecretString::from("s3cret"))
            .expect("set falls back");
        assert!(!store.primary_available());
        assert_eq!(
            store
                .get("conn")
                .expect("get")
                .expect("present")
                .expose_secret(),
            "s3cret"
        );
        store
            .delete("conn")
            .expect("delete of a memory-only secret succeeds");
        assert!(store.get("conn").expect("get").is_none());
    }

    #[test]
    fn transient_outage_does_not_hide_keyring_entries_or_fake_deletes() {
        let flaky = FlakyStore::default();
        let state = flaky.state.clone();
        let store = FallbackStore::new(Box::new(flaky));

        store
            .set("conn", &SecretString::from("saved"))
            .expect("set in keyring");
        state.lock().expect("lock").down = true;
        assert!(store.get("conn").expect("get").is_none());
        assert!(!store.primary_available());
        let err = store.delete("conn").expect_err("cannot confirm removal");
        assert_eq!(err.kind, ErrorKind::SecretStorageUnavailable);

        state.lock().expect("lock").down = false;
        assert_eq!(
            store
                .get("conn")
                .expect("get")
                .expect("still in keyring")
                .expose_secret(),
            "saved"
        );
        assert!(store.primary_available());
        store.delete("conn").expect("delete");
        assert!(state.lock().expect("lock").entries.is_empty());
    }

    #[derive(Default)]
    struct FlakyState {
        down: bool,
        entries: HashMap<String, String>,
    }

    #[derive(Default)]
    struct FlakyStore {
        state: Arc<Mutex<FlakyState>>,
    }

    impl FlakyStore {
        fn with<T>(&self, f: impl FnOnce(&mut FlakyState) -> T) -> CoreResult<T> {
            let mut state = self.state.lock().expect("lock");
            if state.down {
                return Err(CoreError::new(
                    ErrorKind::SecretStorageUnavailable,
                    "dbus hiccup",
                ));
            }
            Ok(f(&mut state))
        }
    }

    impl SecretStore for FlakyStore {
        fn get(&self, key: &str) -> CoreResult<Option<SecretString>> {
            self.with(|s| s.entries.get(key).map(|v| SecretString::from(v.clone())))
        }
        fn set(&self, key: &str, secret: &SecretString) -> CoreResult<()> {
            self.with(|s| {
                s.entries
                    .insert(key.to_owned(), secret.expose_secret().to_owned());
            })
        }
        fn delete(&self, key: &str) -> CoreResult<()> {
            self.with(|s| {
                s.entries.remove(key);
            })
        }
    }

    #[test]
    fn other_primary_errors_are_reported_not_hidden() {
        let store = FallbackStore::new(Box::new(BrokenStore));
        let err = store.get("conn").expect_err("error surfaces");
        assert_eq!(err.kind, ErrorKind::Internal);
        assert!(store.primary_available());
    }
}
