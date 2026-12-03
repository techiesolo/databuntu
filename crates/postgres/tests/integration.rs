#![cfg(feature = "integration")]

use std::time::{Duration, Instant};

use databuntu_core::{
    Catalog, Cell, ConnectionConfig, CoreError, DEFAULT_MAX_ROWS, ErrorKind, ExecuteOptions,
    MetaKind, MetaNode, QueryEvent, Session, SslMode, TxStatus,
};
use databuntu_postgres::{PgDriver, PgSession, ROWS_PER_BATCH};
use secrecy::SecretString;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn env_url(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| {
        panic!("{name} is not set; start dev/db.sh up and export the connection URLs (see README)")
    })
}

fn config_from(var: &str) -> (ConnectionConfig, Option<SecretString>) {
    let parsed = ConnectionConfig::from_uri(&env_url(var)).expect("valid test URL");
    (parsed.config, parsed.password)
}

async fn connect(var: &str) -> PgSession {
    let (config, password) = config_from(var);
    PgDriver
        .connect_session(&config, password)
        .await
        .expect("connect")
}

async fn connect_err(config: ConnectionConfig, password: Option<SecretString>) -> CoreError {
    match PgDriver.connect_session(&config, password).await {
        Ok(_) => panic!(
            "expected connection to fail for {}:{}",
            config.host, config.port
        ),
        Err(err) => err,
    }
}

async fn run(session: &PgSession, sql: &str) -> Vec<QueryEvent> {
    run_with_cancel(session, sql, CancellationToken::new()).await
}

async fn run_with_cancel(
    session: &PgSession,
    sql: &str,
    cancel: CancellationToken,
) -> Vec<QueryEvent> {
    run_with(session, sql, ExecuteOptions::default(), cancel).await
}

async fn run_with(
    session: &PgSession,
    sql: &str,
    options: ExecuteOptions,
    cancel: CancellationToken,
) -> Vec<QueryEvent> {
    let (tx, mut rx) = mpsc::channel(8);
    let collector = tokio::spawn(async move {
        let mut events = Vec::new();
        while let Some(event) = rx.recv().await {
            events.push(event);
        }
        events
    });
    session
        .execute(sql, options, tx, cancel)
        .await
        .expect("execute");
    collector.await.expect("collector")
}

