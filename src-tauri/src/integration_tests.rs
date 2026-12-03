use databuntu_core::{
    ConnectionConfig, ConnectionStore, ErrorKind, MemoryStore, MetaKind, SecretStore,
};
use secrecy::ExposeSecret;
use uuid::Uuid;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use databuntu_core::{ExecuteOptions, HistoryStatus, QueryEvent, TxStatus};

use crate::commands::{catalog, connections, table};
use crate::console::{ConsoleMessage, ConsolePayload, MessageSink, RunRequest, run};
use crate::state::AppState;

struct Fixture {
    _dir: tempfile::TempDir,
    state: AppState,
    config: ConnectionConfig,
    password: String,
}

fn fixture() -> Fixture {
    let url = std::env::var("DATABUNTU_TEST_PG17_URL")
        .expect("DATABUNTU_TEST_PG17_URL is not set; run dev/db.sh up && source dev/test-env.sh");
    let parsed = ConnectionConfig::from_uri(&url).expect("valid url");
    let dir = tempfile::tempdir().expect("tempdir");
    let state = AppState::new(
        ConnectionStore::new(dir.path().join("connections.json")),
        Box::new(MemoryStore::default()),
        dir.path().join("data"),
    );
    Fixture {
        _dir: dir,
        state,
        config: parsed.config,
        password: parsed
            .password
            .expect("test url has a password")
            .expose_secret()
            .to_owned(),
    }
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

#[tokio::test]
async fn saved_password_is_used_to_connect_and_browse_every_database() {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), Some(f.password.clone()), true)
        .await
        .expect("save");
    let stored = f
        .state
        .load_secret(saved.id)
        .await
        .expect("load")
        .expect("stored");
    assert_eq!(stored.expose_secret(), f.password);

    let session = f
        .state
        .connect(saved.id, None)
        .await
        .expect("connect with stored secret");
    let again = f
        .state
        .connect(saved.id, None)
        .await
        .expect("connect twice");
    assert!(std::sync::Arc::ptr_eq(&session, &again));

    let databases = catalog::children(&f.state, saved.id, &[])
        .await
        .expect("databases");
    assert!(
        databases
            .iter()
            .all(|d| d.kind == MetaKind::Database && d.has_children)
    );
    let names: Vec<&str> = databases.iter().map(|d| d.name.as_str()).collect();
    assert!(names.contains(&"databuntu") && names.contains(&"postgres"));

    let app_tables = catalog::children(&f.state, saved.id, &path(&["databuntu", "app", "tables"]))
        .await
        .expect("tables");
    assert!(app_tables.iter().any(|t| t.name == "users"));

    let other_db = catalog::children(&f.state, saved.id, &path(&["postgres"]))
        .await
        .expect("schemas of a second database");
    assert!(other_db.iter().any(|s| s.name == "public"));

    assert!(f.state.disconnect(saved.id).await);
    let closed = catalog::children(&f.state, saved.id, &[])
        .await
        .unwrap_err();
    assert_eq!(closed.kind, ErrorKind::NotFound);
}

#[tokio::test]
async fn missing_password_is_reported_as_password_required() {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), None, false)
        .await
        .expect("save");
    let err = f.state.connect(saved.id, None).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::PasswordRequired, "{err:?}");

    let session = f
        .state
        .connect(saved.id, Some(f.password.clone().into()))
        .await;
    assert!(session.is_ok(), "explicit password connects");
    assert!(
        f.state.load_secret(saved.id).await.expect("load").is_none(),
        "not persisted"
    );
}

#[tokio::test]
async fn wrong_stored_password_is_an_auth_error() {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), Some("nope".into()), true)
        .await
        .expect("save");
    let err = f.state.connect(saved.id, None).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::Auth, "{err:?}");
}

#[tokio::test]
async fn editing_without_password_keeps_it_and_opting_out_forgets_it() {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), Some(f.password.clone()), true)
        .await
        .expect("save");
    let mut renamed = saved.clone();
    renamed.name = "renamed".into();
    connections::save(&f.state, renamed.clone(), None, true)
        .await
        .expect("rename");
    assert!(f.state.load_secret(saved.id).await.expect("load").is_some());
    assert_eq!(
        f.state.connections.get(saved.id).expect("get").name,
        "renamed"
    );

    connections::save(&f.state, renamed, None, false)
        .await
        .expect("opt out");
    assert!(f.state.load_secret(saved.id).await.expect("load").is_none());
}

