import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react"
import { toast } from "sonner"
import type { TableRef } from "@/lib/bindings/TableRef"
import type { TxStatus } from "@/lib/bindings/TxStatus"
import { api, errorMessage } from "@/lib/ipc"
import { useConnections } from "@/features/connections/connections-context"
import { ConsolesContext, type ConsoleTabInfo, type ConsolesState } from "./consoles-context"

const DRAFT_DELAY_MS = 500

function nextTitle(tabs: ConsoleTabInfo[]): string {
  const used = new Set(tabs.map((t) => t.title))
  for (let n = 1; ; n += 1) {
    const title = n === 1 ? "console" : `console ${n}`
    if (!used.has(title)) return title
  }
}

export function ConsolesProvider({ children }: { children: ReactNode }) {
  const { status } = useConnections()
  const [tabs, setTabs] = useState<ConsoleTabInfo[]>([])
  const [activeId, setActiveId] = useState<string | null>(null)
  const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>())

  useEffect(() => {
    let active = true
    const restore = async () => {
      try {
        const drafts = await api.listDrafts()
        if (!active || drafts.length === 0) return
        setTabs(
          drafts.map((d) => ({
            id: d.tab_id,
            kind: "console" as const,
            table: null,
            dirty: false,
            connectionId: d.connection_id,
            database: d.database,
            title: d.title,
            sql: d.sql,
            running: false,
            txStatus: null,
          })),
        )
        setActiveId(drafts[drafts.length - 1].tab_id)
      } catch (error) {
        if (active) toast.error(`Could not restore consoles: ${errorMessage(error)}`)
      }
    }
    void restore()
    const pending = timers.current
    return () => {
      active = false
      pending.forEach(clearTimeout)
    }
  }, [])

  const persist = useCallback((tab: ConsoleTabInfo) => {
    const existing = timers.current.get(tab.id)
    if (existing) clearTimeout(existing)
    timers.current.set(
      tab.id,
      setTimeout(() => {
        timers.current.delete(tab.id)
        api
          .saveDraft({
            tab_id: tab.id,
            connection_id: tab.connectionId,
            database: tab.database,
            title: tab.title,
            sql: tab.sql,
            updated_at_ms: Date.now(),
          })
          .catch((error: unknown) => toast.error(`Could not save console draft: ${errorMessage(error)}`))
      }, DRAFT_DELAY_MS),
    )
  }, [])

  const open = useCallback(
    (connectionId: string, database: string, sql = "") => {
      const id = crypto.randomUUID()
      setTabs((current) => {
        const tab: ConsoleTabInfo = {
          id,
          kind: "console",
          table: null,
          dirty: false,
          connectionId,
          database,
          title: nextTitle(current),
          sql,
          running: false,
          txStatus: null,
        }
        persist(tab)
        return [...current, tab]
      })
      setActiveId(id)
      return id
    },
    [persist],
  )

  const openTable = useCallback((connectionId: string, database: string, table: TableRef) => {
    const id: string = crypto.randomUUID()
    let target = id
    setTabs((current) => {
      const existing = current.find(
        (t) =>
          t.kind === "table" &&
          t.connectionId === connectionId &&
          t.database === database &&
          t.table?.schema === table.schema &&
          t.table?.table === table.table,
      )
      if (existing) {
        target = existing.id
        return current
      }
      return [
        ...current,
        {
          id,
          kind: "table",
          table,
          dirty: false,
          connectionId,
          database,
          title: `${table.schema}.${table.table}`,
          sql: "",
          running: false,
          txStatus: null,
        },
      ]
    })
    setActiveId(() => target)
    return target
  }, [])

  const setDirty = useCallback((id: string, dirty: boolean) => {
    setTabs((current) =>
      current.map((tab) => (tab.id === id && tab.dirty !== dirty ? { ...tab, dirty } : tab)),
    )
  }, [])

  const close = useCallback(
    async (id: string) => {
      const tab = tabs.find((t) => t.id === id)
      if (!tab) return
      const connected = status[tab.connectionId]?.state === "connected"
      const openTransaction = connected && (tab.txStatus === "in_transaction" || tab.txStatus === "failed")
      if (
        openTransaction &&
        !window.confirm(`"${tab.title}" has an open transaction. Close it and roll back?`)
      ) {
        return
      }
      if (tab.dirty && !window.confirm(`"${tab.title}" has unsaved changes. Discard them?`)) {
        return
      }
      const timer = timers.current.get(id)
      if (timer) clearTimeout(timer)
      timers.current.delete(id)
      try {
        await api.closeConsole(id)
      } catch (error) {
        toast.error(`Could not close the tab cleanly: ${errorMessage(error)}`)
      }
      setTabs((current) => {
        const index = current.findIndex((t) => t.id === id)
        const remaining = current.filter((t) => t.id !== id)
        setActiveId((active) =>
          active === id ? (remaining[Math.min(index, remaining.length - 1)]?.id ?? null) : active,
        )
        return remaining
      })
    },
    [tabs, status],
  )

  const updateSql = useCallback(
    (id: string, sql: string) => {
      setTabs((current) =>
        current.map((tab) => {
          if (tab.id !== id || tab.sql === sql) return tab
          const updated = { ...tab, sql }
          persist(updated)
          return updated
        }),
      )
    },
    [persist],
  )

  const setRunState = useCallback((id: string, running: boolean, txStatus?: TxStatus | null) => {
    setTabs((current) =>
      current.map((tab) =>
        tab.id === id ? { ...tab, running, txStatus: txStatus === undefined ? tab.txStatus : txStatus } : tab,
      ),
    )
  }, [])

  const visibleTabs = useMemo(
    () =>
      tabs.map((tab) =>
        status[tab.connectionId]?.state === "connected" ? tab : { ...tab, running: false, txStatus: null },
      ),
    [tabs, status],
  )

  const value = useMemo<ConsolesState>(
    () => ({
      tabs: visibleTabs,
      activeId,
      open,
      openTable,
      setDirty,
      close,
      activate: setActiveId,
      updateSql,
      setRunState,
    }),
    [visibleTabs, activeId, open, openTable, setDirty, close, updateSql, setRunState],
  )

  return <ConsolesContext.Provider value={value}>{children}</ConsolesContext.Provider>
}
