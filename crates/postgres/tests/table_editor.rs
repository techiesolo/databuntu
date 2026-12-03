#![cfg(feature = "integration")]

use databuntu_core::{
    ApplyResult, Cell, ColumnValue, ConnectionConfig, ErrorKind, ExecuteOptions, MetaKind,
    PageRequest, QueryEvent, RowChange, Session, SortKey, TableRef,
};
use databuntu_postgres::{PgDriver, PgSession};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

async fn connect() -> PgSession {
    let url = std::env::var("DATABUNTU_TEST_PG17_URL")
        .expect("DATABUNTU_TEST_PG17_URL is not set; run dev/db.sh up && source dev/test-env.sh");
    let parsed = ConnectionConfig::from_uri(&url).expect("url");
    PgDriver
        .connect_session(&parsed.config, parsed.password)
        .await
        .expect("connect")
}

async fn sql(session: &PgSession, sql: &str) -> Vec<QueryEvent> {
    let (tx, mut rx) = mpsc::channel(8);
    let collector = tokio::spawn(async move {
        let mut events = Vec::new();
        while let Some(e) = rx.recv().await {
            events.push(e);
        }
        events
    });
    session
        .execute(sql, ExecuteOptions::default(), tx, CancellationToken::new())
        .await
        .expect("execute");
    let events = collector.await.expect("collector");
    assert!(
        !events.iter().any(|e| matches!(e, QueryEvent::Error { .. })),
        "{sql}: {events:?}"
    );
    events
}

fn table(schema: &str, name: &str) -> TableRef {
    TableRef {
        schema: schema.into(),
        table: name.into(),
    }
}

fn v(column: &str, value: Option<&str>) -> ColumnValue {
    ColumnValue {
        column: column.into(),
        value: value.map(str::to_owned),
    }
}

fn page(filter: Option<&str>, order: Vec<SortKey>, limit: u32) -> PageRequest {
    PageRequest {
        filter: filter.map(str::to_owned),
        order,
        offset: 0,
        limit,
    }
}

struct Scratch {
    session: PgSession,
    table: TableRef,
}

impl Scratch {
    async fn new() -> Self {
        let session = connect().await;
        let name = format!("edit_{}", uuid_like());
        sql(
            &session,
            &format!(
                "create type app.\"{name}_mood\" as enum ('ok', 'meh');
                 create table app.\"{name}\" (
                    id bigint generated always as identity primary key,
                    label text not null,
                    doc jsonb,
                    ref uuid,
                    at timestamptz,
                    amount numeric(12, 2),
                    tags text[],
                    mood app.\"{name}_mood\",
                    created date default current_date,
                    doubled numeric generated always as (amount * 2) stored
                 );
                 insert into app.\"{name}\" (label, amount) values ('first', 1.50), ('second', 2.00);"
            ),
        )
        .await;
        Self {
            session,
            table: table("app", &name),
        }
    }

    async fn drop(self) {
        let name = &self.table.table;
        sql(
            &self.session,
            &format!("drop table app.\"{name}\"; drop type app.\"{name}_mood\";"),
        )
        .await;
    }
}

fn uuid_like() -> String {
    format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    )
}

fn texts(rows: &[Vec<Cell>], column: usize) -> Vec<Option<String>> {
    rows.iter()
        .map(|row| match &row[column] {
            Cell::Text(t) => Some(t.clone()),
            Cell::Null => None,
            Cell::Truncated { prefix, .. } => Some(prefix.clone()),
        })
        .collect()
}

#[tokio::test]
async fn meta_describes_keys_generated_columns_and_kinds() {
    let session = connect().await;
    let users = session
        .table_meta(&table("app", "users"))
        .await
        .expect("users");
    assert_eq!(users.kind, MetaKind::Table);
    assert_eq!(users.key, Some(vec!["id".to_owned()]));
    assert!(users.column("id").expect("id").generated);
    assert!(users.column("is_active").expect("is_active").has_default);
    assert!(users.editable());

    let items = session
        .table_meta(&table("app", "order_items"))
        .await
        .expect("items");
    assert_eq!(
        items.key,
        Some(vec!["order_id".to_owned(), "line_no".to_owned()])
    );
    assert!(items.column("line_total").expect("line_total").generated);

    let audit = session
        .table_meta(&table("app", "audit_log"))
        .await
        .expect("audit");
    assert_eq!(audit.key, None);
    assert!(!audit.editable());

    let view = session
        .table_meta(&table("app", "active_users"))
        .await
        .expect("view");
    assert_eq!(view.kind, MetaKind::View);
    assert!(!view.editable());

    let quoted = session
        .table_meta(&table("Reporting", "Monthly Summary"))
        .await
        .expect("quoted");
    assert_eq!(quoted.key, Some(vec!["Month".to_owned()]));

    let missing = session.table_meta(&table("app", "nope")).await.unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);
}

