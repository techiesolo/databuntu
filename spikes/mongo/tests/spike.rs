use databuntu_core::{Catalog, Cell, ExecuteOptions, MetaKind, QueryEvent, Session};
use databuntu_mongo_spike::MongoSession;
use mongodb::bson::doc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const URI: &str = "mongodb://127.0.0.1:57017";

#[tokio::test]
async fn contract_covers_browsing_and_a_find_but_flattens_documents() {
    let client = mongodb::Client::with_uri_str(URI).await.expect("client");
    let users = client.database("shop").collection("users");
    users.drop().await.expect("drop");
    users
        .insert_many([
            doc! { "name": "alice", "address": { "city": "Hà Nội", "zip": "100000" }, "tags": ["a", "b"] },
            doc! { "name": "bob", "age": 31 },
        ])
        .await
        .expect("insert");

    let session = MongoSession::connect(URI, "shop").await.expect("connect");
    assert!(session.server_version().starts_with("4.4"));

    let databases = session.children(&[]).await.expect("dbs");
    assert!(databases.iter().any(|d| d.name == "shop"));
    let collections = session.children(&["shop".into()]).await.expect("collections");
    assert_eq!(collections[0].name, "users");
    assert_eq!(collections[0].kind, MetaKind::Table, "no Collection kind exists yet");

    let snapshot = session.completion_snapshot().await.expect("snapshot");
    let fields: Vec<_> = snapshot.schemas[0].relations[0].columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(fields, ["_id", "address", "age", "name", "tags"]);

    let (tx, mut rx) = mpsc::channel(8);
    session
        .execute(
            r#"{"find": "users", "filter": {"name": "alice"}}"#,
            ExecuteOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .expect("find");
    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        events.push(event);
    }
    let QueryEvent::Rows { batch } = &events[1] else {
        panic!("rows expected: {events:?}");
    };
    let address = &batch.rows[0][2];
    assert_eq!(address, &Cell::Text(r#"{"city":"Hà Nội","zip":"100000"}"#.into()));
    println!("FLATTENED ROW: {:?}", batch.rows[0]);
}
