use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind as IoErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult, ErrorKind};

pub const DEFAULT_HISTORY_LIMIT: usize = 10_000;

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryStatus {
    Ok,
    Error,
    Cancelled,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: Uuid,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub executed_at_ms: i64,
    pub connection_id: Uuid,
    pub database: String,
    pub sql: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub duration_ms: u64,
    pub status: HistoryStatus,
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    pub rows: Option<u64>,
}

pub struct HistoryStore {
    path: PathBuf,
    limit: usize,
    lock: Mutex<Option<usize>>,
}

fn io_error(context: &str, path: &Path, err: &std::io::Error) -> CoreError {
    CoreError::new(
        ErrorKind::Internal,
        format!("{context} {}: {err}", path.display()),
    )
}

impl HistoryStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self::with_limit(path, DEFAULT_HISTORY_LIMIT)
    }

    pub fn with_limit(path: impl Into<PathBuf>, limit: usize) -> Self {
        Self {
            path: path.into(),
            limit: limit.max(1),
            lock: Mutex::new(None),
        }
    }

    fn guard(&self) -> CoreResult<std::sync::MutexGuard<'_, Option<usize>>> {
        self.lock
            .lock()
            .map_err(|_| CoreError::new(ErrorKind::Internal, "history lock poisoned"))
    }

    fn read_entries(&self) -> CoreResult<Vec<HistoryEntry>> {
        let file = match fs::File::open(&self.path) {
            Ok(file) => file,
            Err(err) if err.kind() == IoErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(io_error("cannot read", &self.path, &err)),
        };
        Ok(BufReader::new(file)
            .split(b'\n')
            .filter_map(Result::ok)
            .filter_map(|line| serde_json::from_slice(&line).ok())
            .collect())
    }

    fn open_for(&self, append: bool) -> CoreResult<fs::File> {
        let dir = self.path.parent().ok_or_else(|| {
            CoreError::new(ErrorKind::Internal, "history file has no parent directory")
        })?;
        fs::create_dir_all(dir).map_err(|e| io_error("cannot create", dir, &e))?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| io_error("cannot restrict permissions of", dir, &e))?;
        let mut options = OpenOptions::new();
        options.create(true).mode(0o600);
        if append {
            options.append(true);
        } else {
            options.write(true).truncate(true);
        }
        let target = if append {
            self.path.clone()
        } else {
            self.path.with_extension("jsonl.tmp")
        };
        options
            .open(&target)
            .map_err(|e| io_error("cannot write", &target, &e))
    }

    fn rewrite(&self, entries: &[HistoryEntry]) -> CoreResult<()> {
        let mut file = self.open_for(false)?;
        for entry in entries {
            let line = serde_json::to_string(entry)
                .map_err(|e| CoreError::new(ErrorKind::Internal, e.to_string()))?;
            writeln!(file, "{line}").map_err(|e| io_error("cannot write", &self.path, &e))?;
        }
        file.sync_all()
            .map_err(|e| io_error("cannot write", &self.path, &e))?;
        let tmp = self.path.with_extension("jsonl.tmp");
        fs::rename(&tmp, &self.path).map_err(|e| io_error("cannot replace", &self.path, &e))
    }

    pub fn append(&self, entry: &HistoryEntry) -> CoreResult<()> {
        let mut count = self.guard()?;
        let current = match *count {
            Some(n) => n,
            None => self.read_entries()?.len(),
        };
        let line = serde_json::to_string(entry)
            .map_err(|e| CoreError::new(ErrorKind::Internal, e.to_string()))?;
        let mut file = self.open_for(true)?;
        writeln!(file, "{line}").map_err(|e| io_error("cannot write", &self.path, &e))?;
        let mut total = current + 1;
        if total > self.limit + self.limit / 10 {
            let entries = self.read_entries()?;
            let keep = &entries[entries.len().saturating_sub(self.limit)..];
            self.rewrite(keep)?;
            total = keep.len();
        }
        *count = Some(total);
        Ok(())
    }

    pub fn search(&self, filter: &str, limit: usize) -> CoreResult<Vec<HistoryEntry>> {
        let _count = self.guard()?;
        let needle = filter.trim().to_lowercase();
        let mut entries = self.read_entries()?;
        entries.reverse();
        Ok(entries
            .into_iter()
            .filter(|e| needle.is_empty() || e.sql.to_lowercase().contains(&needle))
            .take(limit)
            .collect())
    }

    pub fn clear(&self) -> CoreResult<()> {
        let mut count = self.guard()?;
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(err) if err.kind() == IoErrorKind::NotFound => {}
            Err(err) => return Err(io_error("cannot delete", &self.path, &err)),
        }
        *count = Some(0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(sql: &str) -> HistoryEntry {
        HistoryEntry {
            id: Uuid::new_v4(),
            executed_at_ms: 1,
            connection_id: Uuid::nil(),
            database: "app".into(),
            sql: sql.into(),
            duration_ms: 3,
            status: HistoryStatus::Ok,
            rows: Some(1),
        }
    }

    fn store(dir: &tempfile::TempDir, limit: usize) -> HistoryStore {
        HistoryStore::with_limit(dir.path().join("data").join("history.jsonl"), limit)
    }

    #[test]
    fn empty_history_lists_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(store(&dir, 10).search("", 50).expect("search").is_empty());
    }

    #[test]
    fn search_returns_newest_first_and_matches_case_insensitively() {
        let dir = tempfile::tempdir().expect("tempdir");
        let history = store(&dir, 10);
        for sql in ["select 1", "SELECT * FROM users", "update users set x = 1"] {
            history.append(&entry(sql)).expect("append");
        }
        let all: Vec<_> = history
            .search("", 50)
            .expect("search")
            .into_iter()
            .map(|e| e.sql)
            .collect();
        assert_eq!(
            all,
            ["update users set x = 1", "SELECT * FROM users", "select 1"]
        );
        let users: Vec<_> = history
            .search("Users", 50)
            .expect("search")
            .into_iter()
            .map(|e| e.sql)
            .collect();
        assert_eq!(users, ["update users set x = 1", "SELECT * FROM users"]);
        assert_eq!(history.search("", 1).expect("search").len(), 1);
    }

    #[test]
    fn rotation_keeps_only_the_newest_entries() {
        let dir = tempfile::tempdir().expect("tempdir");
        let history = store(&dir, 10);
        for i in 0..25 {
            history
                .append(&entry(&format!("select {i}")))
                .expect("append");
        }
        let kept = history.search("", 100).expect("search");
        assert!(kept.len() <= 11, "kept {}", kept.len());
        assert!(kept.len() >= 10);
        assert_eq!(kept[0].sql, "select 24");
        assert!(kept.iter().all(|e| e.sql != "select 0"));
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let dir = tempfile::tempdir().expect("tempdir");
        let history = store(&dir, 10);
        history.append(&entry("select 1")).expect("append");
        let mut file = OpenOptions::new()
            .append(true)
            .open(&history.path)
            .expect("open");
        writeln!(file, "{{ not json").expect("write");
        drop(file);
        history.append(&entry("select 2")).expect("append");
        let sql: Vec<_> = history
            .search("", 10)
            .expect("search")
            .into_iter()
            .map(|e| e.sql)
            .collect();
        assert_eq!(sql, ["select 2", "select 1"]);
    }

    #[test]
    fn invalid_utf8_lines_do_not_hide_later_entries() {
        let dir = tempfile::tempdir().expect("tempdir");
        let history = store(&dir, 10);
        history.append(&entry("select 'trước'")).expect("append");
        let mut file = OpenOptions::new()
            .append(true)
            .open(&history.path)
            .expect("open");
        file.write_all(b"{\"sql\": \"tr\xe1\xbb\n").expect("write");
        drop(file);
        history.append(&entry("select 'sau'")).expect("append");
        let sql: Vec<_> = history
            .search("", 10)
            .expect("search")
            .into_iter()
            .map(|e| e.sql)
            .collect();
        assert_eq!(sql, ["select 'sau'", "select 'trước'"]);
    }

    #[test]
    fn file_is_private_and_clear_removes_everything() {
        let dir = tempfile::tempdir().expect("tempdir");
        let history = store(&dir, 10);
        history.append(&entry("select 1")).expect("append");
        let mode = fs::metadata(&history.path)
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        history.clear().expect("clear");
        assert!(history.search("", 10).expect("search").is_empty());
        history.clear().expect("clearing twice is fine");
    }
}
