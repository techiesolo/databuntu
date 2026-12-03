import { describe, expect, it } from "vitest"
import type { TableMeta } from "@/lib/bindings/TableMeta"
import {
  addInsert,
  editInsert,
  editRow,
  emptyChangeSet,
  pendingCount,
  removeInsert,
  rowKey,
  toChanges,
  toggleDelete,
} from "./change-set"

const meta: TableMeta = {
  kind: "table",
  key: ["id"],
  columns: [
    { name: "id", type_name: "bigint", nullable: false, has_default: true, generated: true },
    { name: "name", type_name: "text", nullable: true, has_default: false, generated: false },
    { name: "note", type_name: "text", nullable: true, has_default: false, generated: false },
  ],
}

const row1 = ["1", "alice", null]
const row2 = ["2", "bob", "x"]

describe("change set", () => {
  it("records an edit and drops it again when the original value is restored", () => {
    const edited = editRow(emptyChangeSet, meta, row1, "name", "alicia")
    expect(pendingCount(edited)).toBe(1)
    expect(toChanges(edited)).toEqual([
      { op: "update", key: [{ column: "id", value: "1" }], set: [{ column: "name", value: "alicia" }] },
    ])
    const restored = editRow(edited, meta, row1, "name", "alice")
    expect(pendingCount(restored)).toBe(0)
  })

  it("distinguishes NULL from an empty string", () => {
    const toNull = editRow(emptyChangeSet, meta, row2, "note", null)
    expect(toChanges(toNull)[0]).toMatchObject({ set: [{ column: "note", value: null }] })
    expect(pendingCount(editRow(emptyChangeSet, meta, row1, "note", null))).toBe(0)
    expect(pendingCount(editRow(emptyChangeSet, meta, row1, "note", ""))).toBe(1)
  })

  it("deleting a row discards its pending edits and toggling restores it", () => {
    const edited = editRow(emptyChangeSet, meta, row1, "name", "x")
    const deleted = toggleDelete(edited, meta, row1)
    expect(toChanges(deleted)).toEqual([{ op: "delete", key: [{ column: "id", value: "1" }] }])
    expect(pendingCount(toggleDelete(deleted, meta, row1))).toBe(0)
  })

  it("ignores edits to a row that is marked for deletion", () => {
    const deleted = toggleDelete(emptyChangeSet, meta, row1)
    expect(editRow(deleted, meta, row1, "name", "x")).toBe(deleted)
  })

  it("tracks new rows independently and orders changes delete, update, insert", () => {
    let set = addInsert(addInsert(emptyChangeSet))
    const [first, second] = set.inserts
    set = editInsert(set, first.id, "name", "new")
    set = removeInsert(set, second.id)
    set = editRow(set, meta, row2, "name", "robert")
    set = toggleDelete(set, meta, row1)
    expect(toChanges(set).map((c) => c.op)).toEqual(["delete", "update", "insert"])
    expect(toChanges(set)[2]).toEqual({ op: "insert", values: [{ column: "name", value: "new" }] })
  })

  it("cannot identify rows whose key is missing or truncated", () => {
    expect(rowKey(meta, [null, "x", null])).toBeNull()
    expect(rowKey(meta, [{ prefix: "1", total_len: 70000 }, "x", null])).toBeNull()
    expect(rowKey({ ...meta, key: null }, row1)).toBeNull()
    expect(editRow(emptyChangeSet, { ...meta, key: null }, row1, "name", "x")).toBe(emptyChangeSet)
  })
})
