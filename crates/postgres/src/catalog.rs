use async_trait::async_trait;
use databuntu_core::{
    Catalog, CompletionColumn, CompletionRelation, CompletionSchema, CompletionSnapshot, CoreError,
    CoreResult, ErrorKind, MetaKind, MetaNode,
};
use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::errors::map_error;
use crate::session::PgSession;

const DATABASES_SQL: &str = "
select datname, pg_catalog.shobj_description(oid, 'pg_database')
from pg_catalog.pg_database
where datallowconn and not datistemplate
order by datname";

const SCHEMAS_SQL: &str = "
select nspname, pg_catalog.obj_description(oid, 'pg_namespace')
from pg_catalog.pg_namespace
where nspname !~ '^pg_toast' and nspname !~ '^pg_temp_'
order by nspname";

const GROUP_COUNTS_SQL: &str = "
select
    (select count(*) from pg_catalog.pg_class c where c.relnamespace = n.oid and c.relkind in ('r', 'p')),
    (select count(*) from pg_catalog.pg_class c where c.relnamespace = n.oid and c.relkind = 'v'),
    (select count(*) from pg_catalog.pg_class c where c.relnamespace = n.oid and c.relkind = 'm'),
    (select count(*) from pg_catalog.pg_proc p where p.pronamespace = n.oid and p.prokind in ('f', 'p')),
    (select count(*) from pg_catalog.pg_class c where c.relnamespace = n.oid and c.relkind = 'S')
from pg_catalog.pg_namespace n
where n.nspname = $1";

const RELATIONS_SQL: &str = "
select c.relname, pg_catalog.obj_description(c.oid, 'pg_class')
from pg_catalog.pg_class c
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
where n.nspname = $1 and c.relkind::text = any($2)
order by c.relname";

const FUNCTIONS_SQL: &str = "
select p.proname || '(' || pg_catalog.pg_get_function_identity_arguments(p.oid) || ')',
       pg_catalog.pg_get_function_result(p.oid)
from pg_catalog.pg_proc p
join pg_catalog.pg_namespace n on n.oid = p.pronamespace
where n.nspname = $1 and p.prokind in ('f', 'p')
order by 1";

const COLUMNS_SQL: &str = "
select a.attname,
       pg_catalog.format_type(a.atttypid, a.atttypmod) || case when a.attnotnull then ' not null' else '' end
from pg_catalog.pg_attribute a
join pg_catalog.pg_class c on c.oid = a.attrelid
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
where n.nspname = $1 and c.relname = $2 and a.attnum > 0 and not a.attisdropped
order by a.attnum";

const INDEXES_SQL: &str = "
select ic.relname, pg_catalog.pg_get_indexdef(i.indexrelid)
from pg_catalog.pg_index i
join pg_catalog.pg_class ic on ic.oid = i.indexrelid
join pg_catalog.pg_class c on c.oid = i.indrelid
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
where n.nspname = $1 and c.relname = $2
order by ic.relname";

const KEYS_SQL: &str = "
select con.conname, pg_catalog.pg_get_constraintdef(con.oid)
from pg_catalog.pg_constraint con
join pg_catalog.pg_class c on c.oid = con.conrelid
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
where n.nspname = $1 and c.relname = $2 and con.contype in ('p', 'u', 'f', 'c', 'x')
order by con.contype = 'p' desc, con.conname";

const COMPLETION_SQL: &str = "
select n.nspname, c.relname, c.relkind::text, a.attname, pg_catalog.format_type(a.atttypid, a.atttypmod)
from pg_catalog.pg_class c
join pg_catalog.pg_namespace n on n.oid = c.relnamespace
left join pg_catalog.pg_attribute a on a.attrelid = c.oid and a.attnum > 0 and not a.attisdropped
where c.relkind in ('r', 'p', 'v', 'm', 'f')
  and n.nspname not in ('pg_catalog', 'information_schema')
  and n.nspname !~ '^pg_toast' and n.nspname !~ '^pg_temp_'
