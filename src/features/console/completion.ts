import type { SQLNamespace } from "@codemirror/lang-sql"
import type { CompletionSnapshot } from "@/lib/bindings/CompletionSnapshot"

export function snapshotToNamespace(snapshot: CompletionSnapshot): SQLNamespace {
  const namespace: Record<string, Record<string, string[]>> = {}
  for (const schema of snapshot.schemas) {
    const relations: Record<string, string[]> = {}
    for (const relation of schema.relations) {
      relations[relation.name] = relation.columns.map((column) => column.name)
    }
    namespace[schema.name] = relations
  }
  return namespace
}

const DDL = /^\s*(create|alter|drop|comment|truncate)\b/i

export function changesSchema(sql: string): boolean {
  return sql.split(";").some((statement) => DDL.test(statement.replace(/^\s*(--[^\n]*\n\s*)*/, "")))
}
