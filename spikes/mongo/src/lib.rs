use std::collections::BTreeSet;

use async_trait::async_trait;
use databuntu_core::{
    Catalog, Cell, ColumnMeta, CompletionColumn, CompletionRelation, CompletionSchema,
    CompletionSnapshot, CoreError, CoreResult, ErrorKind, ExecuteOptions, MetaKind, MetaNode,
    QueryEvent, RowBatch, Session, StatementDone, TxStatus,
};
use futures_util::TryStreamExt;
use mongodb::Client;
use mongodb::bson::{Bson, Document};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct MongoSession {
    client: Client,
    database: String,
    version: String,
}

fn failure(err: mongodb::error::Error) -> CoreError {
    CoreError::new(ErrorKind::Network, err.to_string())
}

impl MongoSession {
    pub async fn connect(uri: &str, database: &str) -> CoreResult<Self> {
        let client = Client::with_uri_str(uri).await.map_err(failure)?;
        let info = client
            .database("admin")
            .run_command(mongodb::bson::doc! { "buildInfo": 1 })
            .await
            .map_err(failure)?;
        Ok(Self {
            client,
            database: database.to_owned(),
            version: info.get_str("version").unwrap_or("unknown").to_owned(),
        })
    }
}

fn node(path: &[String], name: String, kind: MetaKind, has_children: bool) -> MetaNode {
    let mut full = path.to_vec();
    full.push(name.clone());
    MetaNode {
        path: full,
        kind,
        name,
        detail: None,
        has_children,
    }
}

fn to_text(value: &Bson) -> Cell {
    match value {
        Bson::Null => Cell::Null,
        Bson::String(s) => Cell::Text(s.clone()),
        other => Cell::Text(other.clone().into_relaxed_extjson().to_string()),
    }
}

#[async_trait]
impl Catalog for MongoSession {
    async fn children(&self, path: &[String]) -> CoreResult<Vec<MetaNode>> {
        match path {
            [] => Ok(self
                .client
                .list_database_names()
                .await
                .map_err(failure)?
                .into_iter()
                .map(|name| node(path, name, MetaKind::Database, true))
                .collect()),
            [db] => Ok(self
                .client
                .database(db)
                .list_collection_names()
                .await
                .map_err(failure)?
                .into_iter()
                .map(|name| node(path, name, MetaKind::Table, false))
                .collect()),
            _ => Err(CoreError::new(ErrorKind::NotFound, "collections have no children")),
        }
    }

    async fn completion_snapshot(&self) -> CoreResult<CompletionSnapshot> {
        let db = self.client.database(&self.database);
        let mut relations = Vec::new();
        for name in db.list_collection_names().await.map_err(failure)? {
            let sample: Vec<Document> = db
                .collection::<Document>(&name)
                .find(Document::new())
                .limit(50)
                .await
                .map_err(failure)?
                .try_collect()
                .await
                .map_err(failure)?;
            let fields: BTreeSet<String> = sample.iter().flat_map(|d| d.keys().cloned()).collect();
            relations.push(CompletionRelation {
                name,
                kind: MetaKind::Table,
                columns: fields
                    .into_iter()
                    .map(|name| CompletionColumn {
                        name,
                        type_name: "any".into(),
                    })
                    .collect(),
            });
        }
        Ok(CompletionSnapshot {
            schemas: vec![CompletionSchema {
                name: self.database.clone(),
                relations,
            }],
        })
    }
}

#[async_trait]
impl Session for MongoSession {
    fn server_version(&self) -> &str {
        &self.version
    }

    fn database(&self) -> &str {
        &self.database
    }

    async fn transaction_status(&self) -> CoreResult<TxStatus> {
        Ok(TxStatus::Idle)
    }

    async fn execute(
        &self,
        command: &str,
        options: ExecuteOptions,
        sink: mpsc::Sender<QueryEvent>,
        _cancel: CancellationToken,
    ) -> CoreResult<()> {
        let request: serde_json::Value = serde_json::from_str(command)
            .map_err(|e| CoreError::new(ErrorKind::InvalidConfig, format!("expected a JSON command: {e}")))?;
        let collection = request["find"]
            .as_str()
            .ok_or_else(|| CoreError::new(ErrorKind::InvalidConfig, "only {\"find\": ...} is supported"))?;
        let filter: Document = mongodb::bson::to_document(&request["filter"])
            .unwrap_or_default();
        let started = std::time::Instant::now();
        let documents: Vec<Document> = self
            .client
            .database(&self.database)
            .collection::<Document>(collection)
            .find(filter)
            .limit(i64::try_from(options.max_rows).unwrap_or(i64::MAX))
            .await
            .map_err(failure)?
            .try_collect()
            .await
            .map_err(failure)?;

        let mut columns: Vec<String> = Vec::new();
        for document in &documents {
            for key in document.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
        let rows = documents
            .iter()
            .map(|d| {
                columns
                    .iter()
                    .map(|c| d.get(c).map_or(Cell::Null, to_text))
                    .collect()
            })
            .collect();
        let _ = sink
            .send(QueryEvent::Columns {
                columns: columns
                    .into_iter()
                    .map(|name| ColumnMeta {
                        name,
                        type_name: None,
                    })
                    .collect(),
            })
            .await;
        let _ = sink.send(QueryEvent::Rows { batch: RowBatch { rows } }).await;
        let _ = sink
            .send(QueryEvent::Done {
                done: StatementDone {
                    returns_rows: true,
                    rows: documents.len() as u64,
                    limited: false,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                },
            })
            .await;
        Ok(())
    }
}