order by n.nspname, c.relname, a.attnum";

#[derive(Clone, Copy)]
struct Group {
    id: &'static str,
    label: &'static str,
}

const SCHEMA_GROUPS: [Group; 5] = [
    Group {
        id: "tables",
        label: "Tables",
    },
    Group {
        id: "views",
        label: "Views",
    },
    Group {
        id: "materialized_views",
        label: "Materialized views",
    },
    Group {
        id: "functions",
        label: "Functions",
    },
    Group {
        id: "sequences",
        label: "Sequences",
    },
];

const COLUMNS_GROUP: Group = Group {
    id: "columns",
    label: "Columns",
};
const INDEXES_GROUP: Group = Group {
    id: "indexes",
    label: "Indexes",
};
const KEYS_GROUP: Group = Group {
    id: "keys",
    label: "Keys",
};

fn relation_groups(group_id: &str) -> Option<&'static [Group]> {
    match group_id {
        "tables" => Some(&[COLUMNS_GROUP, INDEXES_GROUP, KEYS_GROUP]),
        "views" => Some(&[COLUMNS_GROUP]),
        "materialized_views" => Some(&[COLUMNS_GROUP, INDEXES_GROUP]),
        _ => None,
    }
}

fn relation_kind(group_id: &str) -> Option<(MetaKind, &'static [&'static str])> {
    match group_id {
        "tables" => Some((MetaKind::Table, &["r", "p"])),
        "views" => Some((MetaKind::View, &["v"])),
        "materialized_views" => Some((MetaKind::MaterializedView, &["m"])),
        "sequences" => Some((MetaKind::Sequence, &["S"])),
        _ => None,
    }
}

fn child_path(parent: &[String], segment: &str) -> Vec<String> {
    let mut path = parent.to_vec();
    path.push(segment.to_owned());
    path
}

fn not_found(path: &[String]) -> CoreError {
    CoreError::new(
        ErrorKind::NotFound,
        format!("unknown catalog path: /{}", path.join("/")),
    )
}

fn group_node(parent: &[String], group: Group, count: Option<i64>) -> MetaNode {
    MetaNode {
        path: child_path(parent, group.id),
        kind: MetaKind::Group,
        name: group.label.to_owned(),
        detail: count.map(|c| c.to_string()),
        has_children: count != Some(0),
    }
}

fn named_nodes(
    parent: &[String],
    rows: &[Row],
    kind: MetaKind,
    has_children: bool,
) -> Vec<MetaNode> {
    rows.iter()
        .map(|row| {
            let name: String = row.get(0);
            MetaNode {
                path: child_path(parent, &name),
                kind,
                name,
                detail: row.get(1),
                has_children,
            }
        })
        .collect()
}

