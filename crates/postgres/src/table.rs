use databuntu_core::{
    ApplyResult, Cell, ColumnValue, CoreError, CoreResult, ErrorKind, MetaKind, PageRequest,
    RowChange, TableColumn, TableMeta, TableRef, quote_ident,
};
use tokio_postgres::types::ToSql;

use crate::errors::map_error;
use crate::session::PgSession;
use crate::values::to_cell;

const MAX_PAGE_ROWS: u32 = 5_000;
const SOURCE: &str = "databuntu_source";

const RELATION_SQL: &str = "
select c.oid, c.relkind::text
from pg_catalog.pg_class c
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
where n.nspname = $1 and c.relname = $2";

const COLUMNS_SQL: &str = "
select a.attname,
       pg_catalog.format_type(a.atttypid, a.atttypmod),
       not a.attnotnull,
       a.atthasdef or a.attidentity <> '',
       a.attidentity = 'a' or a.attgenerated <> ''
from pg_catalog.pg_attribute a
where a.attrelid = $1 and a.attnum > 0 and not a.attisdropped
order by a.attnum";

const UNIQUE_KEYS_SQL: &str = "
select array(
    select a.attname::text
    from unnest(i.indkey) with ordinality as k(attnum, ord)
    join pg_catalog.pg_attribute a on a.attrelid = i.indrelid and a.attnum = k.attnum
    where k.ord <= i.indnkeyatts
    order by k.ord
)
from pg_catalog.pg_index i
join pg_catalog.pg_class ic on ic.oid = i.indexrelid
where i.indrelid = $1 and i.indisunique and i.indpred is null and i.indexprs is null
order by i.indisprimary desc, ic.relname";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub sql: String,
    pub params: Vec<Option<String>>,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorKind::InvalidConfig, message)
}

fn qualified(table: &TableRef) -> String {
    format!(
        "{}.{}",
        quote_ident(&table.schema),
        quote_ident(&table.table)
    )
}

fn column<'a>(meta: &'a TableMeta, name: &str) -> CoreResult<&'a TableColumn> {
    meta.column(name)
        .ok_or_else(|| invalid(format!("unknown column \"{name}\"")))
}

fn writable<'a>(meta: &'a TableMeta, name: &str) -> CoreResult<&'a TableColumn> {
    let col = column(meta, name)?;
    if col.generated {
        return Err(invalid(format!(
            "column \"{name}\" is generated and cannot be written"
        )));
    }
    Ok(col)
}

struct Builder<'a> {
    meta: &'a TableMeta,
    params: Vec<Option<String>>,
}

impl Builder<'_> {
    fn bind(&mut self, col: &TableColumn, value: Option<&String>) -> String {
        self.params.push(value.cloned());
        format!("${}::text::{}", self.params.len(), col.type_name)
    }

    fn key_predicate(&mut self, key: &[ColumnValue]) -> CoreResult<String> {
        let expected = self
            .meta
            .key
            .as_ref()
            .ok_or_else(|| invalid("the table has no primary or unique key"))?;
        let given: Vec<&str> = key.iter().map(|k| k.column.as_str()).collect();
        if given != expected.iter().map(String::as_str).collect::<Vec<_>>() {
            return Err(invalid(format!(
                "row key must be ({})",
                expected.join(", ")
            )));
        }
        let mut parts = Vec::with_capacity(key.len());
        for part in key {
            let col = column(self.meta, &part.column)?;
            let value = part
                .value
                .as_ref()
                .ok_or_else(|| invalid(format!("key column \"{}\" cannot be NULL", part.column)))?;
            let placeholder = self.bind(col, Some(value));
            parts.push(format!("{} = {placeholder}", quote_ident(&col.name)));
        }
        Ok(parts.join(" and "))
    }
}

