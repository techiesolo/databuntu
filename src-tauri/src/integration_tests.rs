use databuntu_core::{
    ConnectionConfig, ConnectionStore, ErrorKind, MemoryStore, MetaKind, SecretStore,
};
use secrecy::ExposeSecret;
use uuid::Uuid;

use crate::commands::{catalog, connections};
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
