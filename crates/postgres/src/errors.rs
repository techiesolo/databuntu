use std::error::Error as StdError;
use std::io;

use databuntu_core::{CoreError, ErrorKind, SqlErrorInfo};
use tokio_postgres::error::{DbError, ErrorPosition};

pub fn sql_info(db: &DbError) -> SqlErrorInfo {
    SqlErrorInfo {
        code: db.code().code().to_owned(),
        message: db.message().to_owned(),
        detail: db.detail().map(str::to_owned),
        hint: db.hint().map(str::to_owned),
        position: match db.position() {
            Some(ErrorPosition::Original(pos)) => Some(*pos),
            _ => None,
        },
    }
}

pub fn map_error(err: tokio_postgres::Error) -> CoreError {
    if let Some(db) = err.as_db_error() {
        let info = sql_info(db);
        let kind = if info.code.starts_with("28") {
            ErrorKind::Auth
        } else {
            ErrorKind::Sql
        };
        return CoreError::from_sql(kind, info);
    }
    let kind = transport_kind(&err);
    CoreError::new(kind, describe(&err))
}

fn transport_kind(err: &tokio_postgres::Error) -> ErrorKind {
    let mut source: Option<&(dyn StdError + 'static)> = err.source();
    while let Some(current) = source {
        if current.downcast_ref::<rustls::Error>().is_some() {
            return ErrorKind::Tls;
        }
        if let Some(io_err) = current.downcast_ref::<io::Error>() {
            if io_err
                .get_ref()
                .is_some_and(|inner| inner.downcast_ref::<rustls::Error>().is_some())
            {
                return ErrorKind::Tls;
            }
            return match io_err.kind() {
                io::ErrorKind::TimedOut => ErrorKind::Timeout,
                _ => ErrorKind::Network,
            };
        }
        source = current.source();
    }
    let text = err.to_string().to_lowercase();
    if text.contains("timeout") || text.contains("timed out") {
        ErrorKind::Timeout
    } else if text.contains("tls") || text.contains("ssl") {
        ErrorKind::Tls
    } else if text.contains("password") || text.contains("authentication") {
        ErrorKind::Auth
    } else {
        ErrorKind::Network
    }
}

fn describe(err: &tokio_postgres::Error) -> String {
    let mut message = err.to_string();
    let mut source = err.source();
    while let Some(current) = source {
        let part = current.to_string();
        if !message.contains(&part) {
            message.push_str(": ");
            message.push_str(&part);
        }
        source = current.source();
    }
    message
}
