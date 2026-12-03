import { describe, expect, it } from "vitest"
import { splitStatements, statementAt } from "./statements"

const texts = (sql: string) => splitStatements(sql).map((r) => sql.slice(r.from, r.to))

describe("splitStatements", () => {
  it("splits on semicolons and trims whitespace", () => {
    expect(texts("select 1;\n  select 2 ;\n\n")).toEqual(["select 1", "select 2"])
  })

  it("ignores semicolons inside strings, identifiers and comments", () => {
    const sql = `select 'a;b', "c;d" -- e;f\nfrom t /* g; /* nested; */ h; */;select 2`
    expect(texts(sql)).toEqual([`select 'a;b', "c;d" -- e;f\nfrom t /* g; /* nested; */ h; */`, "select 2"])
  })

  it("handles doubled quotes and dollar-quoted bodies", () => {
    const fn = "create function f() returns int as $body$ begin; return 1; end $body$ language plpgsql"
    expect(texts(`select 'it''s;'; ${fn}; select $$x;y$$`)).toEqual(["select 'it''s;'", fn, "select $$x;y$$"])
  })

  it("honours backslash escapes only in E'' strings", () => {
    expect(texts("select E'a\\'b;c'; select 2")).toEqual(["select E'a\\'b;c'", "select 2"])
    expect(texts("select 'a\\'; select 2")).toEqual(["select 'a\\'", "select 2"])
    expect(texts("select name'x;y' from t; select 2")).toEqual(["select name'x;y' from t", "select 2"])
  })

  it("does not treat positional parameters as dollar quotes", () => {
    expect(texts("select $1; select 2")).toEqual(["select $1", "select 2"])
  })

  it("returns nothing for blank input and survives unterminated strings", () => {
    expect(splitStatements("  \n ")).toEqual([])
    expect(texts("select 'open; select 2")).toEqual(["select 'open; select 2"])
  })
})

describe("statementAt", () => {
  const sql = "select 1;\nselect 2;\n\nselect 3"

  it("picks the statement containing the cursor", () => {
    expect(sql.slice(...(Object.values(statementAt(sql, 12)!) as [number, number]))).toBe("select 2")
  })

  it("picks the previous statement when the cursor sits after a semicolon", () => {
    const range = statementAt(sql, sql.indexOf("\n\n") + 1)!
    expect(sql.slice(range.from, range.to)).toBe("select 2")
  })

  it("returns null for an empty document", () => {
    expect(statementAt("", 0)).toBeNull()
  })
})
