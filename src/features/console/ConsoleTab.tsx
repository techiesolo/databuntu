import type { SQLNamespace } from "@codemirror/lang-sql"
import type { EditorView } from "@codemirror/view"
import { useCallback, useEffect, useState } from "react"
import { useDefaultLayout } from "react-resizable-panels"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable"
import { api, errorMessage, needsPassword } from "@/lib/ipc"
import { useConnections } from "@/features/connections/connections-context"
import { changesSchema, snapshotToNamespace } from "./completion"
import { useConsoles, type ConsoleTabInfo } from "./consoles-context"
import { ResultsPanel } from "./ResultsPanel"
import { SqlEditor, type EditorDiagnostic, type RunMode } from "./SqlEditor"
import { statementAt, type Range } from "./statements"
import { useQueryRunner, type RunSummary } from "./useQueryRunner"

function rangeToRun(view: EditorView, mode: RunMode): Range | null {
  const doc = view.state.doc.toString()
  const selection = view.state.selection.main
  if (!selection.empty) return { from: selection.from, to: selection.to }
  if (mode === "script") return doc.trim() === "" ? null : { from: 0, to: doc.length }
  return statementAt(doc, selection.head)
}

export function ConsoleTab({ tab }: { tab: ConsoleTabInfo }) {
  const { connections, status, connect, schemaEpoch } = useConnections()
  const epoch = schemaEpoch[tab.connectionId] ?? 0
  const { updateSql, setRunState } = useConsoles()
  const [schema, setSchema] = useState<SQLNamespace>({})
  const [schemaVersion, setSchemaVersion] = useState(0)
  const [diagnostic, setDiagnostic] = useState<EditorDiagnostic | null>(null)
  const [lastRange, setLastRange] = useState<{ range: Range; sql: string } | null>(null)
  const layout = useDefaultLayout({ id: "databuntu-console-layout", panelIds: ["editor", "results"] })
  const connection = connections.find((c) => c.id === tab.connectionId)
  const connected = status[tab.connectionId]?.state === "connected"

  useEffect(() => {
    if (!connected) return
    let active = true
    api
      .completion(tab.connectionId, tab.database)
      .then((snapshot) => active && setSchema(snapshotToNamespace(snapshot)))
      .catch((error: unknown) => active && toast.error(`Autocomplete unavailable: ${errorMessage(error)}`))
    return () => {
      active = false
    }
  }, [connected, tab.connectionId, tab.database, schemaVersion, epoch])

  const onFinished = useCallback(
    (summary: RunSummary | null) => {
      setRunState(tab.id, false, summary?.txStatus ?? null)
    },
    [setRunState, tab.id],
  )
  const { state, run } = useQueryRunner(onFinished)

  useEffect(() => {
    const error = state.results.firstError
    if (state.running || !lastRange || !error?.position) return
    const from = lastRange.range.from + error.position - 1
    const frame = requestAnimationFrame(() =>
      setDiagnostic({ from, to: from + 1, message: `${error.code}: ${error.message}` }),
    )
    return () => cancelAnimationFrame(frame)
  }, [state.running, state.version, state.results, lastRange])

  useEffect(() => {
    if (state.running || !lastRange || state.summary?.status !== "ok" || !changesSchema(lastRange.sql)) return
    const frame = requestAnimationFrame(() => setSchemaVersion((v) => v + 1))
    return () => cancelAnimationFrame(frame)
  }, [state.running, state.summary, lastRange])

  const ensureConnected = useCallback(async () => {
    if (connected) return true
    try {
      await connect(tab.connectionId)
      return true
    } catch (error) {
      toast.error(
        needsPassword(error)
          ? `Connect to "${connection?.name ?? "the connection"}" in the explorer first.`
          : errorMessage(error),
      )
      return false
    }
  }, [connected, connect, connection?.name, tab.connectionId])

  const execute = useCallback(
    async (mode: RunMode, view: EditorView) => {
      if (state.running) return
      const range = rangeToRun(view, mode)
      if (!range) return
      const sql = view.state.doc.sliceString(range.from, range.to)
      if (!(await ensureConnected())) return
      setDiagnostic(null)
      setLastRange({ range, sql })
      setRunState(tab.id, true)
      await run({ tabId: tab.id, connectionId: tab.connectionId, database: tab.database, sql, maxRows: null })
    },
    [ensureConnected, run, setRunState, state.running, tab.connectionId, tab.database, tab.id],
  )

  const cancel = useCallback(() => {
    if (!state.running) return
    api.cancelQuery(tab.id).catch((error: unknown) => toast.error(errorMessage(error)))
  }, [state.running, tab.id])

  const [editorView, setEditorView] = useState<EditorView | null>(null)

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-1.5 border-b px-2 py-1.5 text-xs">
        <Button
          size="sm"
          disabled={state.running || !editorView}
          onClick={() => editorView && void execute("statement", editorView)}
        >
          Run
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={state.running || !editorView}
          onClick={() => editorView && void execute("script", editorView)}
        >
          Run script
        </Button>
        <Button size="sm" variant="outline" disabled={!state.running} onClick={cancel}>
          Stop
        </Button>
        <span className="ml-2 truncate text-muted-foreground">
          {connection?.name ?? "unknown connection"} · {tab.database}
          {!connected && " · not connected"}
        </span>
        {tab.txStatus === "in_transaction" && (
          <span className="ml-auto rounded bg-amber-500/15 px-1.5 text-amber-700 dark:text-amber-300">
            In transaction
          </span>
        )}
        {tab.txStatus === "failed" && (
          <span className="ml-auto rounded bg-destructive/15 px-1.5 text-destructive">
            Transaction failed
          </span>
        )}
      </div>
      <ResizablePanelGroup
        orientation="vertical"
        className="min-h-0 flex-1"
        defaultLayout={layout.defaultLayout}
        onLayoutChanged={layout.onLayoutChanged}
      >
        <ResizablePanel id="editor" defaultSize="45" minSize="15">
          <SqlEditor
            value={tab.sql}
            onChange={(sql) => updateSql(tab.id, sql)}
            schema={schema}
            diagnostic={diagnostic}
            onRun={(mode, view) => void execute(mode, view)}
            onCancel={cancel}
            onReady={setEditorView}
          />
        </ResizablePanel>
        <ResizableHandle />
        <ResizablePanel id="results" minSize="15">
          <ResultsPanel state={state} />
        </ResizablePanel>
      </ResizablePanelGroup>
    </div>
  )
}
