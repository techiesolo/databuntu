use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use databuntu_core::{
    CoreError, CoreResult, ErrorKind, ExecuteOptions, HistoryEntry, HistoryStatus, QueryEvent,
    Session, TxStatus,
};
use databuntu_postgres::PgSession;
use serde::Serialize;
use tokio::sync::{Mutex, mpsc};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::state::AppState;

const QUERY_CANCELED: &str = "57014";

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConsolePayload {
    Event {
        event: QueryEvent,
    },
    Finished {
        status: HistoryStatus,
        tx_status: Option<TxStatus>,
        #[cfg_attr(test, ts(type = "number"))]
        elapsed_ms: u64,
    },
    Failed {
        error: CoreError,
    },
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ConsoleMessage {
    pub query_id: Uuid,
    #[cfg_attr(test, ts(type = "number"))]
    pub seq: u64,
    pub payload: ConsolePayload,
}

pub trait MessageSink: Send + Sync + 'static {
    fn send(&self, message: &ConsoleMessage) -> bool;
}

struct Running {
    query_id: Uuid,
    cancel: CancellationToken,
}

struct ConsoleTab {
    connection_id: Uuid,
    database: String,
    session: Arc<PgSession>,
    running: Option<Running>,
}

#[derive(Default)]
pub struct Consoles {
    tabs: Mutex<HashMap<Uuid, ConsoleTab>>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

fn busy() -> CoreError {
    CoreError::new(
        ErrorKind::Busy,
        "a query is already running in this console",
    )
}

struct Outcome {
    status: HistoryStatus,
    rows: Option<u64>,
}

impl Outcome {
    fn observe(&mut self, event: &QueryEvent, cancel_requested: bool) {
        match event {
            QueryEvent::Done { done } => *self.rows.get_or_insert(0) += done.rows,
            QueryEvent::Error { error } if cancel_requested && error.code == QUERY_CANCELED => {
                self.status = HistoryStatus::Cancelled;
            }
            QueryEvent::Error { .. } => self.status = HistoryStatus::Error,
            _ => {}
        }
    }
}

impl Consoles {
    pub async fn session_for_tab(
        &self,
        state: &AppState,
        tab_id: Uuid,
        connection_id: Uuid,
        database: &str,
    ) -> CoreResult<Arc<PgSession>> {
        {
            let tabs = self.tabs.lock().await;
            if let Some(tab) = tabs.get(&tab_id) {
                if tab.running.is_some() {
                    return Err(busy());
                }
                if tab.connection_id == connection_id
                    && tab.database == database
                    && !tab.session.is_closed()
                {
                    return Ok(tab.session.clone());
                }
            }
        }
        let session = Arc::new(state.open_console_session(connection_id, database).await?);
        let mut tabs = self.tabs.lock().await;
        if tabs.get(&tab_id).is_some_and(|t| t.running.is_some()) {
            return Err(busy());
        }
        tabs.insert(
            tab_id,
            ConsoleTab {
                connection_id,
                database: database.to_owned(),
                session: session.clone(),
                running: None,
            },
        );
        Ok(session)
    }

    async fn begin(&self, tab_id: Uuid) -> CoreResult<(Uuid, CancellationToken)> {
        let mut tabs = self.tabs.lock().await;
        let tab = tabs
            .get_mut(&tab_id)
            .ok_or_else(|| CoreError::new(ErrorKind::NotFound, "console session is closed"))?;
        if tab.running.is_some() {
            return Err(busy());
        }
        let query_id = Uuid::new_v4();
        let cancel = CancellationToken::new();
        tab.running = Some(Running {
            query_id,
            cancel: cancel.clone(),
        });
        Ok((query_id, cancel))
    }

    async fn finish(&self, tab_id: Uuid, query_id: Uuid) {
        if let Some(tab) = self.tabs.lock().await.get_mut(&tab_id)
            && tab.running.as_ref().is_some_and(|r| r.query_id == query_id)
        {
            tab.running = None;
        }
    }

    pub async fn session_of(&self, tab_id: Uuid) -> Option<Arc<PgSession>> {
        self.tabs
            .lock()
            .await
            .get(&tab_id)
            .map(|tab| tab.session.clone())
    }

    pub async fn cancel(&self, tab_id: Uuid) -> bool {
        let tabs = self.tabs.lock().await;
        match tabs.get(&tab_id).and_then(|t| t.running.as_ref()) {
            Some(running) => {
                running.cancel.cancel();
                true
            }
            None => false,
        }
    }

