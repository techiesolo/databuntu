import { createContext, useContext } from "react"
import type { TxStatus } from "@/lib/bindings/TxStatus"

export type ConsoleTabInfo = {
  id: string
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
