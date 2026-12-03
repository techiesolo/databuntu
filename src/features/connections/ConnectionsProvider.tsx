import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react"
import { toast } from "sonner"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import { api, errorMessage, needsPassword } from "@/lib/ipc"
import { ConnectionsContext, type ConnectionsState, type LiveStatus } from "./connections-context"
import { sameTarget } from "./validation"

export function ConnectionsProvider({ children }: { children: ReactNode }) {
  const [connections, setConnections] = useState<ConnectionConfig[]>([])
  const [status, setStatus] = useState<Record<string, LiveStatus>>({})
  const [secretStorageAvailable, setSecretStorageAvailable] = useState(true)
  const [loading, setLoading] = useState(true)
  const [schemaEpoch, setSchemaEpoch] = useState<Record<string, number>>({})

  const refreshSchema = useCallback((id: string) => {
    setSchemaEpoch((current) => ({ ...current, [id]: (current[id] ?? 0) + 1 }))
  }, [])

  const setOne = useCallback((id: string, next: LiveStatus) => {
    setStatus((current) => ({ ...current, [id]: next }))
  }, [])

  const refresh = useCallback(async () => {
    const [list, appStatus] = await Promise.all([api.listConnections(), api.appStatus()])
    setConnections(list)
    setSecretStorageAvailable(appStatus.secret_storage_available)
  }, [])

  useEffect(() => {
    let active = true
    const loadInitial = async () => {
      try {
        const [list, appStatus] = await Promise.all([api.listConnections(), api.appStatus()])
        if (!active) return
        setConnections(list)
        setSecretStorageAvailable(appStatus.secret_storage_available)
        if (appStatus.startup_notice) toast.warning(appStatus.startup_notice, { duration: Infinity })
      } catch (error) {
        if (active) toast.error(`Could not load connections: ${errorMessage(error)}`)
      } finally {
        if (active) setLoading(false)
      }
    }
    void loadInitial()
    return () => {
      active = false
    }
  }, [])

  const syncSecretStorage = useCallback(async () => {
    try {
      const appStatus = await api.appStatus()
      setSecretStorageAvailable(appStatus.secret_storage_available)
    } catch {
      setSecretStorageAvailable(false)
    }
  }, [])

  const save = useCallback(
    async (config: ConnectionConfig, password: string | null, savePassword: boolean) => {
      const previous = connections.find((c) => c.id === config.id)
      const saved = await api.saveConnection(config, password, savePassword)
      if (previous && !sameTarget(previous, saved)) setOne(saved.id, { state: "idle" })
      void syncSecretStorage()
      setConnections((current) => {
        const exists = current.some((c) => c.id === saved.id)
        return exists ? current.map((c) => (c.id === saved.id ? saved : c)) : [...current, saved]
      })
      return saved
    },
    [connections, setOne, syncSecretStorage],
  )

  const remove = useCallback(async (id: string) => {
    await api.deleteConnection(id)
    setConnections((current) => current.filter((c) => c.id !== id))
    setStatus((current) => {
      const next = { ...current }
      delete next[id]
      return next
    })
  }, [])

  const connect = useCallback(
    async (id: string, password: string | null = null) => {
      setOne(id, { state: "connecting" })
      try {
        const server = await api.connect(id, password)
        setOne(id, { state: "connected", server })
      } catch (error) {
        setOne(
          id,
          needsPassword(error) ? { state: "idle" } : { state: "error", message: errorMessage(error) },
        )
        throw error
      }
    },
    [setOne],
  )

  const disconnect = useCallback(
    async (id: string) => {
      await api.disconnect(id)
      setOne(id, { state: "idle" })
    },
    [setOne],
  )

  const value = useMemo<ConnectionsState>(
    () => ({
      connections,
      status,
      secretStorageAvailable,
      loading,
      refresh,
      save,
      remove,
      connect,
      disconnect,
      schemaEpoch,
      refreshSchema,
    }),
    [
      connections,
      status,
      secretStorageAvailable,
      loading,
      refresh,
      save,
      remove,
      connect,
      disconnect,
      schemaEpoch,
      refreshSchema,
    ],
  )

  return <ConnectionsContext.Provider value={value}>{children}</ConnectionsContext.Provider>
}
