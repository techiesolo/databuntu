import { describe, expect, it } from "vitest"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import type { MetaNode } from "@/lib/bindings/MetaNode"
import {
  connectionKey,
  descendantKeys,
  flattenTree,
  ownedBy,
  nodeKey,
  qualifiedName,
  quoteIdentifier,
  type ChildState,
} from "./tree-model"

const conn: ConnectionConfig = {
  id: "c1",
  name: "local",
  driver: "postgres",
  host: "localhost",
  port: 5432,
  database: "app",
  user: "u",
  ssl_mode: "prefer",
  connect_timeout_s: 10,
}

const node = (path: string[], kind: MetaNode["kind"], hasChildren = true): MetaNode => ({
  path,
  kind,
  name: path[path.length - 1],
  detail: null,
  has_children: hasChildren,
})

const connected = new Set(["c1"])
const dbNode = node(["app"], "database")
const schemaNode = node(["app", "public"], "schema")
const otherSchema = node(["app", "sales"], "schema")
const tables = node(["app", "public", "tables"], "group")
const users = node(["app", "public", "tables", "users"], "table")

function loaded(...entries: [string, MetaNode[]][]): Map<string, ChildState> {
  return new Map(entries.map(([key, nodes]) => [key, { status: "loaded", nodes }]))
}

describe("flattenTree", () => {
  it("shows only the connection row while collapsed", () => {
    const rows = flattenTree([conn], connected, new Set(), loaded([connectionKey("c1"), [dbNode]]), "")
    expect(rows.map((r) => r.label)).toEqual(["local"])
    expect(rows[0].expandable).toBe(true)
  })

  it("nests loaded children of expanded nodes with increasing depth", () => {
    const expanded = new Set([connectionKey("c1"), nodeKey("c1", ["app"])])
    const children = loaded(
      [connectionKey("c1"), [dbNode]],
      [nodeKey("c1", ["app"]), [schemaNode, otherSchema]],
    )
    const rows = flattenTree([conn], connected, expanded, children, "")
    expect(rows.map((r) => [r.label, r.depth])).toEqual([
      ["local", 0],
      ["app", 1],
      ["public", 2],
      ["sales", 2],
    ])
    expect(rows[2].parentKey).toBe(nodeKey("c1", ["app"]))
  })

  it("shows a loading or error placeholder under an expanded node", () => {
    const expanded = new Set([connectionKey("c1")])
    const loading = flattenTree(
      [conn],
      connected,
      expanded,
      new Map([[connectionKey("c1"), { status: "loading" }]]),
      "",
    )
    expect(loading.map((r) => r.kind)).toEqual(["connection", "loading"])
    const failed = flattenTree(
      [conn],
      connected,
      expanded,
      new Map([[connectionKey("c1"), { status: "error", message: "boom" }]]),
      "",
    )
    expect(failed[1]).toMatchObject({ kind: "error", label: "boom" })
  })

  it("filters loaded nodes while keeping ancestors of matches", () => {
    const expanded = new Set([
      connectionKey("c1"),
      nodeKey("c1", ["app"]),
      nodeKey("c1", ["app", "public"]),
      nodeKey("c1", ["app", "public", "tables"]),
    ])
    const children = loaded(
      [connectionKey("c1"), [dbNode]],
      [nodeKey("c1", ["app"]), [schemaNode, otherSchema]],
      [nodeKey("c1", ["app", "public"]), [tables]],
      [nodeKey("c1", ["app", "public", "tables"]), [users]],
    )
    const rows = flattenTree([conn], connected, expanded, children, "USE")
    expect(rows.map((r) => r.label)).toEqual(["local", "app", "public", "tables", "users"])
  })
})

describe("flattenTree for a closed connection", () => {
  it("hides cached children until the connection is open again", () => {
    const expanded = new Set([connectionKey("c1")])
    const rows = flattenTree([conn], new Set(), expanded, loaded([connectionKey("c1"), [dbNode]]), "")
    expect(rows.map((r) => r.label)).toEqual(["local"])
    expect(rows[0].expanded).toBe(false)
  })
})

describe("qualifiedName", () => {
  it("quotes identifiers only when needed", () => {
    expect(quoteIdentifier("users")).toBe("users")
    expect(quoteIdentifier("Monthly Summary")).toBe('"Monthly Summary"')
    expect(quoteIdentifier('Note "q"')).toBe('"Note ""q"""')
  })

  it("builds schema-qualified names for relations and columns", () => {
    expect(qualifiedName({ kind: "table", path: ["db", "Reporting", "tables", "Monthly Summary"] })).toBe(
      '"Reporting"."Monthly Summary"',
    )
    expect(
      qualifiedName({ kind: "column", path: ["db", "app", "tables", "users", "columns", "email"] }),
    ).toBe("app.users.email")
    expect(qualifiedName({ kind: "function", path: ["db", "app", "functions", "f(p bigint)"] })).toBe(
      "app.f(p bigint)",
    )
  })
})

describe("descendantKeys", () => {
  it("collects every loaded descendant for refresh", () => {
    const children = loaded([connectionKey("c1"), [dbNode]], [nodeKey("c1", ["app"]), [schemaNode]])
    expect(descendantKeys(children, "c1", connectionKey("c1"))).toEqual([
      nodeKey("c1", ["app"]),
      nodeKey("c1", ["app", "public"]),
    ])
  })
})

describe("ownedBy", () => {
  it("matches every key that belongs to one connection only", () => {
    expect(ownedBy("c1", connectionKey("c1"))).toBe(true)
    expect(ownedBy("c1", nodeKey("c1", ["app"]))).toBe(true)
    expect(ownedBy("c1", nodeKey("c10", ["app"]))).toBe(false)
    expect(ownedBy("c1", connectionKey("c10"))).toBe(false)
  })
})
