import type { Cell } from "@/lib/bindings/Cell"
import type { ColumnMeta } from "@/lib/bindings/ColumnMeta"
import type { QueryEvent } from "@/lib/bindings/QueryEvent"
import type { SqlErrorInfo } from "@/lib/bindings/SqlErrorInfo"
import type { StatementDone } from "@/lib/bindings/StatementDone"

export class ResultSet {
  readonly columns: ColumnMeta[] | null
  done: StatementDone | null = null
  error: SqlErrorInfo | null = null
  private readonly chunks: Cell[][][] = []
  private readonly starts: number[] = []
  private count = 0

  constructor(columns: ColumnMeta[] | null) {
    this.columns = columns
  }

  get rowCount(): number {
    return this.count
  }

  get open(): boolean {
    return this.done === null && this.error === null
  }

  append(rows: Cell[][]): void {
    if (rows.length === 0) return
    this.starts.push(this.count)
    this.chunks.push(rows)
    this.count += rows.length
  }

  row(index: number): Cell[] | undefined {
    if (index < 0 || index >= this.count) return undefined
    let lo = 0
    let hi = this.starts.length - 1
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1
      if (this.starts[mid] <= index) lo = mid
      else hi = mid - 1
    }
    return this.chunks[lo][index - this.starts[lo]]
  }
}

export class QueryResults {
  readonly sets: ResultSet[] = []

  private current(): ResultSet | undefined {
    const last = this.sets[this.sets.length - 1]
    return last?.open ? last : undefined
  }

  apply(event: QueryEvent): void {
    switch (event.type) {
      case "columns":
        this.sets.push(new ResultSet(event.columns))
        break
      case "rows":
        this.current()?.append(event.batch.rows)
        break
      case "done": {
        const target = this.current() ?? this.push(new ResultSet(null))
        target.done = event.done
        break
      }
      case "error": {
        const target = this.current() ?? this.push(new ResultSet(null))
        target.error = event.error
        break
      }
    }
  }

  private push(set: ResultSet): ResultSet {
    this.sets.push(set)
    return set
  }

  get firstError(): SqlErrorInfo | null {
    return this.sets.find((s) => s.error !== null)?.error ?? null
  }
}

export function cellText(cell: Cell | undefined): string {
  if (cell === null || cell === undefined) return ""
  if (typeof cell === "string") return cell
  return `${cell.prefix}… (${cell.total_len.toLocaleString()} bytes)`
}
