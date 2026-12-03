import { CompletionContext, type CompletionResult } from "@codemirror/autocomplete"
import { PostgreSQL, sql } from "@codemirror/lang-sql"
import { EditorState } from "@codemirror/state"
import { describe, expect, it } from "vitest"
import type { CompletionSnapshot } from "@/lib/bindings/CompletionSnapshot"
import { changesSchema, snapshotToNamespace } from "./completion"

const snapshot: CompletionSnapshot = {
  schemas: [
    {
      name: "app",
      relations: [
        {
          name: "users",
          kind: "table",
          columns: [
            { name: "id", type_name: "bigint" },
            { name: "email", type_name: "text" },
          ],
        },
        { name: "orders", kind: "table", columns: [{ name: "total", type_name: "numeric" }] },
      ],
    },
    { name: "public", relations: [{ name: "settings", kind: "table", columns: [] }] },
  ],
}

async function complete(doc: string): Promise<string[]> {
  const state = EditorState.create({
    doc,
    extensions: [
      sql({ dialect: PostgreSQL, schema: snapshotToNamespace(snapshot), defaultSchema: "public" }),
    ],
  })
  const context = new CompletionContext(state, doc.length, true)
  const labels: string[] = []
  for (const source of state.languageDataAt<(c: CompletionContext) => Promise<CompletionResult | null>>(
    "autocomplete",
    doc.length,
  )) {
    const result = await source(context)
    if (result) labels.push(...result.options.map((o) => o.label))
  }
  return labels
}

describe("schema completion", () => {
  it("maps the snapshot into a nested namespace", () => {
    expect(snapshotToNamespace(snapshot)).toEqual({
      app: { users: ["id", "email"], orders: ["total"] },
      public: { settings: [] },
    })
  })

  it("suggests tables of a schema after the schema name", async () => {
    expect(await complete("select * from app.")).toEqual(expect.arrayContaining(["users", "orders"]))
  })

  it("suggests columns through a table alias", async () => {
    const withAlias = await complete("select * from app.users u where u.")
    expect(withAlias).toEqual(expect.arrayContaining(["id", "email"]))
  })

  it("offers default-schema tables without qualification", async () => {
    expect(await complete("select * from sett")).toEqual(expect.arrayContaining(["settings"]))
  })
})

describe("changesSchema", () => {
  it("detects DDL anywhere in a script", () => {
    expect(changesSchema("select 1; create table t (id int)")).toBe(true)
    expect(changesSchema("-- note\nALTER TABLE t ADD c int")).toBe(true)
    expect(changesSchema("select 'create table'")).toBe(false)
    expect(changesSchema("update t set created = now()")).toBe(false)
  })
})
