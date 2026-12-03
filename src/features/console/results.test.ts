import { describe, expect, it } from "vitest"
import type { QueryEvent } from "@/lib/bindings/QueryEvent"
import { cellText, QueryResults } from "./results"

const done = (rows: number, limited = false): QueryEvent => ({
  type: "done",
  done: { returns_rows: true, rows, limited, elapsed_ms: 1 },
})

describe("QueryResults", () => {
  it("groups rows per statement and reads rows across chunks", () => {
    const results = new QueryResults()
    results.apply({ type: "columns", columns: [{ name: "n", type_name: null }] })
    results.apply({ type: "rows", batch: { rows: [["1"], ["2"]] } })
    results.apply({ type: "rows", batch: { rows: [["3"]] } })
    results.apply(done(3))
    results.apply({ type: "done", done: { returns_rows: false, rows: 5, limited: false, elapsed_ms: 2 } })

    expect(results.sets).toHaveLength(2)
    const [select, update] = results.sets
    expect(select.rowCount).toBe(3)
    expect([0, 1, 2].map((i) => select.row(i)?.[0])).toEqual(["1", "2", "3"])
    expect(select.row(3)).toBeUndefined()
    expect(update.columns).toBeNull()
    expect(update.done?.rows).toBe(5)
  })

  it("attaches an error to the open statement or records it on its own", () => {
    const results = new QueryResults()
    results.apply({ type: "columns", columns: [{ name: "x", type_name: null }] })
    results.apply({
      type: "error",
      error: { code: "22012", message: "division by zero", detail: null, hint: null, position: null },
    })
    results.apply({
      type: "error",
      error: { code: "42601", message: "syntax", detail: null, hint: null, position: 3 },
    })
    expect(results.sets.map((s) => s.error?.code)).toEqual(["22012", "42601"])
    expect(results.firstError?.code).toBe("22012")
  })

  it("ignores rows that arrive without an open result set", () => {
    const results = new QueryResults()
    results.apply({ type: "rows", batch: { rows: [["orphan"]] } })
    expect(results.sets).toHaveLength(0)
  })
})

describe("cellText", () => {
  it("renders null, text and truncated values", () => {
    expect(cellText(null)).toBe("")
    expect(cellText("NULL")).toBe("NULL")
    expect(cellText({ prefix: "abc", total_len: 70000 })).toBe("abc… (70,000 bytes)")
  })
})
