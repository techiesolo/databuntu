pub mod config;
pub mod config_store;
pub mod driver;
pub mod error;
pub mod meta;
pub mod result;
pub mod secrets;
pub mod sql;

pub use config::{ConnectionConfig, DriverKind, SslMode};
pub use config_store::{ConnectionStore, LoadOutcome};
pub use driver::{Catalog, Driver, Session};
pub use error::{CoreError, CoreResult, ErrorKind, SqlErrorInfo};
pub use meta::{
    CompletionColumn, CompletionRelation, CompletionSchema, CompletionSnapshot, MetaKind, MetaNode,
};
pub use result::{
    Cell, ColumnMeta, DEFAULT_MAX_ROWS, ExecuteOptions, QueryEvent, RowBatch, StatementDone,
};
pub use secrets::{FallbackStore, MemoryStore, SecretStore};
pub use sql::quote_ident;

pub const APP_NAME: &str = "databuntu";
