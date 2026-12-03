use std::fs::{self, OpenOptions};
use std::io::{ErrorKind as IoErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::ConnectionConfig;
use crate::error::{CoreError, CoreResult, ErrorKind};

const FORMAT_VERSION: u32 = 1;
const FILE_MODE: u32 = 0o600;
const DIR_MODE: u32 = 0o700;

#[derive(Deserialize)]
struct VersionProbe {
    version: u32,
}

#[derive(Serialize, Deserialize)]
struct StoredConnections {
    version: u32,
    connections: Vec<ConnectionConfig>,
}

pub struct ConnectionStore {
    path: PathBuf,
    write_lock: Mutex<()>,
    write_counter: AtomicU64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LoadOutcome {
    pub connections: Vec<ConnectionConfig>,
    pub recovered_from: Option<PathBuf>,
}

fn io_error(context: &str, path: &Path, err: &std::io::Error) -> CoreError {
    CoreError::new(
        ErrorKind::Internal,
        format!("{context} {}: {err}", path.display()),
    )
}

impl ConnectionStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            write_lock: Mutex::new(()),
            write_counter: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> CoreResult<MutexGuard<'_, ()>> {
        self.write_lock
            .lock()
            .map_err(|_| CoreError::new(ErrorKind::Internal, "connections file lock poisoned"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> CoreResult<LoadOutcome> {
        let raw = match fs::read(&self.path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == IoErrorKind::NotFound => {
                return Ok(LoadOutcome {
                    connections: Vec::new(),
                    recovered_from: None,
                });
            }
            Err(err) => return Err(io_error("cannot read", &self.path, &err)),
        };
        if let Ok(probe) = serde_json::from_slice::<VersionProbe>(&raw)
            && probe.version != FORMAT_VERSION
        {
            return Err(CoreError::new(
                ErrorKind::Internal,
                format!(
                    "{} uses format version {}, this build supports {FORMAT_VERSION}",
                    self.path.display(),
                    probe.version
                ),
            ));
        }
        match serde_json::from_slice::<StoredConnections>(&raw) {
            Ok(stored) => Ok(LoadOutcome {
                connections: stored.connections,
                recovered_from: None,
            }),
            Err(err) => {
                let backup = self.backup_corrupt_file()?;
                tracing::warn!(error = %err, backup = %backup.display(), "connections file was corrupt");
                Ok(LoadOutcome {
                    connections: Vec::new(),
                    recovered_from: Some(backup),
                })
            }
        }
    }

    pub fn list(&self) -> CoreResult<Vec<ConnectionConfig>> {
        Ok(self.load()?.connections)
    }

    pub fn get(&self, id: Uuid) -> CoreResult<ConnectionConfig> {
        self.list()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| {
                CoreError::new(ErrorKind::NotFound, format!("connection {id} not found"))
            })
    }

    pub fn upsert(&self, config: ConnectionConfig) -> CoreResult<ConnectionConfig> {
        config.validate()?;
        let _guard = self.lock()?;
        let mut connections = self.list()?;
        match connections.iter_mut().find(|c| c.id == config.id) {
            Some(existing) => *existing = config.clone(),
            None => connections.push(config.clone()),
        }
        self.write(&connections)?;
        Ok(config)
    }

    pub fn remove(&self, id: Uuid) -> CoreResult<bool> {
        let _guard = self.lock()?;
        let mut connections = self.list()?;
        let before = connections.len();
        connections.retain(|c| c.id != id);
        let removed = connections.len() != before;
        if removed {
            self.write(&connections)?;
        }
        Ok(removed)
    }

    fn write(&self, connections: &[ConnectionConfig]) -> CoreResult<()> {
        let dir = self.path.parent().ok_or_else(|| {
            CoreError::new(
                ErrorKind::Internal,
                "connections file has no parent directory",
            )
        })?;
        fs::create_dir_all(dir).map_err(|e| io_error("cannot create", dir, &e))?;
        fs::set_permissions(dir, fs::Permissions::from_mode(DIR_MODE))
            .map_err(|e| io_error("cannot restrict permissions of", dir, &e))?;

        let body = serde_json::to_vec_pretty(&StoredConnections {
            version: FORMAT_VERSION,
            connections: connections.to_vec(),
        })
        .map_err(|e| CoreError::new(ErrorKind::Internal, e.to_string()))?;

        let sequence = self.write_counter.fetch_add(1, Ordering::Relaxed);
        let tmp = self
            .path
            .with_extension(format!("json.tmp-{}-{sequence}", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(FILE_MODE)
            .open(&tmp)
            .map_err(|e| io_error("cannot write", &tmp, &e))?;
        file.write_all(&body)
            .and_then(|()| file.sync_all())
            .map_err(|e| io_error("cannot write", &tmp, &e))?;
        fs::rename(&tmp, &self.path).map_err(|e| io_error("cannot replace", &self.path, &e))
    }

    fn backup_corrupt_file(&self) -> CoreResult<PathBuf> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        let backup = self.path.with_extension(format!("json.corrupt-{stamp}"));
        fs::rename(&self.path, &backup).map_err(|e| io_error("cannot back up", &self.path, &e))?;
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_in(dir: &tempfile::TempDir) -> ConnectionStore {
        ConnectionStore::new(dir.path().join("databuntu").join("connections.json"))
    }

    fn sample(name: &str) -> ConnectionConfig {
        ConnectionConfig::postgres(name, "localhost", 5432, "app", "alice")
    }

    #[test]
    fn missing_file_loads_as_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outcome = store_in(&dir).load().expect("load");
        assert!(outcome.connections.is_empty());
        assert!(outcome.recovered_from.is_none());
    }

    #[test]
    fn upsert_inserts_then_updates_in_place() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        let first = store.upsert(sample("one")).expect("insert");
        store.upsert(sample("two")).expect("insert");
        let mut renamed = first.clone();
        renamed.name = "renamed".into();
        store.upsert(renamed).expect("update");

        let names: Vec<String> = store
            .list()
            .expect("list")
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["renamed", "two"]);
        assert_eq!(store.get(first.id).expect("get").name, "renamed");
    }

    #[test]
    fn invalid_config_is_not_saved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        let mut bad = sample("bad");
        bad.host = String::new();
        assert_eq!(
            store.upsert(bad).unwrap_err().kind,
            ErrorKind::InvalidConfig
        );
        assert!(!store.path().exists());
    }

    #[test]
    fn remove_reports_whether_anything_was_removed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        let saved = store.upsert(sample("one")).expect("insert");
        assert!(store.remove(saved.id).expect("remove"));
        assert!(!store.remove(saved.id).expect("remove again"));
        assert!(store.list().expect("list").is_empty());
        assert_eq!(store.get(saved.id).unwrap_err().kind, ErrorKind::NotFound);
    }

    #[test]
    fn file_and_directory_are_private() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        store.upsert(sample("one")).expect("insert");
        let file_mode = fs::metadata(store.path())
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        let dir_mode = fs::metadata(store.path().parent().expect("parent"))
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);
        assert_eq!(dir_mode, 0o700);
    }

    #[test]
    fn saved_file_never_contains_a_password_field() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        store.upsert(sample("one")).expect("insert");
        let raw = fs::read_to_string(store.path()).expect("read");
        assert!(raw.contains(r#""version": 1"#));
        assert!(!raw.to_lowercase().contains("password"));
    }

    #[test]
    fn corrupt_file_is_backed_up_and_store_starts_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        fs::create_dir_all(store.path().parent().expect("parent")).expect("mkdir");
        fs::write(store.path(), b"{ not json").expect("write");

        let outcome = store.load().expect("load");
        assert!(outcome.connections.is_empty());
        let backup = outcome.recovered_from.expect("backup path");
        assert_eq!(fs::read(&backup).expect("backup content"), b"{ not json");
        assert!(!store.path().exists());

        store.upsert(sample("fresh")).expect("save after recovery");
        assert_eq!(store.list().expect("list").len(), 1);
    }

    #[test]
    fn newer_format_version_is_refused_rather_than_overwritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store_in(&dir);
        fs::create_dir_all(store.path().parent().expect("parent")).expect("mkdir");
        let future = br#"{"version": 2, "connections": [{"id": "x", "driver": "mysql", "dsn": "new-shape"}]}"#;
        fs::write(store.path(), future).expect("write");
        assert_eq!(store.load().unwrap_err().kind, ErrorKind::Internal);
        assert!(store.upsert(sample("x")).is_err());
        assert_eq!(fs::read(store.path()).expect("read"), future);
        assert!(
            fs::read_dir(store.path().parent().expect("parent"))
                .expect("list")
                .all(|e| !e
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .contains("corrupt"))
        );
    }

    #[test]
    fn concurrent_writers_never_lose_updates_or_corrupt_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = std::sync::Arc::new(store_in(&dir));
        let handles: Vec<_> = (0..16)
            .map(|i| {
                let store = store.clone();
                std::thread::spawn(move || {
                    store.upsert(sample(&format!("conn-{i}"))).expect("upsert");
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("thread");
        }
        let outcome = store.load().expect("load");
        assert!(outcome.recovered_from.is_none());
        assert_eq!(outcome.connections.len(), 16);
    }
}
