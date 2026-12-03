import { createContext, useContext } from "react"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import type { ServerInfo } from "@/lib/bindings/ServerInfo"

export type LiveStatus =
  | { state: "idle" }
  | { state: "connecting" }
  | { state: "connected"; server: ServerInfo }
  | { state: "error"; message: string }

export type ConnectionsState = {
  connections: ConnectionConfig[]
  status: Record<string, LiveStatus>
  secretStorageAvailable: boolean
  loading: boolean
  refresh: () => Promise<void>
  save: (
    config: ConnectionConfig,
    password: string | null,
    savePassword: boolean,
  ) => Promise<ConnectionConfig>
  remove: (id: string) => Promise<void>
  connect: (id: string, password?: string | null) => Promise<void>
  disconnect: (id: string) => Promise<void>
  schemaEpoch: Record<string, number>
  refreshSchema: (id: string) => void
}

export const ConnectionsContext = createContext<ConnectionsState | null>(null)

export function useConnections(): ConnectionsState {
  const context = useContext(ConnectionsContext)
  if (!context) throw new Error("useConnections must be used within a ConnectionsProvider")
  return context
}
