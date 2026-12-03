use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetaKind {
    Database,
    Schema,
    Group,
    Table,
    View,
    MaterializedView,
    Function,
    Sequence,
    Column,
    Index,
    Key,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaNode {
    pub path: Vec<String>,
    pub kind: MetaKind,
    pub name: String,
    pub detail: Option<String>,
    pub has_children: bool,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionSnapshot {
    pub schemas: Vec<CompletionSchema>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionSchema {
    pub name: String,
    pub relations: Vec<CompletionRelation>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRelation {
    pub name: String,
    pub kind: MetaKind,
    pub columns: Vec<CompletionColumn>,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionColumn {
    pub name: String,
    pub type_name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_node_serializes_with_snake_case_kind() {
        let node = MetaNode {
            path: vec![
                "db".into(),
                "app".into(),
                "materialized_views".into(),
                "totals".into(),
            ],
            kind: MetaKind::MaterializedView,
            name: "totals".into(),
            detail: None,
            has_children: true,
        };
        let json = serde_json::to_value(&node).expect("serialize");
        assert_eq!(json["kind"], "materialized_view");
        assert_eq!(json["path"][3], "totals");
        assert_eq!(json["has_children"], true);
    }
}