fn rows_of(events: &[QueryEvent]) -> Vec<Vec<Cell>> {
    events
        .iter()
        .filter_map(|e| match e {
            QueryEvent::Rows { batch } => Some(batch.rows.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn text(value: &str) -> Cell {
    Cell::Text(value.to_owned())
}

async fn single_value(session: &PgSession, sql: &str) -> Cell {
    let rows = rows_of(&run(session, sql).await);
    assert_eq!(rows.len(), 1, "expected one row for {sql}");
    rows[0][0].clone()
}

#[tokio::test]
async fn connects_to_pg16_and_pg17_and_reports_versions() {
    let pg16 = connect("DATABUNTU_TEST_PG16_URL").await;
    let pg17 = connect("DATABUNTU_TEST_PG17_URL").await;
    assert!(
        pg16.server_version().starts_with("16."),
        "{}",
        pg16.server_version()
    );
    assert!(
        pg17.server_version().starts_with("17."),
        "{}",
        pg17.server_version()
    );
    assert_eq!(pg17.database(), "databuntu");
    assert_eq!(
        single_value(
            &pg17,
            "select application_name from pg_stat_activity where pid = pg_backend_pid()"
        )
        .await,
        text("databuntu")
    );
}

#[tokio::test]
async fn wrong_password_is_an_auth_error() {
    let (config, _) = config_from("DATABUNTU_TEST_PG17_URL");
    let err = connect_err(config, Some(SecretString::from("wrong-password"))).await;
    assert_eq!(err.kind, ErrorKind::Auth, "{err:?}");
    assert_eq!(err.sql.as_ref().map(|s| s.code.as_str()), Some("28P01"));
}

#[tokio::test]
async fn closed_port_is_a_network_error() {
    let (mut config, password) = config_from("DATABUNTU_TEST_PG17_URL");
    config.host = "127.0.0.1".into();
    config.port = 1;
    let err = connect_err(config, password).await;
    assert_eq!(err.kind, ErrorKind::Network, "{err:?}");
}

#[tokio::test]
async fn silent_server_times_out() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let silent = tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    let (mut config, password) = config_from("DATABUNTU_TEST_PG17_URL");
    config.host = "127.0.0.1".into();
    config.port = port;
    config.ssl_mode = SslMode::Disable;
    config.connect_timeout_s = 1;
    let started = Instant::now();
    let err = connect_err(config, password).await;
    silent.abort();
    assert_eq!(err.kind, ErrorKind::Timeout, "{err:?}");
    assert!(started.elapsed() >= Duration::from_millis(900));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn invalid_config_is_rejected_before_connecting() {
    let (mut config, password) = config_from("DATABUNTU_TEST_PG17_URL");
    config.database = " ".into();
    let err = connect_err(config, password).await;
    assert_eq!(err.kind, ErrorKind::InvalidConfig);
}

#[tokio::test]
async fn require_encrypts_without_verifying_the_certificate() {
    let (mut config, password) = config_from("DATABUNTU_TEST_PG_TLS_URL");
    config.ssl_mode = SslMode::Require;
    let session = PgDriver
        .connect_session(&config, password)
        .await
        .expect("connect");
    assert_eq!(
        single_value(
            &session,
            "select ssl::text from pg_stat_ssl where pid = pg_backend_pid()"
        )
        .await,
        text("true")
    );
}

#[tokio::test]
async fn prefer_uses_tls_when_offered_and_plaintext_otherwise() {
    let (mut tls_config, tls_password) = config_from("DATABUNTU_TEST_PG_TLS_URL");
    tls_config.ssl_mode = SslMode::Prefer;
    let tls_session = PgDriver
        .connect_session(&tls_config, tls_password)
        .await
        .expect("connect tls");
    assert_eq!(
        single_value(
            &tls_session,
            "select ssl::text from pg_stat_ssl where pid = pg_backend_pid()"
        )
        .await,
        text("true")
    );

    let (mut plain_config, plain_password) = config_from("DATABUNTU_TEST_PG17_URL");
    plain_config.ssl_mode = SslMode::Prefer;
    let plain_session = PgDriver
        .connect_session(&plain_config, plain_password)
        .await
        .expect("connect plain");
    assert_eq!(
        single_value(
            &plain_session,
            "select ssl::text from pg_stat_ssl where pid = pg_backend_pid()"
        )
        .await,
        text("false")
    );
}

#[tokio::test]
async fn verify_full_rejects_a_self_signed_certificate() {
    let (mut config, password) = config_from("DATABUNTU_TEST_PG_TLS_URL");
    config.ssl_mode = SslMode::VerifyFull;
    let err = connect_err(config, password).await;
    assert_eq!(err.kind, ErrorKind::Tls, "{err:?}");
}

#[tokio::test]
async fn disable_is_refused_by_a_tls_only_server() {
    let (mut config, password) = config_from("DATABUNTU_TEST_PG_TLS_URL");
    config.ssl_mode = SslMode::Disable;
    let err = connect_err(config, password).await;
    assert!(err.message.contains("no encryption"), "{err:?}");
}

#[tokio::test]
async fn null_is_distinct_from_the_string_null() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let events = run(
        &session,
        "select 1 as a, null as b, 'NULL' as c, '\\xdeadbeef'::bytea as d",
    )
    .await;
    let QueryEvent::Columns { columns } = &events[0] else {
        panic!("expected columns first: {events:?}");
    };
    let names: Vec<_> = columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c", "d"]);
    assert_eq!(
        rows_of(&events),
        vec![vec![
            text("1"),
            Cell::Null,
            text("NULL"),
            text("\\xdeadbeef")
        ]]
    );
}

#[tokio::test]
async fn script_reports_each_statement_in_order() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let events = run(
        &session,
        "select 1; select 2 union all select 3; update app.audit_log set actor = actor where actor is null",
    )
    .await;
    let summary: Vec<String> = events
        .iter()
        .map(|e| match e {
            QueryEvent::Columns { .. } => "columns".to_owned(),
            QueryEvent::Rows { batch } => format!("rows:{}", batch.rows.len()),
            QueryEvent::Done { done } => format!("done:{}:{}", done.returns_rows, done.rows),
            QueryEvent::Error { error } => format!("error:{}", error.code),
        })
        .collect();
    assert_eq!(
        summary,
        [
            "columns",
            "rows:1",
            "done:true:1",
            "columns",
            "rows:2",
            "done:true:2",
            "done:false:1"
        ]
    );
}

#[tokio::test]
async fn large_result_is_batched_and_limited_promptly() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let started = Instant::now();
    let events = run(&session, "select * from app.big_table order by id").await;
    let batches: Vec<usize> = events
        .iter()
        .filter_map(|e| match e {
            QueryEvent::Rows { batch } => Some(batch.rows.len()),
            _ => None,
        })
        .collect();
    assert!(batches.iter().all(|&n| n > 0 && n <= ROWS_PER_BATCH));
    assert_eq!(batches.iter().sum::<usize>() as u64, DEFAULT_MAX_ROWS);
    let rows = rows_of(&events);
    assert_eq!(rows[0][0], text("1"));
    assert_eq!(rows[rows.len() - 1][0], text("100000"));
    let Some(QueryEvent::Done { done }) = events.last() else {
        panic!("expected done last");
    };
    assert!(done.limited);
    assert_eq!(done.rows, DEFAULT_MAX_ROWS);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        single_value(&session, "select 'next query'").await,
        text("next query")
    );
}