#[tokio::test]
async fn delete_removes_config_secret_and_live_sessions() {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), Some(f.password.clone()), true)
        .await
        .expect("save");
    f.state.connect(saved.id, None).await.expect("connect");
    connections::delete(&f.state, saved.id)
        .await
        .expect("delete");
    assert!(f.state.connections.list().expect("list").is_empty());
    assert!(f.state.load_secret(saved.id).await.expect("load").is_none());
    assert_eq!(
        catalog::children(&f.state, saved.id, &[])
            .await
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[tokio::test]
async fn connecting_an_unknown_id_is_not_found() {
    let f = fixture();
    let err = f.state.connect(Uuid::new_v4(), None).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

#[tokio::test]
async fn editing_the_target_of_an_open_connection_closes_it() {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), Some(f.password.clone()), true)
        .await
        .expect("save");
    f.state.connect(saved.id, None).await.expect("connect");

    let mut renamed = saved.clone();
    renamed.name = "only the name".into();
    connections::save(&f.state, renamed.clone(), None, true)
        .await
        .expect("rename");
    assert!(
        f.state.is_live(saved.id).await,
        "a rename keeps the session"
    );

    let mut moved = renamed;
    moved.database = "postgres".into();
    connections::save(&f.state, moved, None, true)
        .await
        .expect("retarget");
    assert!(
        !f.state.is_live(saved.id).await,
        "a new target closes the old session"
    );
    let session = f.state.connect(saved.id, None).await.expect("reconnect");
    assert_eq!(
        databuntu_core::Session::database(session.as_ref()),
        "postgres"
    );
}

#[test]
fn unreadable_connections_file_becomes_a_startup_notice() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("connections.json");
    std::fs::write(&path, br#"{"version": 9, "connections": []}"#).expect("write");
    let state = AppState::new(
        ConnectionStore::new(&path),
        Box::new(MemoryStore::default()),
        dir.path().join("data"),
    );
    assert!(
        state
            .startup_notice()
            .expect("notice")
            .contains("version 9")
    );
    assert_eq!(
        state.connections.list().unwrap_err().kind,
        ErrorKind::Internal
    );
}

#[test]
fn memory_secret_store_is_a_secret_store() {
    let store: Box<dyn SecretStore> = Box::new(MemoryStore::default());
    assert!(store.get("x").expect("get").is_none());
}

#[derive(Clone, Default)]
struct Collect(Arc<Mutex<Vec<ConsoleMessage>>>);

impl MessageSink for Collect {
    fn send(&self, message: &ConsoleMessage) -> bool {
        self.0.lock().expect("lock").push(message.clone());
        true
    }
}

