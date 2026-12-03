import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import type { MetaKind } from "@/lib/bindings/MetaKind"
import type { MetaNode } from "@/lib/bindings/MetaNode"

export type ChildState =
  { status: "loading" } | { status: "loaded"; nodes: MetaNode[] } | { status: "error"; message: string }

export type RowKind = MetaKind | "connection" | "loading" | "error"

export type Row = {
  key: string
  parentKey: string | null
  connectionId: string
  path: string[]
  label: string
  kind: RowKind
  detail: string | null
  depth: number
  expandable: boolean
  expanded: boolean
}

export function connectionKey(connectionId: string): string {
  return `c:${connectionId}`
}

export function nodeKey(connectionId: string, path: string[]): string {
  return `n:${connectionId}:${JSON.stringify(path)}`
}

export function keyFor(connectionId: string, path: string[]): string {
  return path.length === 0 ? connectionKey(connectionId) : nodeKey(connectionId, path)
}

type Built = { rows: Row[]; matched: boolean }

function matches(label: string, filter: string): boolean {
  return filter === "" || label.toLowerCase().includes(filter)
}

export function flattenTree(
  connections: ConnectionConfig[],
  connected: ReadonlySet<string>,
  expanded: ReadonlySet<string>,
  children: ReadonlyMap<string, ChildState>,
  rawFilter: string,
): Row[] {
  const filter = rawFilter.trim().toLowerCase()

  const buildChildren = (connectionId: string, parent: Row): Built => {
    const state = children.get(parent.key)
    if (!state || !parent.expanded) return { rows: [], matched: false }
    if (state.status !== "loaded") {
      const placeholder: Row = {
        key: `${parent.key}#${state.status}`,
        parentKey: parent.key,
        connectionId,
        path: parent.path,
        label: state.status === "loading" ? "Loading…" : state.message,
        kind: state.status,
        detail: null,
        depth: parent.depth + 1,
        expandable: false,
        expanded: false,
      }
      return { rows: filter === "" ? [placeholder] : [], matched: false }
    }
    const rows: Row[] = []
    let anyMatched = false
    for (const node of state.nodes) {
      const built = buildNode(connectionId, node, parent)
      if (filter === "" || built.matched) rows.push(...built.rows)
      anyMatched ||= built.matched
    }
    return { rows, matched: anyMatched }
  }

  const buildNode = (connectionId: string, node: MetaNode, parent: Row): Built => {
    const key = nodeKey(connectionId, node.path)
    const row: Row = {
      key,
      parentKey: parent.key,
      connectionId,
      path: node.path,
      label: node.name,
      kind: node.kind,
      detail: node.detail,
      depth: parent.depth + 1,
      expandable: node.has_children,
      expanded: expanded.has(key),
    }
    const descendants = buildChildren(connectionId, row)
    const selfMatch = matches(node.name, filter)
    return { rows: [row, ...descendants.rows], matched: selfMatch || descendants.matched }
  }

  const rows: Row[] = []
  for (const connection of connections) {
    const key = connectionKey(connection.id)
    const root: Row = {
      key,
      parentKey: null,
      connectionId: connection.id,
      path: [],
      label: connection.name,
      kind: "connection",
      detail: `${connection.host}:${connection.port}/${connection.database}`,
      depth: 0,
      expandable: true,
      expanded: connected.has(connection.id) && expanded.has(key),
    }
    const descendants = buildChildren(connection.id, root)
    rows.push(root, ...descendants.rows)
  }
  return rows
}

export function quoteIdentifier(name: string): string {
  return /^[a-z_][a-z0-9_$]*$/.test(name) ? name : `"${name.replace(/"/g, '""')}"`
}

export function qualifiedName(row: Pick<Row, "path" | "kind">): string {
  const [database, schema, , relation, , column] = row.path
  switch (row.kind) {
    case "database":
      return quoteIdentifier(database)
    case "schema":
      return quoteIdentifier(schema)
    case "column":
      return [schema, relation, column].map(quoteIdentifier).join(".")
    case "table":
    case "view":
    case "materialized_view":
    case "sequence":
    case "function":
      return `${quoteIdentifier(schema)}.${row.kind === "function" ? relation : quoteIdentifier(relation)}`
    default:
      return row.path.length > 0 ? row.path[row.path.length - 1] : ""
  }
}

export function descendantKeys(
  children: ReadonlyMap<string, ChildState>,
  connectionId: string,
  rootKey: string,
): string[] {
  const keys: string[] = []
  const visit = (key: string) => {
    const state = children.get(key)
    if (state?.status !== "loaded") return
    for (const node of state.nodes) {
      const childKey = nodeKey(connectionId, node.path)
      keys.push(childKey)
      visit(childKey)
    }
  }
  visit(rootKey)
  return keys
}

export function ownedBy(connectionId: string, key: string): boolean {
  return (
    key === connectionKey(connectionId) ||
    key.startsWith(`${connectionKey(connectionId)}#`) ||
    key.startsWith(`n:${connectionId}:`)
  )
}
