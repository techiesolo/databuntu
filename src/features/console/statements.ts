export type Range = { from: number; to: number }

function skipQuoted(sql: string, start: number, quote: string): number {
  const escapes = quote === "'" && /[eE]/.test(sql[start - 1] ?? "") && !/\w/.test(sql[start - 2] ?? "")
  let i = start + 1
  while (i < sql.length) {
    if (escapes && sql[i] === "\\") {
      i += 2
      continue
    }
    if (sql[i] === quote) {
      if (sql[i + 1] === quote) {
        i += 2
        continue
      }
      return i + 1
    }
    i += 1
  }
  return sql.length
}

function dollarTag(sql: string, start: number): string | null {
  const match = /^\$([A-Za-z_][A-Za-z0-9_]*)?\$/.exec(sql.slice(start))
  return match ? match[0] : null
}

export function splitStatements(sql: string): Range[] {
  const ranges: Range[] = []
  let from = 0
  let i = 0
  while (i < sql.length) {
    const ch = sql[i]
    const next = sql[i + 1]
    if (ch === "'" || ch === '"') {
      i = skipQuoted(sql, i, ch)
    } else if (ch === "-" && next === "-") {
      const end = sql.indexOf("\n", i)
      i = end === -1 ? sql.length : end + 1
    } else if (ch === "/" && next === "*") {
      let depth = 1
      i += 2
      while (i < sql.length && depth > 0) {
        if (sql[i] === "/" && sql[i + 1] === "*") {
          depth += 1
          i += 2
        } else if (sql[i] === "*" && sql[i + 1] === "/") {
          depth -= 1
          i += 2
        } else {
          i += 1
        }
      }
    } else if (ch === "$" && dollarTag(sql, i)) {
      const tag = dollarTag(sql, i) as string
      const end = sql.indexOf(tag, i + tag.length)
      i = end === -1 ? sql.length : end + tag.length
    } else if (ch === ";") {
      ranges.push({ from, to: i })
      i += 1
      from = i
    } else {
      i += 1
    }
  }
  ranges.push({ from, to: sql.length })
  return ranges.map((range) => trimRange(sql, range)).filter((range): range is Range => range !== null)
}

function trimRange(sql: string, range: Range): Range | null {
  let { from, to } = range
  while (from < to && /\s/.test(sql[from])) from += 1
  while (to > from && /\s/.test(sql[to - 1])) to -= 1
  return from < to ? { from, to } : null
}

export function statementAt(sql: string, cursor: number): Range | null {
  const ranges = splitStatements(sql)
  if (ranges.length === 0) return null
  const containing = ranges.find((r) => cursor >= r.from && cursor <= r.to)
  if (containing) return containing
  const before = ranges.filter((r) => r.to <= cursor)
  return before.length > 0 ? before[before.length - 1] : ranges[0]
}