#[tokio::test]
async fn row_limit_stops_reading_a_huge_result_instead_of_draining_it() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let started = Instant::now();
    let events = run_with(
        &session,
        "select a.id from app.big_table a cross join app.big_table b; select 7",
        ExecuteOptions {
            max_rows: 10,
            cancel_on_limit: true,
        },
        CancellationToken::new(),
    )
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(rows_of(&events).len(), 10);
    let Some(QueryEvent::Done { done }) = events.last() else {
        panic!("expected limited done last, later statement aborted by the cancel: {events:?}");
    };
    assert!(done.limited);
    assert_eq!(done.rows, 10);
    assert!(!events.iter().any(|e| matches!(e, QueryEvent::Error { .. })));
    assert_eq!(single_value(&session, "select 8").await, text("8"));
}

#[tokio::test]
async fn syntax_error_reports_code_and_position() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let events = run(&session, "select 1; selec 2").await;
    let [QueryEvent::Error { error }] = events.as_slice() else {
        panic!("expected a single error: {events:?}");
    };
    assert_eq!(error.code, "42601");
    assert_eq!(error.position, Some(11));
}

#[tokio::test]
async fn runtime_error_arrives_after_earlier_statement_results() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let events = run(&session, "select 1; select 1 / 0").await;
    assert!(
        matches!(events[0], QueryEvent::Columns { .. }),
        "{events:?}"
    );
    assert!(matches!(events[2], QueryEvent::Done { .. }), "{events:?}");
    let Some(QueryEvent::Error { error }) = events.last() else {
        panic!("expected error last: {events:?}");
    };
    assert_eq!(error.code, "22012");
}

#[tokio::test]
async fn cancel_stops_a_long_query_and_the_session_stays_usable() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let events = run_with_cancel(&session, "select pg_sleep(30)", cancel).await;
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
    let Some(QueryEvent::Error { error }) = events.last() else {
        panic!("expected cancel error: {events:?}");
    };
    assert_eq!(error.code, "57014");
    assert_eq!(single_value(&session, "select 42").await, text("42"));
}

#[tokio::test]
async fn dropping_the_receiver_mid_query_cancels_and_frees_the_session() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let (tx, rx) = mpsc::channel(1);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        drop(rx);
    });
    let started = Instant::now();
    session
        .execute(
            "select pg_sleep(30)",
            ExecuteOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .expect("execute");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(
        single_value(&session, "select 'still alive'").await,
        text("still alive")
    );
}