    pub async fn close(&self, tab_id: Uuid) -> CoreResult<()> {
        let Some(tab) = self.tabs.lock().await.remove(&tab_id) else {
            return Ok(());
        };
        if let Some(running) = &tab.running {
            running.cancel.cancel();
        }
        if tab
            .session
            .transaction_status()
            .await
            .unwrap_or(TxStatus::Idle)
            != TxStatus::Idle
        {
            let (sink, mut drain) = mpsc::channel(4);
            tokio::spawn(async move { while drain.recv().await.is_some() {} });
            tab.session
                .execute(
                    "rollback",
                    ExecuteOptions::default(),
                    sink,
                    CancellationToken::new(),
                )
                .await?;
        }
        Ok(())
    }

    pub async fn close_connection(&self, connection_id: Uuid) {
        let mut tabs = self.tabs.lock().await;
        tabs.retain(|_, tab| {
            if tab.connection_id != connection_id {
                return true;
            }
            if let Some(running) = &tab.running {
                running.cancel.cancel();
            }
            false
        });
    }
}

fn opens_transaction(sql: &str) -> bool {
    let lowered = sql.to_lowercase();
    lowered
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .collect::<Vec<_>>()
        .windows(2)
        .any(|w| w[0] == "begin" || (w[0] == "start" && w[1] == "transaction"))
        || lowered.trim_end().ends_with("begin")
}

pub struct RunRequest {
    pub tab_id: Uuid,
    pub connection_id: Uuid,
    pub database: String,
    pub sql: String,
    pub options: ExecuteOptions,
}

pub async fn run(
    state: Arc<AppState>,
    request: RunRequest,
    sink: impl MessageSink,
) -> CoreResult<Uuid> {
    let session = state
        .consoles
        .session_for_tab(
            &state,
            request.tab_id,
            request.connection_id,
            &request.database,
        )
        .await?;
    let (query_id, cancel) = state.consoles.begin(request.tab_id).await?;
    let mut request = request;
    request.options.cancel_on_limit = !opens_transaction(&request.sql)
        && session.transaction_status().await.unwrap_or(TxStatus::Idle) == TxStatus::Idle;
    tokio::spawn(async move {
        execute_and_stream(&state, &session, &request, query_id, cancel, &sink).await;
        state.consoles.finish(request.tab_id, query_id).await;
    });
    Ok(query_id)
}

async fn execute_and_stream(
    state: &AppState,
    session: &PgSession,
    request: &RunRequest,
    query_id: Uuid,
    cancel: CancellationToken,
    sink: &impl MessageSink,
) {
    let started = Instant::now();
    let mut seq = 0_u64;
    let mut emit = |payload: ConsolePayload| {
        let delivered = sink.send(&ConsoleMessage {
            query_id,
            seq,
            payload,
        });
        seq += 1;
        delivered
    };

    let (tx, mut rx) = mpsc::channel(8);
    let execution = session.execute(&request.sql, request.options, tx, cancel.clone());
    let mut outcome = Outcome {
        status: HistoryStatus::Ok,
        rows: None,
    };
    let forward = async {
        while let Some(event) = rx.recv().await {
            outcome.observe(&event, cancel.is_cancelled());
            if !emit(ConsolePayload::Event { event }) {
                cancel.cancel();
            }
        }
    };
    let (result, ()) = tokio::join!(execution, forward);

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok(()) => {
            let tx_status = session.transaction_status().await.ok();
            emit(ConsolePayload::Finished {
                status: outcome.status,
                tx_status,
                elapsed_ms,
            });
        }
        Err(error) => {
            outcome.status = HistoryStatus::Error;
            emit(ConsolePayload::Failed { error });
        }
    }

    let entry = HistoryEntry {
        id: query_id,
        executed_at_ms: now_ms(),
        connection_id: request.connection_id,
        database: request.database.clone(),
        sql: request.sql.clone(),
        duration_ms: elapsed_ms,
        status: outcome.status,
        rows: outcome.rows,
    };
    if let Err(err) = state.history.append(&entry) {
        tracing::warn!(error = %err, "could not record query history");
    }
}

#[cfg(test)]
mod tests {
    use super::opens_transaction;

    #[test]
    fn detects_explicit_transactions_in_scripts() {
        assert!(opens_transaction("begin; select * from t"));
        assert!(opens_transaction("BEGIN"));
        assert!(opens_transaction(
            "start transaction isolation level serializable; select 1"
        ));
        assert!(!opens_transaction("select begin_date from t"));
        assert!(!opens_transaction("select * from app.big_table"));
    }
}
