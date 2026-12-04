import { cn } from "@/lib/utils"
import { useUiScale } from "@/components/ui-scale-context"
import { useConnections } from "@/features/connections/connections-context"

export function StatusBar({ connectionId }: { connectionId: string | null }) {
  const { connections, status, secretStorageAvailable } = useConnections()
  const connection = connections.find((c) => c.id === connectionId)
  const live = connectionId ? status[connectionId] : undefined
  const { level, resetZoom } = useUiScale()

  return (
    <footer className="flex h-8 items-center gap-3 border-t px-2 text-xs text-muted-foreground">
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
      <button
        type="button"
        className={cn(
          "rounded px-1 hover:bg-muted hover:text-foreground",
          secretStorageAvailable && "ml-auto",
        )}
        title="Zoom (Ctrl+= / Ctrl+-); click to reset"
        aria-label={`Zoom ${level}%, reset`}
        onClick={resetZoom}
      >
        {level}%
      </button>
    </footer>
  )
}
