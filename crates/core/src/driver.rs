use async_trait::async_trait;
use secrecy::SecretString;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::config::ConnectionConfig;
use crate::error::CoreResult;
use crate::meta::{CompletionSnapshot, MetaNode};
use crate::result::{ExecuteOptions, QueryEvent, TxStatus};

#[async_trait]
pub trait Driver: Send + Sync {
    async fn connect(
        &self,
        config: &ConnectionConfig,
        password: Option<SecretString>,
    ) -> CoreResult<Box<dyn Session>>;
}

#[async_trait]
pub trait Catalog: Send + Sync {
    async fn children(&self, path: &[String]) -> CoreResult<Vec<MetaNode>>;

    async fn completion_snapshot(&self) -> CoreResult<CompletionSnapshot>;
}

#[async_trait]
pub trait Session: Catalog {
    fn server_version(&self) -> &str;

    fn database(&self) -> &str;

    async fn transaction_status(&self) -> CoreResult<TxStatus>;

    async fn execute(
        &self,
        sql: &str,
        options: ExecuteOptions,
        sink: mpsc::Sender<QueryEvent>,
        cancel: CancellationToken,
    ) -> CoreResult<()>;
}
