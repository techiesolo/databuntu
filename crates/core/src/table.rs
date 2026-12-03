use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::meta::MetaKind;

pub const TABLE_PAGE_SIZE: u32 = 500;

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRef {
    pub schema: String,
    pub table: String,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableColumn {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
    pub has_default: bool,
    pub generated: bool,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableMeta {
    pub kind: MetaKind,
    pub columns: Vec<TableColumn>,
    pub key: Option<Vec<String>>,
}

impl TableMeta {
    pub fn editable(&self) -> bool {
        self.kind == MetaKind::Table && self.key.is_some()
    }

    pub fn column(&self, name: &str) -> Option<&TableColumn> {
        self.columns.iter().find(|c| c.name == name)
    }
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKey {
    pub column: String,
    pub descending: bool,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRequest {
    pub filter: Option<String>,
    pub order: Vec<SortKey>,
    pub offset: u32,
    pub limit: u32,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnValue {
    pub column: String,
    pub value: Option<String>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RowChange {
    Update {
        key: Vec<ColumnValue>,
        set: Vec<ColumnValue>,
    },
    Insert {
        values: Vec<ColumnValue>,
    },
    Delete {
        key: Vec<ColumnValue>,
    },
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ApplyResult {
    Applied {
        #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
        affected: u64,
    },
    Rejected {
        #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
        index: usize,
        error: CoreError,
    },
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TablePage {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<crate::result::Cell>>,
}
