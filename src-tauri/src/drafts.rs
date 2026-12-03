use std::fs::{self, OpenOptions};
use std::io::{ErrorKind as IoErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

use databuntu_core::{CoreError, CoreResult, ErrorKind};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ConsoleDraft {
    pub tab_id: Uuid,
    pub connection_id: Uuid,
    pub database: String,
    pub title: String,
    pub sql: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub updated_at_ms: i64,
}

pub struct DraftStore {
    dir: PathBuf,
}

fn io_error(context: &str, err: &std::io::Error) -> CoreError {
    CoreError::new(ErrorKind::Internal, format!("{context}: {err}"))
}

impl DraftStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, tab_id: Uuid) -> PathBuf {
        self.dir.join(format!("{tab_id}.json"))
    }

    pub fn save(&self, draft: &ConsoleDraft) -> CoreResult<()> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| io_error("cannot create drafts directory", &e))?;
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| io_error("cannot restrict drafts directory", &e))?;
        let body = serde_json::to_vec(draft)
            .map_err(|e| CoreError::new(ErrorKind::Internal, e.to_string()))?;
        let final_path = self.path(draft.tab_id);
        let tmp = final_path.with_extension("json.tmp");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| io_error("cannot write draft", &e))?;
        file.write_all(&body)
            .map_err(|e| io_error("cannot write draft", &e))?;
        fs::rename(&tmp, &final_path).map_err(|e| io_error("cannot write draft", &e))
    }

    pub fn list(&self) -> CoreResult<Vec<ConsoleDraft>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == IoErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(io_error("cannot list drafts", &err)),
        };
        let mut drafts: Vec<ConsoleDraft> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|e| fs::read(e.path()).ok())
            .filter_map(|raw| serde_json::from_slice(&raw).ok())
            .collect();
        drafts.sort_by_key(|d| d.updated_at_ms);
        Ok(drafts)
    }

    pub fn delete(&self, tab_id: Uuid) -> CoreResult<()> {
        match fs::remove_file(self.path(tab_id)) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == IoErrorKind::NotFound => Ok(()),
            Err(err) => Err(io_error("cannot delete draft", &err)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(at: i64) -> ConsoleDraft {
        ConsoleDraft {
            tab_id: Uuid::new_v4(),
            connection_id: Uuid::new_v4(),
            database: "app".into(),
            title: "console".into(),
            sql: "select 1".into(),
            updated_at_ms: at,
        }
    }

    #[test]
    fn drafts_round_trip_in_update_order_and_delete() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DraftStore::new(dir.path().join("consoles"));
        assert!(store.list().expect("list").is_empty());
        let later = draft(20);
        let earlier = draft(10);
        store.save(&later).expect("save");
        store.save(&earlier).expect("save");
        assert_eq!(
            store.list().expect("list"),
            vec![earlier.clone(), later.clone()]
        );

        let mut edited = earlier.clone();
        edited.sql = "select 2".into();
        edited.updated_at_ms = 30;
        store.save(&edited).expect("overwrite");
        assert_eq!(store.list().expect("list"), vec![later.clone(), edited]);

        store.delete(later.tab_id).expect("delete");
        store.delete(later.tab_id).expect("delete twice");
        assert_eq!(store.list().expect("list").len(), 1);
        let mode = fs::metadata(store.path(earlier.tab_id))
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn unreadable_draft_files_are_ignored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DraftStore::new(dir.path());
        store.save(&draft(1)).expect("save");
        fs::write(dir.path().join("broken.json"), b"{").expect("write");
        assert_eq!(store.list().expect("list").len(), 1);
    }
}
