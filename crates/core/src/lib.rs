pub mod config;
pub mod driver;
pub mod error;
pub mod meta;
pub mod result;
pub mod sql;

pub use config::{ConnectionConfig, DriverKind, SslMode};
pub use driver::{Catalog, Driver, Session};
pub use error::{CoreError, CoreResult, ErrorKind, SqlErrorInfo};
pub use meta::{
    CompletionColumn, CompletionRelation, CompletionSchema, CompletionSnapshot, MetaKind, MetaNode,
};
pub use result::{
    Cell, ColumnMeta, DEFAULT_MAX_ROWS, ExecuteOptions, QueryEvent, RowBatch, StatementDone,
};
pub use sql::quote_ident;

pub const APP_NAME: &str = "databuntu";
