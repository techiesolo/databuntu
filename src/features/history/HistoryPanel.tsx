import { useCallback, useEffect, useState } from "react"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import type { HistoryEntry } from "@/lib/bindings/HistoryEntry"
import { api, errorMessage } from "@/lib/ipc"
import { useConnections } from "@/features/connections/connections-context"
import { useConsoles } from "@/features/console/consoles-context"

const PAGE = 200

export function HistoryPanel() {
  const { connections } = useConnections()
  const { open, tabs } = useConsoles()
  const [filter, setFilter] = useState("")
  const [entries, setEntries] = useState<HistoryEntry[]>([])
  const runningCount = tabs.filter((t) => t.running).length

  const load = useCallback(async (text: string) => {
    try {
      setEntries(await api.history(text, PAGE))
    } catch (error) {
      toast.error(`Could not load history: ${errorMessage(error)}`)
    }
  }, [])

  useEffect(() => {
    const timer = setTimeout(() => void load(filter), 200)
    return () => clearTimeout(timer)
  }, [filter, load, runningCount])

  const clear = async () => {
    if (!window.confirm("Delete the whole query history?")) return
    try {
      await api.clearHistory()
      setEntries([])
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex gap-1 border-b p-1">
        <Input
          aria-label="Search history"
          placeholder="Search history…"
          className="h-7"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
        <Button size="sm" variant="ghost" onClick={() => void clear()}>
          Clear
        </Button>
      </div>
      <ul className="min-h-0 flex-1 overflow-auto" aria-label="Query history">
        {entries.length === 0 && <li className="p-3 text-muted-foreground">No queries yet.</li>}
        {entries.map((entry) => {
          const connection = connections.find((c) => c.id === entry.connection_id)
          return (
            <li
              key={entry.id}
              title="Double-click to open in a new console"
              onDoubleClick={() => open(entry.connection_id, entry.database, entry.sql)}
              className="cursor-default border-b px-2 py-1 hover:bg-muted"
            >
              <div className="truncate font-mono text-xs">{entry.sql.split("\n")[0]}</div>
              <div className="flex gap-2 text-[11px] text-muted-foreground">
                <span className={entry.status === "error" ? "text-destructive" : undefined}>
                  {entry.status}
                </span>
                <span>{entry.duration_ms} ms</span>
                {entry.rows !== null && <span>{entry.rows} rows</span>}
                <span className="truncate">{connection?.name ?? "deleted connection"}</span>
                <span className="ml-auto">{new Date(entry.executed_at_ms).toLocaleTimeString()}</span>
              </div>
            </li>
          )
        })}
      </ul>
    </div>
  )
}