impl PgSession {
    async fn rows(&self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> CoreResult<Vec<Row>> {
        self.client.query(sql, params).await.map_err(map_error)
    }

    async fn schema_groups(&self, path: &[String], schema: &str) -> CoreResult<Vec<MetaNode>> {
        let counts = self.rows(GROUP_COUNTS_SQL, &[&schema]).await?;
        let row = counts.first().ok_or_else(|| not_found(path))?;
        Ok(SCHEMA_GROUPS
            .iter()
            .enumerate()
            .map(|(i, group)| group_node(path, *group, Some(row.get(i))))
            .collect())
    }

    async fn group_members(
        &self,
        path: &[String],
        schema: &str,
        group_id: &str,
    ) -> CoreResult<Vec<MetaNode>> {
        if group_id == "functions" {
            let rows = self.rows(FUNCTIONS_SQL, &[&schema]).await?;
            return Ok(named_nodes(path, &rows, MetaKind::Function, false));
        }
        let (kind, relkinds) = relation_kind(group_id).ok_or_else(|| not_found(path))?;
        let rows = self.rows(RELATIONS_SQL, &[&schema, &relkinds]).await?;
        Ok(named_nodes(
            path,
            &rows,
            kind,
            relation_groups(group_id).is_some(),
        ))
    }

    fn relation_sections(path: &[String], group_id: &str) -> CoreResult<Vec<MetaNode>> {
        let groups = relation_groups(group_id).ok_or_else(|| not_found(path))?;
        Ok(groups
            .iter()
            .map(|group| group_node(path, *group, None))
            .collect())
    }

    async fn relation_details(
        &self,
        path: &[String],
        schema: &str,
        relation: &str,
        section: &str,
    ) -> CoreResult<Vec<MetaNode>> {
        let (sql, kind) = match section {
            "columns" => (COLUMNS_SQL, MetaKind::Column),
            "indexes" => (INDEXES_SQL, MetaKind::Index),
            "keys" => (KEYS_SQL, MetaKind::Key),
            _ => return Err(not_found(path)),
        };
        let rows = self.rows(sql, &[&schema, &relation]).await?;
        Ok(named_nodes(path, &rows, kind, false))
    }

    fn ensure_current_database(&self, path: &[String]) -> CoreResult<()> {
        match path.first() {
            Some(db) if db == databuntu_core::Session::database(self) => Ok(()),
            Some(db) => Err(CoreError::new(
                ErrorKind::NotFound,
                format!("database '{db}' is not the database of this session"),
            )),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl Catalog for PgSession {
    async fn children(&self, path: &[String]) -> CoreResult<Vec<MetaNode>> {
        self.ensure_current_database(path)?;
        match path {
            [] => {
                let rows = self.rows(DATABASES_SQL, &[]).await?;
                let current = databuntu_core::Session::database(self);
                Ok(named_nodes(path, &rows, MetaKind::Database, true)
                    .into_iter()
                    .map(|node| MetaNode {
                        has_children: node.name == current,
                        ..node
                    })
                    .collect())
            }
            [_db] => {
                let rows = self.rows(SCHEMAS_SQL, &[]).await?;
                Ok(named_nodes(path, &rows, MetaKind::Schema, true))
            }
            [_db, schema] => self.schema_groups(path, schema).await,
            [_db, schema, group] => self.group_members(path, schema, group).await,
            [_db, _schema, group, _relation] => Self::relation_sections(path, group),
            [_db, schema, group, relation, section] if relation_groups(group).is_some() => {
                self.relation_details(path, schema, relation, section).await
            }
            _ => Err(not_found(path)),
        }
    }

    async fn completion_snapshot(&self) -> CoreResult<CompletionSnapshot> {
        let rows = self.rows(COMPLETION_SQL, &[]).await?;
        let mut snapshot = CompletionSnapshot::default();
        for row in &rows {
            let schema_name: String = row.get(0);
            let relation_name: String = row.get(1);
            let relkind: String = row.get(2);
            let column: Option<String> = row.get(3);
            let type_name: Option<String> = row.get(4);

            if snapshot
                .schemas
                .last()
                .is_none_or(|s| s.name != schema_name)
            {
                snapshot.schemas.push(CompletionSchema {
                    name: schema_name,
                    relations: Vec::new(),
                });
            }
            let Some(schema) = snapshot.schemas.last_mut() else {
                continue;
            };
            if schema
                .relations
                .last()
                .is_none_or(|r| r.name != relation_name)
            {
                schema.relations.push(CompletionRelation {
                    name: relation_name,
                    kind: match relkind.as_str() {
                        "v" => MetaKind::View,
                        "m" => MetaKind::MaterializedView,
                        _ => MetaKind::Table,
                    },
                    columns: Vec::new(),
                });
            }
            if let (Some(relation), Some(name), Some(type_name)) =
                (schema.relations.last_mut(), column, type_name)
            {
                relation.columns.push(CompletionColumn { name, type_name });
            }
        }
        Ok(snapshot)
    }
}