#[tokio::test]
async fn include_columns_and_nullable_unique_indexes_are_not_keys() {
    let session = connect().await;
    let name = format!("keys_{}", uuid_like());
    sql(
        &session,
        &format!(
            "create table app.\"{name}_pk\" (id int, note text, primary key (id) include (note));
             create table app.\"{name}_uq\" (code text unique, label text not null);
             create table app.\"{name}_ident\" (id int generated by default as identity primary key, v text);"
        ),
    )
    .await;
    let pk = session
        .table_meta(&table("app", &format!("{name}_pk")))
        .await
        .expect("pk");
    assert_eq!(pk.key, Some(vec!["id".to_owned()]));
    let uq = session
        .table_meta(&table("app", &format!("{name}_uq")))
        .await
        .expect("uq");
    assert_eq!(
        uq.key, None,
        "a unique index on a nullable column cannot identify rows"
    );
    let ident = session
        .table_meta(&table("app", &format!("{name}_ident")))
        .await
        .expect("ident");
    let id = ident.column("id").expect("id");
    assert!(id.has_default && !id.generated);
    sql(
        &session,
        &format!("drop table app.\"{name}_pk\", app.\"{name}_uq\", app.\"{name}_ident\""),
    )
    .await;
}

#[tokio::test]
async fn pages_are_ordered_filtered_and_offset() {
    let session = connect().await;
    let big = table("app", "big_table");
    let meta = session.table_meta(&big).await.expect("meta");
    let desc = vec![SortKey {
        column: "id".into(),
        descending: true,
    }];
    let rows = session
        .table_page(&meta, &big, &page(None, desc.clone(), 3))
        .await
        .expect("page");
    assert_eq!(
        texts(&rows, 0),
        [
            Some("200000".into()),
            Some("199999".into()),
            Some("199998".into())
        ]
    );

    let mut second = page(
        Some("id <= 10"),
        vec![SortKey {
            column: "id".into(),
            descending: false,
        }],
        4,
    );
    second.offset = 4;
    let rows = session
        .table_page(&meta, &big, &second)
        .await
        .expect("page");
    assert_eq!(
        texts(&rows, 0),
        ["5", "6", "7", "8"].map(|s| Some(s.to_owned()))
    );

    let quoted = table("Reporting", "Monthly Summary");
    let quoted_meta = session.table_meta(&quoted).await.expect("meta");
    let rows = session
        .table_page(&quoted_meta, &quoted, &page(None, vec![], 10))
        .await
        .expect("page");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1][1], Cell::Null);
}

#[tokio::test]
async fn bad_or_stacked_filters_are_rejected_without_side_effects() {
    let session = connect().await;
    let audit = table("app", "audit_log");
    let meta = session.table_meta(&audit).await.expect("meta");
    let syntax = session
        .table_page(&meta, &audit, &page(Some("actor ="), vec![], 10))
        .await
        .unwrap_err();
    assert_eq!(syntax.sql.as_ref().map(|s| s.code.as_str()), Some("42601"));

    let stacked = session
        .table_page(
            &meta,
            &audit,
            &page(Some("true); drop table app.audit_log; --"), vec![], 10),
        )
        .await;
    assert!(stacked.is_err());
    assert!(
        session.table_meta(&audit).await.is_ok(),
        "the table must still exist"
    );
}