pub fn build_select(
    meta: &TableMeta,
    table: &TableRef,
    request: &PageRequest,
) -> CoreResult<String> {
    let columns: Vec<String> = meta
        .columns
        .iter()
        .map(|c| format!("{}::text", quote_ident(&c.name)))
        .collect();
    let mut sql = format!(
        "select {} from {} as {SOURCE}",
        columns.join(", "),
        qualified(table)
    );
    if let Some(filter) = request
        .filter
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        sql.push_str(&format!(" where ({filter}\n)"));
    }
    let mut order_keys = request.order.clone();
    for key_column in meta.key.iter().flatten() {
        if !order_keys.iter().any(|o| &o.column == key_column) {
            order_keys.push(databuntu_core::SortKey {
                column: key_column.clone(),
                descending: false,
            });
        }
    }
    if !order_keys.is_empty() {
        let order: CoreResult<Vec<String>> = order_keys
            .iter()
            .map(|key| {
                let col = column(meta, &key.column)?;
                Ok(format!(
                    "{SOURCE}.{} {}",
                    quote_ident(&col.name),
                    if key.descending { "desc" } else { "asc" }
                ))
            })
            .collect();
        sql.push_str(&format!(" order by {}", order?.join(", ")));
    }
    sql.push_str(&format!(
        " limit {} offset {}",
        request.limit.clamp(1, MAX_PAGE_ROWS),
        request.offset
    ));
    Ok(sql)
}

pub fn build_change(
    meta: &TableMeta,
    table: &TableRef,
    change: &RowChange,
) -> CoreResult<Statement> {
    if !meta.editable() {
        return Err(invalid(
            "this relation is read-only: it is not a table with a primary or unique key",
        ));
    }
    let mut builder = Builder {
        meta,
        params: Vec::new(),
    };
    let sql = match change {
        RowChange::Update { key, set } => {
            if set.is_empty() {
                return Err(invalid("an update must change at least one column"));
            }
            let mut assignments = Vec::with_capacity(set.len());
            for value in set {
                let col = writable(meta, &value.column)?;
                let placeholder = builder.bind(col, value.value.as_ref());
                assignments.push(format!("{} = {placeholder}", quote_ident(&col.name)));
            }
            let predicate = builder.key_predicate(key)?;
            format!(
                "update {} set {} where {predicate}",
                qualified(table),
                assignments.join(", ")
            )
        }
        RowChange::Insert { values } if values.is_empty() => {
            format!("insert into {} default values", qualified(table))
        }
        RowChange::Insert { values } => {
            let mut names = Vec::with_capacity(values.len());
            let mut placeholders = Vec::with_capacity(values.len());
            for value in values {
                let col = writable(meta, &value.column)?;
                names.push(quote_ident(&col.name));
                placeholders.push(builder.bind(col, value.value.as_ref()));
            }
            format!(
                "insert into {} ({}) values ({})",
                qualified(table),
                names.join(", "),
                placeholders.join(", ")
            )
        }
        RowChange::Delete { key } => {
            let predicate = builder.key_predicate(key)?;
            format!("delete from {} where {predicate}", qualified(table))
        }
    };
    Ok(Statement {
        sql,
        params: builder.params,
    })
}

fn literal(value: Option<&String>, type_name: &str) -> String {
    match value {
        None => "NULL".to_owned(),
        Some(text) => format!("'{}'::{type_name}", text.replace('\'', "''")),
    }
}

pub fn render_preview(
    meta: &TableMeta,
    table: &TableRef,
    changes: &[RowChange],
) -> CoreResult<String> {
    let mut script = Vec::with_capacity(changes.len());
    for change in changes {
        let statement = build_change(meta, table, change)?;
        let types = placeholder_types(meta, change);
        let mut sql = statement.sql;
        for (index, value) in statement.params.iter().enumerate().rev() {
            let type_name = types.get(index).map_or("text", String::as_str);
            let placeholder = format!("${}::text::{type_name}", index + 1);
            sql = sql.replacen(&placeholder, &literal(value.as_ref(), type_name), 1);
        }
        script.push(format!("{sql};"));
    }
    Ok(script.join("\n"))
}

fn placeholder_types(meta: &TableMeta, change: &RowChange) -> Vec<String> {
    let type_of = |name: &str| {
        meta.column(name)
            .map_or_else(|| "text".to_owned(), |c| c.type_name.clone())
    };
    match change {
        RowChange::Update { key, set } => set
            .iter()
            .chain(key.iter())
            .map(|v| type_of(&v.column))
            .collect(),
        RowChange::Insert { values } => values.iter().map(|v| type_of(&v.column)).collect(),
        RowChange::Delete { key } => key.iter().map(|v| type_of(&v.column)).collect(),
    }
}