impl Collect {
    async fn finished(&self) -> Vec<ConsoleMessage> {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            {
                let messages = self.0.lock().expect("lock");
                if messages.iter().any(|m| {
                    matches!(
                        m.payload,
                        ConsolePayload::Finished { .. } | ConsolePayload::Failed { .. }
                    )
                }) {
                    return messages.clone();
                }
            }
            assert!(Instant::now() < deadline, "query did not finish in time");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn last_payload(messages: &[ConsoleMessage]) -> &ConsolePayload {
    &messages.last().expect("at least one message").payload
}

async fn connected() -> (Fixture, Arc<AppState>, Uuid) {
    let f = fixture();
    let saved = connections::save(&f.state, f.config.clone(), Some(f.password.clone()), true)
        .await
        .expect("save");
    let state = Arc::new(AppState::new(
        databuntu_core::ConnectionStore::new(f.state.connections.path()),
        Box::new(MemoryStore::default()),
        f._dir.path().join("data"),
    ));
    state
        .connect(saved.id, Some(f.password.clone().into()))
        .await
        .expect("connect");
    (f, state, saved.id)
}

fn request(tab_id: Uuid, connection_id: Uuid, sql: &str) -> RunRequest {
    RunRequest {
        tab_id,
        connection_id,
        database: "databuntu".into(),
        sql: sql.into(),
        options: ExecuteOptions::default(),
    }
}

#[tokio::test]
async fn console_streams_results_in_order_and_records_history() {
    let (_f, state, id) = connected().await;
    let tab = Uuid::new_v4();
    let sink = Collect::default();
    let query_id = run(
        state.clone(),
        request(tab, id, "select * from app.big_table"),
        sink.clone(),
    )
    .await
    .expect("run");
    let messages = sink.finished().await;
    assert!(messages.iter().all(|m| m.query_id == query_id));
    assert!(messages.iter().enumerate().all(|(i, m)| m.seq == i as u64));
    let rows: usize = messages
        .iter()
        .filter_map(|m| match &m.payload {
            ConsolePayload::Event {
                event: QueryEvent::Rows { batch },
            } => Some(batch.rows.len()),
            _ => None,
        })
        .sum();
    assert_eq!(rows, 100_000);
    assert!(matches!(
        last_payload(&messages),
        ConsolePayload::Finished {
            status: HistoryStatus::Ok,
            tx_status: Some(TxStatus::Idle),
            ..
        }
    ));

    let history = state.history.search("big_table", 10).expect("history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, query_id);
    assert_eq!(history[0].status, HistoryStatus::Ok);
    assert_eq!(history[0].rows, Some(100_000));
}

#[tokio::test]
async fn console_cancel_stops_the_query_and_keeps_the_tab_usable() {
    let (_f, state, id) = connected().await;
    let tab = Uuid::new_v4();
    let sink = Collect::default();
    run(
        state.clone(),
        request(tab, id, "select pg_sleep(30)"),
        sink.clone(),
    )
    .await
    .expect("run");

    let busy = run(
        state.clone(),
        request(tab, id, "select 1"),
        Collect::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(busy.kind, ErrorKind::Busy);

    tokio::time::sleep(Duration::from_millis(300)).await;
    let started = Instant::now();
    assert!(state.consoles.cancel(tab).await);
    let messages = sink.finished().await;
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(matches!(
        last_payload(&messages),
        ConsolePayload::Finished {
            status: HistoryStatus::Cancelled,
            ..
        }
    ));

    let again = Collect::default();
    run(state.clone(), request(tab, id, "select 1"), again.clone())
        .await
        .expect("rerun");
    assert!(matches!(
        last_payload(&again.finished().await),
        ConsolePayload::Finished {
            status: HistoryStatus::Ok,
            ..
        }
    ));
    assert!(!state.consoles.cancel(tab).await, "nothing left to cancel");
}

#[tokio::test]
async fn closing_a_console_rolls_back_its_open_transaction() {
    let (_f, state, id) = connected().await;
    let tab = Uuid::new_v4();
    let sink = Collect::default();
    let lock = "begin; select * from app.users where email = 'carol@example.com' for update";
    run(state.clone(), request(tab, id, lock), sink.clone())
        .await
        .expect("run");
    assert!(matches!(
        last_payload(&sink.finished().await),
        ConsolePayload::Finished {
            tx_status: Some(TxStatus::InTransaction),
            ..
        }
    ));

    let probe = "select 1 from app.users where email = 'carol@example.com' for update nowait";
    let other_tab = Uuid::new_v4();
    let blocked = Collect::default();
    run(
        state.clone(),
        request(other_tab, id, probe),
        blocked.clone(),
    )
    .await
    .expect("run");
    assert!(
        blocked.finished().await.iter().any(|m| matches!(
            &m.payload,
            ConsolePayload::Event { event: QueryEvent::Error { error } } if error.code == "55P03"
        )),
        "the row must be locked while the first console holds its transaction"
    );

    state.consoles.close(tab).await.expect("close");

    let free = Collect::default();
    run(state.clone(), request(other_tab, id, probe), free.clone())
        .await
        .expect("run");
    assert!(matches!(
        last_payload(&free.finished().await),
        ConsolePayload::Finished {
            status: HistoryStatus::Ok,
            ..
        }
    ));
}

#[tokio::test]
async fn a_dead_console_session_is_reopened() {
    let (_f, state, id) = connected().await;
    let tab = Uuid::new_v4();
    let pid_sink = Collect::default();
    run(
        state.clone(),
        request(tab, id, "select pg_backend_pid()"),
        pid_sink.clone(),
    )
    .await
    .expect("run");
    let pid = pid_sink
        .finished()
        .await
        .iter()
        .find_map(|m| match &m.payload {
            ConsolePayload::Event {
                event: QueryEvent::Rows { batch },
            } => Some(batch.rows[0][0].clone()),
            _ => None,
        });
    let Some(databuntu_core::Cell::Text(pid)) = pid else {
        panic!("no pid");
    };
    let killer = Collect::default();
    run(
        state.clone(),
        request(
            Uuid::new_v4(),
            id,
            &format!("select pg_terminate_backend({pid})"),
        ),
        killer.clone(),
    )
    .await
    .expect("run");
    killer.finished().await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    let again = Collect::default();
    run(state.clone(), request(tab, id, "select 1"), again.clone())
        .await
        .expect("rerun");
    assert!(matches!(
        last_payload(&again.finished().await),
        ConsolePayload::Finished {
            status: HistoryStatus::Ok,
            ..
        }
    ));
}

#[tokio::test]
async fn row_limit_inside_an_explicit_transaction_keeps_it_usable() {
    let (_f, state, id) = connected().await;
    let tab = Uuid::new_v4();
    let mut limited = request(tab, id, "begin; select * from app.big_table");
    limited.options.max_rows = 10;
    let sink = Collect::default();
    run(state.clone(), limited, sink.clone())
        .await
        .expect("run");
    assert!(matches!(
        last_payload(&sink.finished().await),
        ConsolePayload::Finished {
            status: HistoryStatus::Ok,
            tx_status: Some(TxStatus::InTransaction),
            ..
        }
    ));
    state.consoles.close(tab).await.expect("close");
}

#[tokio::test]
async fn sql_errors_are_reported_and_recorded_as_errors() {
    let (_f, state, id) = connected().await;
    let sink = Collect::default();
    run(
        state.clone(),
        request(Uuid::new_v4(), id, "select * from missing_table"),
        sink.clone(),
    )
    .await
    .expect("run");
    let messages = sink.finished().await;
    assert!(messages.iter().any(|m| matches!(
        &m.payload,
        ConsolePayload::Event { event: QueryEvent::Error { error } } if error.code == "42P01"
    )));
    assert!(matches!(
        last_payload(&messages),
        ConsolePayload::Finished {
            status: HistoryStatus::Error,
            ..
        }
    ));
    assert_eq!(
        state.history.search("missing_table", 5).expect("history")[0].status,
        HistoryStatus::Error
    );
}

#[tokio::test]
async fn console_requires_an_open_connection() {
    let (_f, state, id) = connected().await;
    state.disconnect(id).await;
    let err = run(
        state.clone(),
        request(Uuid::new_v4(), id, "select 1"),
        Collect::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

#[tokio::test]
async fn completion_snapshot_is_served_for_a_connected_database() {
    let (_f, state, id) = connected().await;
    let snapshot = databuntu_core::Catalog::completion_snapshot(
        state
            .session_for(id, Some("databuntu"))
            .await
            .expect("session")
            .as_ref(),
    )
    .await
    .expect("snapshot");
    assert!(snapshot.schemas.iter().any(|s| s.name == "app"));
}

#[tokio::test]
async fn table_commands_read_pages_and_apply_changes_on_a_separate_session() {
    let (_f, state, id) = connected().await;
    let target = databuntu_core::TableRef {
        schema: "Reporting".into(),
        table: "Monthly Summary".into(),
    };
    let meta = table::meta(&state, id, "databuntu", &target)
        .await
        .expect("meta");
    assert!(meta.editable());
    let request = databuntu_core::PageRequest {
        filter: None,
        order: vec![],
        offset: 0,
        limit: 10,
    };
    let tab = Uuid::new_v4();
    let before = table::page(&state, tab, id, "databuntu", &target, &request)
        .await
        .expect("page");
    assert_eq!(before.columns, ["Month", "Revenue", "Note \"quoted\""]);
    assert_eq!(before.rows.len(), 2);

    let note = format!("note-{}", Uuid::new_v4());
    let change = |value: Option<String>| databuntu_core::RowChange::Update {
        key: vec![databuntu_core::ColumnValue {
            column: "Month".into(),
            value: Some("2026-02-01".into()),
        }],
        set: vec![databuntu_core::ColumnValue {
            column: "Note \"quoted\"".into(),
            value,
        }],
    };
    let applied = table::apply(
        &state,
        id,
        "databuntu",
        &target,
        &[change(Some(note.clone()))],
    )
    .await
    .expect("apply");
    assert_eq!(
        applied,
        databuntu_core::ApplyResult::Applied { affected: 1 }
    );
    let after = table::page(&state, tab, id, "databuntu", &target, &request)
        .await
        .expect("page");
    let tab_session = state
        .consoles
        .session_of(tab)
        .await
        .expect("table tab has its own session");
    let shared = state
        .session_for(id, Some("databuntu"))
        .await
        .expect("metadata session");
    assert!(!Arc::ptr_eq(&tab_session, &shared));
    assert!(
        after
            .rows
            .iter()
            .any(|row| row[2] == databuntu_core::Cell::Text(note.clone()))
    );

    table::apply(&state, id, "databuntu", &target, &[change(None)])
        .await
        .expect("restore");
}
