use serde::{Deserialize, Serialize};

use crate::error::SqlErrorInfo;

pub const DEFAULT_MAX_ROWS: u64 = 100_000;

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecuteOptions {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub max_rows: u64,
    pub cancel_on_limit: bool,
}

impl Default for ExecuteOptions {
    fn default() -> Self {
        Self {
            max_rows: DEFAULT_MAX_ROWS,
            cancel_on_limit: true,
        }
    }
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnMeta {
    pub name: String,
    pub type_name: Option<String>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Null,
    Text(String),
    Truncated { prefix: String, total_len: usize },
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowBatch {
    pub rows: Vec<Vec<Cell>>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatementDone {
    pub returns_rows: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub rows: u64,
    pub limited: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub elapsed_ms: u64,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxStatus {
    Idle,
    InTransaction,
    Failed,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QueryEvent {
    Columns { columns: Vec<ColumnMeta> },
    Rows { batch: RowBatch },
    Done { done: StatementDone },
    Error { error: SqlErrorInfo },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_serialize_to_plain_json_values() {
        let row = vec![
            Cell::Null,
            Cell::Text("NULL".into()),
            Cell::Truncated {
                prefix: "abc".into(),
                total_len: 70_000,
            },
        ];
        let json = serde_json::to_string(&row).expect("serialize");
        assert_eq!(json, r#"[null,"NULL",{"prefix":"abc","total_len":70000}]"#);
        let back: Vec<Cell> = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, row);
    }

    #[test]
    fn events_are_tagged_by_type() {
        let event = QueryEvent::Done {
            done: StatementDone {
                returns_rows: false,
                rows: 3,
                limited: false,
                elapsed_ms: 5,
            },
        };
        let json = serde_json::to_value(&event).expect("serialize");
        assert_eq!(json["type"], "done");
        assert_eq!(json["done"]["rows"], 3);
    }
}
