use std::pin::pin;
use std::time::Instant;

use async_trait::async_trait;
use databuntu_core::{
    ColumnMeta, CoreResult, ExecuteOptions, QueryEvent, RowBatch, Session, StatementDone, TxStatus,
};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio_postgres::error::SqlState;
use tokio_postgres::{Client, SimpleQueryMessage};
use tokio_postgres_rustls::MakeRustlsConnect;
use tokio_util::sync::CancellationToken;

use crate::errors::{map_error, sql_info};
use crate::values::to_cell;

pub const ROWS_PER_BATCH: usize = 1000;
const PROBE_SAVEPOINT: &str = "savepoint databuntu_tx_probe";
const PROBE_RELEASE: &str = "release savepoint databuntu_tx_probe";

pub struct PgSession {
    pub(crate) client: Client,
    tls: MakeRustlsConnect,
    server_version: String,
    database: String,
}

impl std::fmt::Debug for PgSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PgSession")
            .field("database", &self.database)
            .field("server_version", &self.server_version)
            .finish_non_exhaustive()
    }
}

impl PgSession {
    pub fn is_closed(&self) -> bool {
        self.client.is_closed()
    }

    pub(crate) async fn start(
        client: Client,
        tls: MakeRustlsConnect,
        database: String,
    ) -> CoreResult<Self> {
        let row = client
            .query_one("select current_setting('server_version')", &[])
            .await
            .map_err(map_error)?;
        Ok(Self {
            client,
            tls,
            server_version: row.get(0),
            database,
        })
    }

    pub async fn cancel_on_server(&self) {
        if let Err(err) = self
            .client
            .cancel_token()
            .cancel_query(self.tls.clone())
            .await
        {
            tracing::warn!(error = %err, "failed to send cancel request");
        }
    }
}

#[derive(PartialEq, Eq)]
enum CancelReason {
    None,
    User,
    RowLimit,
}

struct Run<'a> {
    session: &'a PgSession,
    sink: mpsc::Sender<QueryEvent>,
    cancel: CancellationToken,
    max_rows: u64,
    cancel_on_limit: bool,
    cancel_reason: CancelReason,
    started: Instant,
    returns_rows: bool,
    emitted_rows: u64,
    limited_statement: bool,
    batch: RowBatch,
}

enum Flow {
    Continue,
    Stop,
}

impl Run<'_> {
    fn reset_statement(&mut self) {
        self.started = Instant::now();
        self.returns_rows = false;
        self.emitted_rows = 0;
        self.limited_statement = false;
        self.batch = RowBatch::default();
    }

    fn done_event(&self, rows: u64, limited: bool) -> QueryEvent {
        QueryEvent::Done {
            done: StatementDone {
                returns_rows: self.returns_rows,
                rows,
                limited,
                elapsed_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            },
        }
    }

    fn user_cancelled(&self) -> bool {
        self.cancel_reason == CancelReason::User
    }

    async fn request_cancel(&mut self, reason: CancelReason) {
        if self.user_cancelled() {
            return;
        }
        self.cancel_reason = reason;
        self.session.cancel_on_server().await;
    }

    async fn deliver(&mut self, event: QueryEvent) -> Flow {
        let sink = self.sink.clone();
        let mut send = pin!(sink.send(event));
        loop {
            tokio::select! {
                result = &mut send => {
                    return match result {
                        Ok(()) => Flow::Continue,
                        Err(_) => {
                            self.request_cancel(CancelReason::User).await;
                            Flow::Stop
                        }
                    };
                }
                () = self.cancel.cancelled(), if !self.user_cancelled() => {
                    self.request_cancel(CancelReason::User).await;
                }
            }
        }
    }

    async fn flush_batch(&mut self) -> Flow {
        if self.batch.rows.is_empty() {
            return Flow::Continue;
        }
        let batch = std::mem::take(&mut self.batch);
        self.deliver(QueryEvent::Rows { batch }).await
    }

    async fn on_message(&mut self, message: SimpleQueryMessage) -> Flow {
        match message {
            SimpleQueryMessage::RowDescription(columns) => {
                self.returns_rows = true;
                let columns = columns
                    .iter()
                    .map(|c| ColumnMeta {
                        name: c.name().to_owned(),
                        type_name: None,
                    })
                    .collect();
                self.deliver(QueryEvent::Columns { columns }).await
            }
            SimpleQueryMessage::Row(_) if self.limited_statement => Flow::Continue,
            SimpleQueryMessage::Row(_) if self.emitted_rows >= self.max_rows => {
                self.limited_statement = true;
                if let Flow::Stop = self.flush_batch().await {
                    return Flow::Stop;
                }
                let done = self.done_event(self.emitted_rows, true);
                if let Flow::Stop = self.deliver(done).await {
                    return Flow::Stop;
                }
                if self.cancel_on_limit {
                    self.request_cancel(CancelReason::RowLimit).await;
                }
                Flow::Continue
            }
            SimpleQueryMessage::Row(row) => {
                self.emitted_rows += 1;
                self.batch
                    .rows
                    .push((0..row.len()).map(|i| to_cell(row.get(i))).collect());
                if self.batch.rows.len() < ROWS_PER_BATCH {
                    return Flow::Continue;
                }
                self.flush_batch().await
            }
            SimpleQueryMessage::CommandComplete(rows) => {
                if self.limited_statement {
                    self.reset_statement();
                    return Flow::Continue;
                }
                if let Flow::Stop = self.flush_batch().await {
                    return Flow::Stop;
                }
                let done = self.done_event(rows, false);
                self.reset_statement();
                self.deliver(done).await
            }
            _ => Flow::Continue,
        }
    }

    fn swallows(&self, err: &tokio_postgres::Error) -> bool {
        self.limited_statement
            && self.cancel_reason == CancelReason::RowLimit
            && err.code() == Some(&SqlState::QUERY_CANCELED)
    }
}

