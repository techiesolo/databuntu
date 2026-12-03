import type { Cell } from "@/lib/bindings/Cell"
import type { ColumnValue } from "@/lib/bindings/ColumnValue"
import type { RowChange } from "@/lib/bindings/RowChange"
import type { TableMeta } from "@/lib/bindings/TableMeta"

export type Value = string | null

export type PendingUpdate = { key: ColumnValue[]; values: ReadonlyMap<string, Value> }
export type PendingInsert = { id: number; values: ReadonlyMap<string, Value> }

export type ChangeSet = {
  updates: ReadonlyMap<string, PendingUpdate>
  deletes: ReadonlyMap<string, ColumnValue[]>
  inserts: readonly PendingInsert[]
  nextInsertId: number
}

export const emptyChangeSet: ChangeSet = {
  updates: new Map(),
  deletes: new Map(),
  inserts: [],
  nextInsertId: 1,
}

export function cellValue(cell: Cell | undefined): Value | undefined {
  if (cell === null) return null
  if (typeof cell === "string") return cell
  return undefined
}

export function rowKey(meta: TableMeta, row: Cell[]): ColumnValue[] | null {
  if (!meta.key) return null
  const key: ColumnValue[] = []
  for (const name of meta.key) {
    const index = meta.columns.findIndex((c) => c.name === name)
    const value = cellValue(row[index])
    if (index < 0 || value === undefined || value === null) return null
    key.push({ column: name, value })
  }
  return key
}

export function keyString(key: ColumnValue[]): string {
  return JSON.stringify(key.map((k) => k.value))
}

export function editRow(
  set: ChangeSet,
  meta: TableMeta,
  row: Cell[],
  column: string,
  value: Value,
): ChangeSet {
  const key = rowKey(meta, row)
  if (!key) return set
  const id = keyString(key)
  if (set.deletes.has(id)) return set
  const original = cellValue(row[meta.columns.findIndex((c) => c.name === column)])
  const values = new Map(set.updates.get(id)?.values ?? [])
  if (original === value) values.delete(column)
  else values.set(column, value)
  const updates = new Map(set.updates)
  if (values.size === 0) updates.delete(id)
  else updates.set(id, { key, values })
  return { ...set, updates }
}

export function addInsert(set: ChangeSet): ChangeSet {
  return {
    ...set,
    inserts: [...set.inserts, { id: set.nextInsertId, values: new Map() }],
    nextInsertId: set.nextInsertId + 1,
  }
}

export function editInsert(set: ChangeSet, insertId: number, column: string, value: Value): ChangeSet {
  return {
    ...set,
    inserts: set.inserts.map((insert) =>
      insert.id === insertId ? { ...insert, values: new Map(insert.values).set(column, value) } : insert,
    ),
  }
}

export function removeInsert(set: ChangeSet, insertId: number): ChangeSet {
  return { ...set, inserts: set.inserts.filter((insert) => insert.id !== insertId) }
}

export function toggleDelete(set: ChangeSet, meta: TableMeta, row: Cell[]): ChangeSet {
  const key = rowKey(meta, row)
  if (!key) return set
  const id = keyString(key)
  const deletes = new Map(set.deletes)
  const updates = new Map(set.updates)
  if (deletes.has(id)) {
    deletes.delete(id)
  } else {
    deletes.set(id, key)
    updates.delete(id)
  }
  return { ...set, deletes, updates }
}

export function pendingCount(set: ChangeSet): number {
  return set.updates.size + set.deletes.size + set.inserts.length
}

export function toChanges(set: ChangeSet): RowChange[] {
  const entries = (values: ReadonlyMap<string, Value>): ColumnValue[] =>
    [...values].map(([column, value]) => ({ column, value }))
  return [
    ...[...set.deletes.values()].map((key): RowChange => ({ op: "delete", key })),
    ...[...set.updates.values()].map((u): RowChange => ({
      op: "update",
      key: u.key,
      set: entries(u.values),
    })),
    ...set.inserts.map((i): RowChange => ({ op: "insert", values: entries(i.values) })),
  ]
}

export type ChangeTarget = { kind: "row"; key: ColumnValue[] } | { kind: "insert"; id: number }

export function changeTargets(set: ChangeSet): ChangeTarget[] {
  return [
    ...[...set.deletes.values()].map((key): ChangeTarget => ({ kind: "row", key })),
    ...[...set.updates.values()].map((u): ChangeTarget => ({ kind: "row", key: u.key })),
    ...set.inserts.map((i): ChangeTarget => ({ kind: "insert", id: i.id })),
  ]
}

export function pendingValue(
  set: ChangeSet,
  meta: TableMeta,
  row: Cell[],
  column: string,
): Value | undefined {
  const key = rowKey(meta, row)
  if (!key) return undefined
  const update = set.updates.get(keyString(key))
  return update?.values.has(column) ? (update.values.get(column) ?? null) : undefined
}

export function isDeleted(set: ChangeSet, meta: TableMeta, row: Cell[]): boolean {
  const key = rowKey(meta, row)
  return key !== null && set.deletes.has(keyString(key))
}