#[tokio::test]
async fn cancel_is_honoured_while_the_consumer_is_not_reading() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let (tx, mut rx) = mpsc::channel(1);
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let stalled_consumer = tokio::spawn(async move {
        let first = rx.recv().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        trigger.cancel();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut rest = Vec::new();
        while let Some(event) = rx.recv().await {
            rest.push(event);
        }
        (first, rest)
    });
    let started = Instant::now();
    session
        .execute(
            "select * from app.big_table",
            ExecuteOptions::default(),
            tx,
            cancel,
        )
        .await
        .expect("execute");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
    let (first, rest) = stalled_consumer.await.expect("consumer");
    assert!(matches!(first, Some(QueryEvent::Columns { .. })));
    let delivered_rows: usize = rest
        .iter()
        .filter_map(|e| match e {
            QueryEvent::Rows { batch } => Some(batch.rows.len()),
            _ => None,
        })
        .sum();
    assert!(
        (delivered_rows as u64) < 200_000,
        "all rows were delivered despite the cancel"
    );
    assert_eq!(single_value(&session, "select 1").await, text("1"));
}

#[tokio::test]
async fn transaction_status_tracks_begin_failure_and_rollback() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    assert_eq!(
        session.transaction_status().await.expect("status"),
        TxStatus::Idle
    );
    run(&session, "begin").await;
    assert_eq!(
        session.transaction_status().await.expect("status"),
        TxStatus::InTransaction
    );
    run(&session, "select 1 / 0").await;
    assert_eq!(
        session.transaction_status().await.expect("status"),
        TxStatus::Failed
    );
    run(&session, "rollback").await;
    assert_eq!(
        session.transaction_status().await.expect("status"),
        TxStatus::Idle
    );
}

#[tokio::test]
async fn transaction_probe_does_not_take_a_snapshot() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    run(&session, "begin").await;
    assert_eq!(
        session.transaction_status().await.expect("status"),
        TxStatus::InTransaction
    );
    let events = run(&session, "set transaction isolation level serializable").await;
    assert!(
        !events.iter().any(|e| matches!(e, QueryEvent::Error { .. })),
        "probe must not start the transaction snapshot: {events:?}"
    );
    run(&session, "rollback").await;
}

#[tokio::test]
async fn row_limit_inside_a_transaction_can_drain_instead_of_cancelling() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    run(&session, "begin").await;
    let events = run_with(
        &session,
        "select * from app.big_table",
        ExecuteOptions {
            max_rows: 10,
            cancel_on_limit: false,
        },
        CancellationToken::new(),
    )
    .await;
    let Some(QueryEvent::Done { done }) = events.last() else {
        panic!("expected done: {events:?}");
    };
    assert!(done.limited);
    assert_eq!(
        session.transaction_status().await.expect("status"),
        TxStatus::InTransaction
    );
    run(&session, "rollback").await;
}

fn names(nodes: &[MetaNode]) -> Vec<&str> {
    nodes.iter().map(|n| n.name.as_str()).collect()
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

#[tokio::test]
async fn catalog_walks_databases_schemas_groups_and_columns() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;

    let databases = session.children(&[]).await.expect("databases");
    assert!(databases.iter().all(|n| n.kind == MetaKind::Database));
    let expandable: Vec<(&str, bool)> = databases
        .iter()
        .map(|n| (n.name.as_str(), n.has_children))
        .collect();
    assert!(expandable.contains(&("databuntu", true)));
    assert!(expandable.contains(&("postgres", false)));

    let schemas = session
        .children(&path(&["databuntu"]))
        .await
        .expect("schemas");
    let schema_names = names(&schemas);
    assert!(schema_names.contains(&"app"));
    assert!(schema_names.contains(&"Reporting"));
    assert!(
        !schema_names
            .iter()
            .any(|n| n.starts_with("pg_toast") || n.starts_with("pg_temp"))
    );

    let groups = session
        .children(&path(&["databuntu", "app"]))
        .await
        .expect("groups");
    let counts: Vec<(&str, Option<&str>)> = groups
        .iter()
        .map(|g| (g.name.as_str(), g.detail.as_deref()))
        .collect();
    assert_eq!(
        counts,
        [
            ("Tables", Some("6")),
            ("Views", Some("1")),
            ("Materialized views", Some("1")),
            ("Functions", Some("1")),
            ("Sequences", Some("3")),
        ]
    );

    let tables = session
        .children(&path(&["databuntu", "app", "tables"]))
        .await
        .expect("tables");
    assert_eq!(
        names(&tables),
        [
            "audit_log",
            "big_table",
            "order_items",
            "orders",
            "seed_complete",
            "users"
        ]
    );

    let functions = session
        .children(&path(&["databuntu", "app", "functions"]))
        .await
        .expect("functions");
    assert_eq!(names(&functions), ["user_order_count(p_user_id bigint)"]);
    assert!(!functions[0].has_children);

    let sections = session
        .children(&path(&["databuntu", "app", "tables", "order_items"]))
        .await
        .expect("sections");
    assert_eq!(names(&sections), ["Columns", "Indexes", "Keys"]);

    let columns = session
        .children(&path(&[
            "databuntu",
            "app",
            "tables",
            "order_items",
            "columns",
        ]))
        .await
        .expect("columns");
    assert_eq!(
        names(&columns),
        [
            "order_id",
            "line_no",
            "sku",
            "quantity",
            "unit_price",
            "line_total"
        ]
    );
    assert_eq!(columns[0].detail.as_deref(), Some("bigint not null"));
    assert_eq!(columns[5].detail.as_deref(), Some("numeric(12,2)"));

    let keys = session
        .children(&path(&[
            "databuntu",
            "app",
            "tables",
            "order_items",
            "keys",
        ]))
        .await
        .expect("keys");
    assert_eq!(
        keys[0].detail.as_deref(),
        Some("PRIMARY KEY (order_id, line_no)")
    );

    let indexes = session
        .children(&path(&["databuntu", "app", "tables", "orders", "indexes"]))
        .await
        .expect("indexes");
    assert_eq!(names(&indexes), ["orders_pkey", "orders_user_id_idx"]);
}

