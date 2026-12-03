import { useCallback, useRef, useState } from "react"
import type { ConsoleMessage } from "@/lib/bindings/ConsoleMessage"
import type { HistoryStatus } from "@/lib/bindings/HistoryStatus"
import type { TxStatus } from "@/lib/bindings/TxStatus"
import { api, errorMessage, type RunQuery } from "@/lib/ipc"
import { QueryResults } from "./results"

const UI_REFRESH_MS = 150

export type RunSummary = { status: HistoryStatus; elapsedMs: number; txStatus: TxStatus | null }

export type RunnerState = {
  running: boolean
  results: QueryResults
  version: number
  summary: RunSummary | null
  failure: string | null
}

export function useQueryRunner(onFinished: (summary: RunSummary | null) => void) {
  const [state, setState] = useState<RunnerState>(() => ({
    running: false,
    results: new QueryResults(),
    version: 0,
    summary: null,
    failure: null,
  }))
  const pending = useRef<ReturnType<typeof setTimeout> | null>(null)
  const lastRefresh = useRef(0)

  const bump = useCallback(() => {
    if (pending.current !== null) return
    const refresh = () => {
      pending.current = null
      lastRefresh.current = performance.now()
      setState((current) => ({ ...current, version: current.version + 1 }))
    }
    const wait = UI_REFRESH_MS - (performance.now() - lastRefresh.current)
    if (wait <= 0) refresh()
    else pending.current = setTimeout(refresh, wait)
  }, [])

  const run = useCallback(
    async (request: RunQuery) => {
      const results = new QueryResults()
      setState({ running: true, results, version: 0, summary: null, failure: null })
      let currentId: string | null = null
      const buffered: ConsoleMessage[] = []
      const handle = (message: ConsoleMessage) => {
        if (currentId === null) {
          buffered.push(message)
          return
        }
        if (message.query_id !== currentId) return
        const payload = message.payload
        if (payload.kind === "event") {
          results.apply(payload.event)
          bump()
          return
        }
        const summary =
          payload.kind === "finished"
            ? { status: payload.status, elapsedMs: payload.elapsed_ms, txStatus: payload.tx_status }
            : null
        const failure = payload.kind === "failed" ? payload.error.message : null
        setState((current) =>
          current.results === results
            ? { ...current, running: false, summary, failure, version: current.version + 1 }
            : current,
        )
        onFinished(summary)
      }
      try {
        currentId = await api.runQuery(request, handle)
        buffered.splice(0).forEach(handle)
      } catch (error) {
        setState((current) =>
          current.results === results
            ? { ...current, running: false, failure: errorMessage(error) }
            : current,
        )
        onFinished(null)
      }
    },
    [bump, onFinished],
  )

  return { state, run }
}
