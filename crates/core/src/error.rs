use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    InvalidConfig,
    Auth,
    Network,
    Timeout,
    Tls,
    PasswordRequired,
    SecretStorageUnavailable,
    Sql,
    NotFound,
    Busy,
    Conflict,
    Internal,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlErrorInfo {
    pub code: String,
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
    pub position: Option<u32>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct CoreError {
    pub kind: ErrorKind,
    pub message: String,
    pub sql: Option<Box<SqlErrorInfo>>,
}

impl CoreError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            sql: None,
        }
    }

    pub fn invalid_config(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidConfig, message)
    }

    pub fn from_sql(kind: ErrorKind, info: SqlErrorInfo) -> Self {
        Self {
            kind,
            message: info.message.clone(),
            sql: Some(Box::new(info)),
        }
    }
}

pub type CoreResult<T> = Result<T, CoreError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_error_keeps_server_details_for_the_frontend() {
        let err = CoreError::from_sql(
            ErrorKind::Sql,
            SqlErrorInfo {
                code: "42601".into(),
                message: "syntax error at or near \"selec\"".into(),
                detail: None,
                hint: None,
                position: Some(1),
            },
        );
        assert_eq!(err.to_string(), "syntax error at or near \"selec\"");
        let json = serde_json::to_value(&err).expect("serialize");
        assert_eq!(json["kind"], "sql");
        assert_eq!(json["sql"]["code"], "42601");
        assert_eq!(json["sql"]["position"], 1);
    }
}