#[tokio::test]
async fn catalog_handles_identifiers_needing_quotes() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let tables = session
        .children(&path(&["databuntu", "Reporting", "tables"]))
        .await
        .expect("tables");
    assert_eq!(names(&tables), ["Monthly Summary"]);
    let columns = session
        .children(&path(&[
            "databuntu",
            "Reporting",
            "tables",
            "Monthly Summary",
            "columns",
        ]))
        .await
        .expect("columns");
    assert_eq!(names(&columns), ["Month", "Revenue", "Note \"quoted\""]);
}

#[tokio::test]
async fn catalog_rejects_unknown_paths_and_other_databases() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let other_db = session
        .children(&path(&["postgres", "public"]))
        .await
        .unwrap_err();
    assert_eq!(other_db.kind, ErrorKind::NotFound);
    let missing_schema = session
        .children(&path(&["databuntu", "nope"]))
        .await
        .unwrap_err();
    assert_eq!(missing_schema.kind, ErrorKind::NotFound);
    let bad_group = session
        .children(&path(&["databuntu", "app", "triggers"]))
        .await
        .unwrap_err();
    assert_eq!(bad_group.kind, ErrorKind::NotFound);
    let too_deep = session
        .children(&path(&["databuntu", "app", "functions", "f", "columns"]))
        .await
        .unwrap_err();
    assert_eq!(too_deep.kind, ErrorKind::NotFound);
}

#[tokio::test]
async fn completion_snapshot_contains_every_seeded_relation_and_column() {
    let session = connect("DATABUNTU_TEST_PG17_URL").await;
    let started = Instant::now();
    let snapshot = session.completion_snapshot().await.expect("snapshot");
    assert!(started.elapsed() < Duration::from_secs(1));

    let schema_names: Vec<_> = snapshot.schemas.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(schema_names, ["Reporting", "app"]);

    let app = &snapshot.schemas[1];
    let users = app
        .relations
        .iter()
        .find(|r| r.name == "users")
        .expect("users");
    assert_eq!(users.kind, MetaKind::Table);
    assert_eq!(users.columns.len(), 11);
    assert_eq!(users.columns[0].name, "id");
    assert_eq!(users.columns[0].type_name, "bigint");

    let view = app
        .relations
        .iter()
        .find(|r| r.name == "active_users")
        .expect("view");
    assert_eq!(view.kind, MetaKind::View);
    let matview = app
        .relations
        .iter()
        .find(|r| r.name == "user_order_totals")
        .expect("matview");
    assert_eq!(matview.kind, MetaKind::MaterializedView);

    let summary = &snapshot.schemas[0].relations[0];
    assert_eq!(summary.name, "Monthly Summary");
    assert_eq!(summary.columns[2].name, "Note \"quoted\"");
}
