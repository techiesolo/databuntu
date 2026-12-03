import { useConnections } from "@/features/connections/connections-context"

export function StatusBar({ connectionId }: { connectionId: string | null }) {
  const { connections, status, secretStorageAvailable } = useConnections()
  const connection = connections.find((c) => c.id === connectionId)
  const live = connectionId ? status[connectionId] : undefined

  return (
    <footer className="flex h-6 items-center gap-3 border-t px-2 text-xs text-muted-foreground">
      {connection ? (
        <span>
          {connection.name} · {connection.user}@{connection.host}:{connection.port}/{connection.database}
        </span>
      ) : (
        <span>No connection selected</span>
      )}
      {live?.state === "connected" && <span>PostgreSQL {live.server.server_version}</span>}
      {live?.state === "connecting" && <span>Connecting…</span>}
      {live?.state === "error" && <span className="truncate text-destructive">{live.message}</span>}
      {!secretStorageAvailable && (
        <span className="ml-auto" title="Passwords are kept in memory until Databuntu exits">
          Keyring unavailable
        </span>
      )}
    </footer>
  )
}