fn params_of(statement: &Statement) -> Vec<&(dyn ToSql + Sync)> {
    statement
        .params
        .iter()
        .map(|p| p as &(dyn ToSql + Sync))
        .collect()
}

impl PgSession {
    pub async fn table_meta(&self, table: &TableRef) -> CoreResult<TableMeta> {
        let relation = self
            .client
            .query_opt(RELATION_SQL, &[&table.schema, &table.table])
            .await
            .map_err(map_error)?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorKind::NotFound,
                    format!("relation {} does not exist", qualified(table)),
                )
            })?;
        let oid: u32 = relation.get(0);
        let relkind: String = relation.get(1);
        let kind = match relkind.as_str() {
            "r" | "p" => MetaKind::Table,
            "v" => MetaKind::View,
            "m" => MetaKind::MaterializedView,
            other => {
                return Err(invalid(format!(
                    "relation kind '{other}' cannot be browsed"
                )));
            }
        };
        let columns: Vec<TableColumn> = self
            .client
            .query(COLUMNS_SQL, &[&oid])
            .await
            .map_err(map_error)?
            .iter()
            .map(|row| TableColumn {
                name: row.get(0),
                type_name: row.get(1),
                nullable: row.get(2),
                has_default: row.get(3),
                generated: row.get(4),
            })
            .collect();
        let candidates: Vec<Vec<String>> = self
            .client
            .query(UNIQUE_KEYS_SQL, &[&oid])
            .await
            .map_err(map_error)?
            .iter()
            .map(|row| row.get(0))
            .collect();
        let key = candidates.into_iter().find(|cols| {
            !cols.is_empty()
                && cols
                    .iter()
                    .all(|name| columns.iter().any(|c| &c.name == name && !c.nullable))
        });
        Ok(TableMeta { kind, columns, key })
    }

    pub async fn table_page(
        &self,
        meta: &TableMeta,
        table: &TableRef,
        request: &PageRequest,
    ) -> CoreResult<Vec<Vec<Cell>>> {
        let sql = build_select(meta, table, request)?;
        let rows = self.client.query(&sql, &[]).await.map_err(map_error)?;
        Ok(rows
            .iter()
            .map(|row| {
                (0..meta.columns.len())
                    .map(|i| to_cell(row.get::<_, Option<&str>>(i)))
                    .collect()
            })
            .collect())
    }

    pub async fn table_cell(
        &self,
        meta: &TableMeta,
        table: &TableRef,
        key: &[ColumnValue],
        column_name: &str,
    ) -> CoreResult<Option<String>> {
        let col = column(meta, column_name)?;
        let mut builder = Builder {
            meta,
            params: Vec::new(),
        };
        let predicate = builder.key_predicate(key)?;
        let statement = Statement {
            sql: format!(
                "select {}::text from {} where {predicate}",
                quote_ident(&col.name),
                qualified(table)
            ),
            params: builder.params,
        };
        let row = self
            .client
            .query_opt(&statement.sql, &params_of(&statement))
            .await
            .map_err(map_error)?
            .ok_or_else(|| CoreError::new(ErrorKind::Conflict, "the row no longer exists"))?;
        Ok(row.get(0))
    }

    pub async fn apply_changes(
        &self,
        meta: &TableMeta,
        table: &TableRef,
        changes: &[RowChange],
    ) -> CoreResult<ApplyResult> {
        let mut ordered: Vec<(usize, &RowChange)> = changes.iter().enumerate().collect();
        ordered.sort_by_key(|(_, change)| match change {
            RowChange::Delete { .. } => 0,
            RowChange::Update { .. } => 1,
            RowChange::Insert { .. } => 2,
        });
        let mut statements = Vec::with_capacity(ordered.len());
        for (index, change) in &ordered {
            match build_change(meta, table, change) {
                Ok(statement) => statements.push((*index, change, statement)),
                Err(error) => {
                    return Ok(ApplyResult::Rejected {
                        index: *index,
                        error,
                    });
                }
            }
        }

        self.client
            .batch_execute("begin")
            .await
            .map_err(map_error)?;
        let mut affected = 0;
        for (index, change, statement) in &statements {
            let outcome = self
                .client
                .execute(&statement.sql, &params_of(statement))
                .await;
            let rejection = match outcome {
                Ok(1) => {
                    affected += 1;
                    continue;
                }
                Ok(0) if !matches!(change, RowChange::Insert { .. }) => CoreError::new(
                    ErrorKind::Conflict,
                    "the row was changed or deleted by another session",
                ),
                Ok(n) => CoreError::new(
                    ErrorKind::Conflict,
                    format!("expected to change exactly one row, changed {n}"),
                ),
                Err(err) => map_error(err),
            };
            self.client
                .batch_execute("rollback")
                .await
                .map_err(map_error)?;
            return Ok(ApplyResult::Rejected {
                index: *index,
                error: rejection,
            });
        }
        self.client
            .batch_execute("commit")
            .await
            .map_err(map_error)?;
        Ok(ApplyResult::Applied { affected })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, type_name: &str) -> TableColumn {
        TableColumn {
            name: name.into(),
            type_name: type_name.into(),
            nullable: true,
            has_default: false,
            generated: false,
        }
    }

    fn meta() -> TableMeta {
        let mut line_total = col("line total", "numeric(12,2)");
        line_total.generated = true;
        TableMeta {
            kind: MetaKind::Table,
            columns: vec![
                col("order_id", "bigint"),
                col("Line No", "integer"),
                col("note \"q\"", "text"),
                line_total,
            ],
            key: Some(vec!["order_id".into(), "Line No".into()]),
        }
    }

    fn table() -> TableRef {
        TableRef {
            schema: "Sales Data".into(),
            table: "order_items".into(),
        }
    }

    fn value(column: &str, value: Option<&str>) -> ColumnValue {
        ColumnValue {
            column: column.into(),
            value: value.map(str::to_owned),
        }
    }

    fn key() -> Vec<ColumnValue> {
        vec![value("order_id", Some("1")), value("Line No", Some("2"))]
    }

    fn page(filter: Option<&str>, order: Vec<databuntu_core::SortKey>) -> PageRequest {
        PageRequest {
            filter: filter.map(str::to_owned),
            order,
            offset: 500,
            limit: 500,
        }
    }

    #[test]
    fn select_quotes_identifiers_and_casts_to_text() {
        let mut keyless = meta();
        keyless.key = None;
        let sql = build_select(&keyless, &table(), &page(None, vec![])).expect("sql");
        assert_eq!(
            sql,
            r#"select "order_id"::text, "Line No"::text, "note ""q"""::text, "line total"::text from "Sales Data"."order_items" as databuntu_source limit 500 offset 500"#
        );
    }

    #[test]
    fn select_wraps_the_filter_and_whitelists_order_columns() {
        let order = vec![databuntu_core::SortKey {
            column: "Line No".into(),
            descending: true,
        }];
        let sql =
            build_select(&meta(), &table(), &page(Some(" order_id > 3 "), order)).expect("sql");
        assert!(
            sql.contains(
                " where (order_id > 3\n) order by databuntu_source.\"Line No\" desc, databuntu_source.\"order_id\" asc limit"
            )
        );
        let bad = vec![databuntu_core::SortKey {
            column: "1; drop table x".into(),
            descending: false,
        }];
        assert!(build_select(&meta(), &table(), &page(None, bad)).is_err());
    }

    #[test]
    fn key_columns_make_paging_deterministic() {
        let sql = build_select(&meta(), &table(), &page(None, vec![])).expect("sql");
        assert!(sql.ends_with(
            r#"order by databuntu_source."order_id" asc, databuntu_source."Line No" asc limit 500 offset 500"#
        ));
    }

    #[test]
    fn filter_comment_cannot_swallow_the_limit() {
        let sql =
            build_select(&meta(), &table(), &page(Some("true -- trailing"), vec![])).expect("sql");
        assert!(sql.contains("(true -- trailing\n) order by"));
    }

    #[test]
    fn page_size_is_clamped() {
        let mut request = page(None, vec![]);
        request.limit = 1_000_000;
        assert!(
            build_select(&meta(), &table(), &request)
                .expect("sql")
                .ends_with("limit 5000 offset 500")
        );
    }

    #[test]
    fn update_binds_values_and_key_with_type_casts() {
        let change = RowChange::Update {
            key: key(),
            set: vec![value("note \"q\"", Some("it's")), value("order_id", None)],
        };
        let statement = build_change(&meta(), &table(), &change).expect("statement");
        assert_eq!(
            statement.sql,
            r#"update "Sales Data"."order_items" set "note ""q""" = $1::text::text, "order_id" = $2::text::bigint where "order_id" = $3::text::bigint and "Line No" = $4::text::integer"#
        );
        assert_eq!(
            statement.params,
            vec![
                Some("it's".into()),
                None,
                Some("1".into()),
                Some("2".into())
            ]
        );
    }

    #[test]
    fn insert_skips_omitted_columns_and_supports_default_values() {
        let change = RowChange::Insert {
            values: vec![value("order_id", Some("9")), value("Line No", Some("1"))],
        };
        let statement = build_change(&meta(), &table(), &change).expect("statement");
        assert_eq!(
            statement.sql,
            r#"insert into "Sales Data"."order_items" ("order_id", "Line No") values ($1::text::bigint, $2::text::integer)"#
        );
        let empty = build_change(&meta(), &table(), &RowChange::Insert { values: vec![] })
            .expect("statement");
        assert_eq!(
            empty.sql,
            r#"insert into "Sales Data"."order_items" default values"#
        );
    }

    #[test]
    fn delete_uses_the_full_key() {
        let statement =
            build_change(&meta(), &table(), &RowChange::Delete { key: key() }).expect("statement");
        assert_eq!(
            statement.sql,
            r#"delete from "Sales Data"."order_items" where "order_id" = $1::text::bigint and "Line No" = $2::text::integer"#
        );
    }

    #[test]
    fn generated_unknown_and_partial_key_columns_are_rejected() {
        let generated = RowChange::Update {
            key: key(),
            set: vec![value("line total", Some("1"))],
        };
        assert!(build_change(&meta(), &table(), &generated).is_err());
        let unknown = RowChange::Insert {
            values: vec![value("nope", Some("1"))],
        };
        assert!(build_change(&meta(), &table(), &unknown).is_err());
        let partial = RowChange::Delete {
            key: vec![value("order_id", Some("1"))],
        };
        assert!(build_change(&meta(), &table(), &partial).is_err());
        let null_key = RowChange::Delete {
            key: vec![value("order_id", None), value("Line No", Some("1"))],
        };
        assert!(build_change(&meta(), &table(), &null_key).is_err());
        let empty_update = RowChange::Update {
            key: key(),
            set: vec![],
        };
        assert!(build_change(&meta(), &table(), &empty_update).is_err());
    }

    #[test]
    fn read_only_relations_refuse_changes() {
        let mut view = meta();
        view.kind = MetaKind::View;
        assert!(build_change(&view, &table(), &RowChange::Delete { key: key() }).is_err());
        let mut keyless = meta();
        keyless.key = None;
        assert!(!keyless.editable());
        assert!(build_change(&keyless, &table(), &RowChange::Insert { values: vec![] }).is_err());
    }

    #[test]
    fn preview_inlines_escaped_literals() {
        let changes = vec![
            RowChange::Update {
                key: key(),
                set: vec![value("note \"q\"", Some("it's")), value("order_id", None)],
            },
            RowChange::Delete { key: key() },
        ];
        let preview = render_preview(&meta(), &table(), &changes).expect("preview");
        assert_eq!(
            preview,
            "update \"Sales Data\".\"order_items\" set \"note \"\"q\"\"\" = 'it''s'::text, \"order_id\" = NULL where \"order_id\" = '1'::bigint and \"Line No\" = '2'::integer;\ndelete from \"Sales Data\".\"order_items\" where \"order_id\" = '1'::bigint and \"Line No\" = '2'::integer;"
        );
    }
}
