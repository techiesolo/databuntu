import { useState } from "react"
import { ResultGrid } from "@/components/result-grid/ResultGrid"
import { cn } from "cn"
import type { RunnerState } from "./useQueryRunner"
import type { ResultSet } from "./results"

function summary(set: ResultSet): string {
  if (set.error) return `Error ${set.error.code}: ${set.error.message}`
  if (!set.done) return `${set.rowCount.toLocaleString()} rows…`
  const rows = set.done.rows.toLocaleString()
  const verb = set.columns ? `${rows} row${set.done.rows === 1 ? "" : "s"}` : `${rows} affected`
  return `${verb} in ${set.done.elapsed_ms} ms`
}

export function ResultsPanel({ state }: { state: RunnerState }) {
  const { results, version, running, summary: runSummary, failure } = state
  const [selected, setSelected] = useState(0)
  const grids = results.sets.filter((s) => s.columns !== null)
  const active = grids[Math.min(selected, grids.length - 1)]

  if (results.sets.length === 0 && !running && !failure && !runSummary) {
    return (
      <div className="flex h-full items-center justify-center text-muted-foreground">
        Run a statement with Ctrl+Enter, the whole script with Ctrl+Shift+Enter.
      </div>
    )
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-1 border-b px-1 text-xs" role="tablist">
        {grids.map((set, index) => (
          <button
            key={index}
            role="tab"
            aria-selected={set === active}
            className={cn(
              "rounded-sm px-2 py-0.5",
              set === active ? "bg-accent text-accent-foreground" : "text-muted-foreground hover:bg-muted",
            )}
            onClick={() => setSelected(index)}
          >
            Result {index + 1}
          </button>
        ))}
        <span className="ml-auto truncate px-2 text-muted-foreground" data-testid="run-status">
          {running && "Running…"}
          {!running && runSummary && `${runSummary.status} · ${runSummary.elapsedMs} ms`}
          {!running && runSummary?.txStatus === "in_transaction" && " · in transaction"}
          {!running && runSummary?.txStatus === "failed" && " · transaction failed"}
        </span>
      </div>
      {failure && <div className="border-b bg-destructive/10 px-2 py-1 text-destructive">{failure}</div>}
      <div className="border-b px-2 py-0.5 text-xs text-muted-foreground" data-testid="statement-log">
        {results.sets.map((set, index) => (
          <div key={index} className={set.error ? "text-destructive" : undefined}>
            {summary(set)}
          </div>
        ))}
      </div>
      {active?.done?.limited && (
        <div className="border-b bg-amber-500/10 px-2 py-0.5 text-xs" role="status">
          Showing the first {active.rowCount.toLocaleString()} rows — the result was limited.
        </div>
      )}
      <div className="min-h-0 flex-1">
        {active?.columns && (
          <ResultGrid
            key={grids.indexOf(active)}
            columns={active.columns}
            rowCount={active.rowCount}
            getRow={(index) => active.row(index)}
            version={version}
          />
        )}
      </div>
    </div>
  )
}