#[tokio::test]
async fn updates_round_trip_values_of_many_types() {
    let scratch = Scratch::new().await;
    let meta = scratch
        .session
        .table_meta(&scratch.table)
        .await
        .expect("meta");
    let change = RowChange::Update {
        key: vec![v("id", Some("1"))],
        set: vec![
            v("doc", Some(r#"{"a": [1, 2]}"#)),
            v("ref", Some("6f1c2d4e-1111-4a3b-9c1d-000000000009")),
            v("at", Some("2026-12-03 10:00:00+07")),
            v("amount", Some("12.345")),
            v("tags", Some("{x,\"y z\"}")),
            v("mood", Some("meh")),
            v("label", Some("it's ữ")),
        ],
    };
    let result = scratch
        .session
        .apply_changes(&meta, &scratch.table, &[change])
        .await
        .expect("apply");
    assert_eq!(result, ApplyResult::Applied { affected: 1 });

    let rows = scratch
        .session
        .table_page(&meta, &scratch.table, &page(Some("id = 1"), vec![], 1))
        .await
        .expect("page");
    let row: Vec<Option<String>> = (0..meta.columns.len())
        .map(|i| texts(&rows, i)[0].clone())
        .collect();
    assert_eq!(row[1].as_deref(), Some("it's ữ"));
    assert_eq!(row[2].as_deref(), Some(r#"{"a": [1, 2]}"#));
    assert_eq!(
        row[3].as_deref(),
        Some("6f1c2d4e-1111-4a3b-9c1d-000000000009")
    );
    assert!(
        row[4]
            .as_deref()
            .expect("at")
            .starts_with("2026-12-03 03:00:00")
    );
    assert_eq!(row[5].as_deref(), Some("12.35"));
    assert_eq!(row[6].as_deref(), Some(r#"{x,"y z"}"#));
    assert_eq!(row[7].as_deref(), Some("meh"));
    assert_eq!(row[9].as_deref(), Some("24.70"));
    scratch.drop().await;
}

#[tokio::test]
async fn inserts_use_defaults_and_deletes_remove_rows() {
    let scratch = Scratch::new().await;
    let meta = scratch
        .session
        .table_meta(&scratch.table)
        .await
        .expect("meta");
    let changes = vec![
        RowChange::Insert {
            values: vec![v("label", Some("third")), v("amount", None)],
        },
        RowChange::Delete {
            key: vec![v("id", Some("2"))],
        },
    ];
    let result = scratch
        .session
        .apply_changes(&meta, &scratch.table, &changes)
        .await
        .expect("apply");
    assert_eq!(result, ApplyResult::Applied { affected: 2 });
    let rows = scratch
        .session
        .table_page(
            &meta,
            &scratch.table,
            &page(
                None,
                vec![SortKey {
                    column: "id".into(),
                    descending: false,
                }],
                10,
            ),
        )
        .await
        .expect("page");
    assert_eq!(
        texts(&rows, 1),
        [Some("first".into()), Some("third".into())]
    );
    assert!(
        texts(&rows, 8)[1].is_some(),
        "created should come from its default"
    );
    assert_eq!(texts(&rows, 5)[1], None);
    scratch.drop().await;
}

#[tokio::test]
async fn a_failing_change_rolls_back_the_whole_set() {
    let scratch = Scratch::new().await;
    let meta = scratch
        .session
        .table_meta(&scratch.table)
        .await
        .expect("meta");
    let changes = vec![
        RowChange::Update {
            key: vec![v("id", Some("1"))],
            set: vec![v("label", Some("changed"))],
        },
        RowChange::Update {
            key: vec![v("id", Some("2"))],
            set: vec![v("label", None)],
        },
    ];
    let result = scratch
        .session
        .apply_changes(&meta, &scratch.table, &changes)
        .await
        .expect("apply");
    let ApplyResult::Rejected { index, error } = result else {
        panic!("expected rejection");
    };
    assert_eq!(index, 1);
    assert_eq!(error.sql.as_ref().map(|s| s.code.as_str()), Some("23502"));

    let observer = connect().await;
    let rows = observer
        .table_page(&meta, &scratch.table, &page(Some("id = 1"), vec![], 1))
        .await
        .expect("page");
    assert_eq!(texts(&rows, 1), [Some("first".into())]);
    assert_eq!(
        scratch.session.transaction_status().await.expect("status"),
        databuntu_core::TxStatus::Idle
    );
    scratch.drop().await;
}

#[tokio::test]
async fn a_row_deleted_elsewhere_is_reported_as_a_conflict() {
    let scratch = Scratch::new().await;
    let meta = scratch
        .session
        .table_meta(&scratch.table)
        .await
        .expect("meta");
    let other = connect().await;
    sql(
        &other,
        &format!("delete from app.\"{}\" where id = 2", scratch.table.table),
    )
    .await;

    let changes = vec![
        RowChange::Update {
            key: vec![v("id", Some("1"))],
            set: vec![v("label", Some("changed"))],
        },
        RowChange::Update {
            key: vec![v("id", Some("2"))],
            set: vec![v("label", Some("gone"))],
        },
    ];
    let ApplyResult::Rejected { index, error } = scratch
        .session
        .apply_changes(&meta, &scratch.table, &changes)
        .await
        .expect("apply")
    else {
        panic!("expected conflict");
    };
    assert_eq!(index, 1);
    assert_eq!(error.kind, ErrorKind::Conflict);
    let rows = other
        .table_page(&meta, &scratch.table, &page(Some("id = 1"), vec![], 1))
        .await
        .expect("page");
    assert_eq!(texts(&rows, 1), [Some("first".into())]);
    scratch.drop().await;
}

#[tokio::test]
async fn full_cell_values_are_fetched_by_key() {
    let scratch = Scratch::new().await;
    let meta = scratch
        .session
        .table_meta(&scratch.table)
        .await
        .expect("meta");
    let long = "x".repeat(70_000);
    sql(
        &scratch.session,
        &format!(
            "update app.\"{}\" set label = '{long}' where id = 1",
            scratch.table.table
        ),
    )
    .await;
    let rows = scratch
        .session
        .table_page(&meta, &scratch.table, &page(Some("id = 1"), vec![], 1))
        .await
        .expect("page");
    assert!(matches!(
        rows[0][1],
        Cell::Truncated {
            total_len: 70_000,
            ..
        }
    ));
    let full = scratch
        .session
        .table_cell(&meta, &scratch.table, &[v("id", Some("1"))], "label")
        .await
        .expect("cell");
    assert_eq!(full.as_deref().map(str::len), Some(70_000));
    let gone = scratch
        .session
        .table_cell(&meta, &scratch.table, &[v("id", Some("999"))], "label")
        .await
        .unwrap_err();
    assert_eq!(gone.kind, ErrorKind::Conflict);
    scratch.drop().await;
}