#[async_trait]
impl Session for PgSession {
    fn server_version(&self) -> &str {
        &self.server_version
    }

    fn database(&self) -> &str {
        &self.database
    }

    async fn transaction_status(&self) -> CoreResult<TxStatus> {
        match self.client.simple_query(PROBE_SAVEPOINT).await {
            Ok(_) => {
                self.client
                    .simple_query(PROBE_RELEASE)
                    .await
                    .map_err(map_error)?;
                Ok(TxStatus::InTransaction)
            }
            Err(err) if err.code() == Some(&SqlState::NO_ACTIVE_SQL_TRANSACTION) => {
                Ok(TxStatus::Idle)
            }
            Err(err) if err.code() == Some(&SqlState::IN_FAILED_SQL_TRANSACTION) => {
                Ok(TxStatus::Failed)
            }
            Err(err) => Err(map_error(err)),
        }
    }

    async fn execute(
        &self,
        sql: &str,
        options: ExecuteOptions,
        sink: mpsc::Sender<QueryEvent>,
        cancel: CancellationToken,
    ) -> CoreResult<()> {
        let mut stream = pin!(self.client.simple_query_raw(sql).await.map_err(map_error)?);
        let mut run = Run {
            session: self,
            sink: sink.clone(),
            cancel: cancel.clone(),
            max_rows: options.max_rows,
            cancel_on_limit: options.cancel_on_limit,
            cancel_reason: CancelReason::None,
            started: Instant::now(),
            returns_rows: false,
            emitted_rows: 0,
            limited_statement: false,
            batch: RowBatch::default(),
        };

        loop {
            let next = tokio::select! {
                next = stream.next() => next,
                () = cancel.cancelled(), if !run.user_cancelled() => {
                    run.request_cancel(CancelReason::User).await;
                    continue;
                }
                () = sink.closed() => {
                    run.request_cancel(CancelReason::User).await;
                    return Ok(());
                }
            };
            match next {
                None => return Ok(()),
                Some(Ok(message)) => {
                    if let Flow::Stop = run.on_message(message).await {
                        return Ok(());
                    }
                }
                Some(Err(err)) if run.swallows(&err) => return Ok(()),
                Some(Err(err)) => {
                    let Some(db) = err.as_db_error() else {
                        return Err(map_error(err));
                    };
                    let error = sql_info(db);
                    if let Flow::Stop = run.flush_batch().await {
                        return Ok(());
                    }
                    run.deliver(QueryEvent::Error { error }).await;
                    return Ok(());
                }
            }
        }
    }
}
