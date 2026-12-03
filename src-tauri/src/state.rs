use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use databuntu_core::{
    ConnectionConfig, ConnectionStore, CoreError, CoreResult, ErrorKind, FallbackStore,
    HistoryStore, SecretStore,
};
use databuntu_postgres::{PgDriver, PgSession};
use secrecy::SecretString;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::console::Consoles;
use crate::drafts::DraftStore;

struct LiveConnection {
    config: ConnectionConfig,
    password: Option<SecretString>,
    sessions: HashMap<String, Arc<PgSession>>,
}

pub struct AppState {
    pub connections: ConnectionStore,
    pub history: HistoryStore,
    pub drafts: DraftStore,
    pub consoles: Consoles,
    secrets: Arc<FallbackStore>,
    live: Mutex<HashMap<Uuid, LiveConnection>>,
    disconnects: Mutex<HashMap<Uuid, u64>>,
    startup_notice: Option<String>,
}

pub fn data_dir() -> CoreResult<PathBuf> {
    dirs::data_dir()
        .map(|dir| dir.join(databuntu_core::APP_NAME))
        .ok_or_else(|| {
            CoreError::new(
                ErrorKind::Internal,
                "cannot determine the user data directory",
            )
        })
}

pub fn connections_file() -> CoreResult<PathBuf> {
    dirs::config_dir()
        .map(|dir| dir.join(databuntu_core::APP_NAME).join("connections.json"))
        .ok_or_else(|| {
            CoreError::new(
                ErrorKind::Internal,
                "cannot determine the user config directory",
            )
        })
}

fn secret_key(id: Uuid) -> String {
    id.to_string()
}

fn join_error(err: tokio::task::JoinError) -> CoreError {
    CoreError::new(
        ErrorKind::Internal,
        format!("background task failed: {err}"),
    )
}

impl AppState {
    pub fn new(
        connections: ConnectionStore,
        secrets: Box<dyn SecretStore>,
        data_dir: impl Into<PathBuf>,
    ) -> Self {
        let data_dir = data_dir.into();
        let startup_notice = match connections.load() {
            Ok(outcome) => outcome.recovered_from.map(|backup| {
                format!(
                    "The connections file was unreadable and has been moved to {}",
                    backup.display()
                )
            }),
            Err(err) => Some(err.message),
        };
        Self {
            connections,
            history: HistoryStore::new(data_dir.join("history.jsonl")),
            drafts: DraftStore::new(data_dir.join("consoles")),
            consoles: Consoles::default(),
            secrets: Arc::new(FallbackStore::new(secrets)),
            live: Mutex::new(HashMap::new()),
            disconnects: Mutex::new(HashMap::new()),
            startup_notice,
        }
    }

    pub fn startup_notice(&self) -> Option<&str> {
        self.startup_notice.as_deref()
    }

    async fn disconnect_generation(&self, id: Uuid) -> u64 {
        self.disconnects.lock().await.get(&id).copied().unwrap_or(0)
    }

    pub fn secret_storage_available(&self) -> bool {
        self.secrets.primary_available()
    }

    pub async fn load_secret(&self, id: Uuid) -> CoreResult<Option<SecretString>> {
        let secrets = self.secrets.clone();
        tokio::task::spawn_blocking(move || secrets.get(&secret_key(id)))
            .await
            .map_err(join_error)?
    }

    pub async fn store_secret(&self, id: Uuid, secret: SecretString) -> CoreResult<()> {
        let secrets = self.secrets.clone();
        tokio::task::spawn_blocking(move || secrets.set(&secret_key(id), &secret))
            .await
            .map_err(join_error)?
    }

    pub async fn forget_secret(&self, id: Uuid) -> CoreResult<()> {
        let secrets = self.secrets.clone();
        tokio::task::spawn_blocking(move || secrets.delete(&secret_key(id)))
            .await
            .map_err(join_error)?
    }

    pub async fn open_session(
        config: &ConnectionConfig,
        password: Option<SecretString>,
    ) -> CoreResult<PgSession> {
        let had_password = password.is_some();
        PgDriver
            .connect_session(config, password)
            .await
            .map_err(|err| match err.kind {
                ErrorKind::Auth if !had_password => CoreError {
                    kind: ErrorKind::PasswordRequired,
                    ..err
                },
                _ => err,
            })
    }

    pub async fn connect(
        &self,
        id: Uuid,
        password: Option<SecretString>,
    ) -> CoreResult<Arc<PgSession>> {
        if let Some(session) = self.primary_session(id).await {
            return Ok(session);
        }
        let generation = self.disconnect_generation(id).await;
        let config = self.connections.get(id)?;
        let password = match password {
            Some(password) => Some(password),
            None => self.load_secret(id).await?,
        };
        let session = Arc::new(Self::open_session(&config, password.clone()).await?);
        let mut live = self.live.lock().await;
        if self.disconnect_generation(id).await != generation {
            return Err(CoreError::new(
                ErrorKind::NotFound,
                "the connection was closed while it was being opened",
            ));
        }
        let entry = live.entry(id).or_insert_with(|| LiveConnection {
            config: config.clone(),
            password,
            sessions: HashMap::new(),
        });
        Ok(entry
            .sessions
            .entry(config.database.clone())
            .or_insert(session)
            .clone())
    }

    pub async fn disconnect(&self, id: Uuid) -> bool {
        *self.disconnects.lock().await.entry(id).or_insert(0) += 1;
        self.consoles.close_connection(id).await;
        self.live.lock().await.remove(&id).is_some()
    }

    pub async fn open_console_session(&self, id: Uuid, database: &str) -> CoreResult<PgSession> {
        let (config, password) = {
            let live = self.live.lock().await;
            let conn = live.get(&id).ok_or_else(|| {
                CoreError::new(
                    ErrorKind::NotFound,
                    "connect to this connection before running queries",
                )
            })?;
            let mut config = conn.config.clone();
            config.database = database.to_owned();
            (config, conn.password.clone())
        };
        Self::open_session(&config, password).await
    }

    pub async fn is_live(&self, id: Uuid) -> bool {
        self.live.lock().await.contains_key(&id)
    }

    async fn primary_session(&self, id: Uuid) -> Option<Arc<PgSession>> {
        let live = self.live.lock().await;
        let conn = live.get(&id)?;
        conn.sessions.get(&conn.config.database).cloned()
    }

    pub async fn session_for(
        &self,
        id: Uuid,
        database: Option<&str>,
    ) -> CoreResult<Arc<PgSession>> {
        let (config, password) = {
            let live = self.live.lock().await;
            let conn = live
                .get(&id)
                .ok_or_else(|| CoreError::new(ErrorKind::NotFound, "connection is not open"))?;
            let database = database.unwrap_or(&conn.config.database);
            if let Some(session) = conn.sessions.get(database) {
                return Ok(session.clone());
            }
            let mut config = conn.config.clone();
            config.database = database.to_owned();
            (config, conn.password.clone())
        };
        let session = Arc::new(Self::open_session(&config, password).await?);
        let mut live = self.live.lock().await;
        let conn = live
            .get_mut(&id)
            .ok_or_else(|| CoreError::new(ErrorKind::NotFound, "connection was closed"))?;
        Ok(conn
            .sessions
            .entry(config.database.clone())
            .or_insert(session)
            .clone())
    }
}
