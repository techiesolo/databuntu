import { createContext, useCallback, useContext } from "react"
import { useConnections } from "@/features/connections/connections-context"
import type { TableRef } from "@/lib/bindings/TableRef"
import type { TxStatus } from "@/lib/bindings/TxStatus"

export type ConsoleTabInfo = {
  id: string
  kind: "console" | "table"
  table: TableRef | null
  dirty: boolean
  connectionId: string
  database: string
  title: string
  sql: string
  running: boolean
  txStatus: TxStatus | null
}

export type ConsolesState = {
  tabs: ConsoleTabInfo[]
  activeId: string | null
  open: (connectionId: string, database: string, sql?: string) => string
  openTable: (connectionId: string, database: string, table: TableRef) => string
  setDirty: (id: string, dirty: boolean) => void
  close: (id: string) => Promise<void>
  activate: (id: string) => void
  updateSql: (id: string, sql: string) => void
  setRunState: (id: string, running: boolean, txStatus?: TxStatus | null) => void
}

export const ConsolesContext = createContext<ConsolesState | null>(null)

export function useOptionalConsoles(): ConsolesState | null {
  return useContext(ConsolesContext)
}

export function openTransactionTabs(consoles: ConsolesState | null, connectionId: string): ConsoleTabInfo[] {
  return (consoles?.tabs ?? []).filter(
    (tab) =>
      tab.connectionId === connectionId && (tab.txStatus === "in_transaction" || tab.txStatus === "failed"),
  )
}

export function useConsoles(): ConsolesState {
  const context = useContext(ConsolesContext)
  if (!context) throw new Error("useConsoles must be used within a ConsolesProvider")
  return context
}

export function useGuardedDisconnect(): (connectionId: string) => Promise<boolean> {
  const { disconnect } = useConnections()
  const consoles = useOptionalConsoles()
  return useCallback(
    async (connectionId: string) => {
      const pending = openTransactionTabs(consoles, connectionId)
      if (
        pending.length > 0 &&
        !window.confirm(
          `${pending.map((t) => t.title).join(", ")} ${pending.length === 1 ? "has" : "have"} an open transaction. Disconnect and roll back?`,
        )
      ) {
        return false
      }
      await disconnect(connectionId)
      return true
    },
    [consoles, disconnect],
  )
}
