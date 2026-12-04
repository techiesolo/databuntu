import { Fragment, useEffect, useState } from "react"
import { toast } from "sonner"
import {
  Command,
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandShortcut,
} from "@/components/ui/command"
import { useTheme } from "@/components/theme-context"
import { useUiScale } from "@/components/ui-scale-context"
import type { CompletionSnapshot } from "@/lib/bindings/CompletionSnapshot"
import { api, errorMessage, needsPassword } from "@/lib/ipc"
import { useConnections } from "@/features/connections/connections-context"
import { useConsoles, useGuardedDisconnect } from "@/features/console/consoles-context"

type Props = {
  onNewConnection: () => void
  onNewConsole: () => void
  canOpenConsole: boolean
}

type TableEntry = {
  connectionId: string
  connectionName: string
  database: string
  schema: string
  table: string
}

function tablesOf(
  connectionId: string,
  connectionName: string,
  database: string,
  snapshot: CompletionSnapshot,
) {
  return snapshot.schemas.flatMap((schema) =>
    schema.relations.map((relation) => ({
      connectionId,
      connectionName,
      database,
      schema: schema.name,
      table: relation.name,
    })),
  )
}

export function CommandPalette({ onNewConnection, onNewConsole, canOpenConsole }: Props) {
  const [open, setOpen] = useState(false)
  const [tables, setTables] = useState<TableEntry[]>([])
  const { connections, status, connect, refreshSchema } = useConnections()
  const { openTable } = useConsoles()
  const guardedDisconnect = useGuardedDisconnect()
  const { resolvedTheme, setTheme } = useTheme()
  const { zoomIn, zoomOut, resetZoom } = useUiScale()

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === "p") {
        event.preventDefault()
        setOpen((current) => !current)
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [])

  useEffect(() => {
    if (!open) return
    let active = true
    const connected = connections.filter((c) => status[c.id]?.state === "connected")
    Promise.all(
      connected.map((c) =>
        api
          .completion(c.id, c.database)
          .then((snapshot) => tablesOf(c.id, c.name, c.database, snapshot))
          .catch(() => []),
      ),
    ).then((lists) => active && setTables(lists.flat()))
    return () => {
      active = false
    }
  }, [open, connections, status])

  const visibleTables = tables.filter((entry) => status[entry.connectionId]?.state === "connected")

  const run = (action: () => void | Promise<void>) => {
    setOpen(false)
    Promise.resolve(action()).catch((error: unknown) =>
      toast.error(
        needsPassword(error) ? "Connect from the explorer to enter a password." : errorMessage(error),
      ),
    )
  }

  return (
    <CommandDialog open={open} onOpenChange={setOpen}>
      <Command>
        <CommandInput placeholder="Type a command or a table name…" />
        <CommandList>
          <CommandEmpty>No matching command.</CommandEmpty>
          <CommandGroup heading="General">
            <CommandItem onSelect={() => run(onNewConnection)}>New connection</CommandItem>
            <CommandItem disabled={!canOpenConsole} onSelect={() => run(onNewConsole)}>
              New console
              <CommandShortcut>Ctrl+Shift+N</CommandShortcut>
            </CommandItem>
            <CommandItem onSelect={() => run(() => setTheme(resolvedTheme === "dark" ? "light" : "dark"))}>
              Toggle dark / light theme
            </CommandItem>
            <CommandItem onSelect={() => run(zoomIn)}>
              Zoom in
              <CommandShortcut>Ctrl+=</CommandShortcut>
            </CommandItem>
            <CommandItem onSelect={() => run(zoomOut)}>
              Zoom out
              <CommandShortcut>Ctrl+-</CommandShortcut>
            </CommandItem>
            <CommandItem onSelect={() => run(resetZoom)}>
              Reset zoom
              <CommandShortcut>Ctrl+0</CommandShortcut>
            </CommandItem>
          </CommandGroup>
          {connections.length > 0 && (
            <CommandGroup heading="Connections">
              {connections.map((connection) =>
                status[connection.id]?.state === "connected" ? (
                  <Fragment key={connection.id}>
                    <CommandItem onSelect={() => run(() => refreshSchema(connection.id))}>
                      Refresh schema of {connection.name}
                    </CommandItem>
                    <CommandItem
                      onSelect={() => run(async () => void (await guardedDisconnect(connection.id)))}
                    >
                      Disconnect {connection.name}
                    </CommandItem>
                  </Fragment>
                ) : (
                  <CommandItem key={connection.id} onSelect={() => run(() => connect(connection.id))}>
                    Connect {connection.name}
                  </CommandItem>
                ),
              )}
            </CommandGroup>
          )}
          {visibleTables.length > 0 && (
            <CommandGroup heading="Open table">
              {visibleTables.map((entry) => (
                <CommandItem
                  key={`${entry.connectionId}:${entry.schema}.${entry.table}`}
                  value={`open ${entry.schema}.${entry.table} ${entry.connectionName}`}
                  onSelect={() =>
                    run(() => {
                      openTable(entry.connectionId, entry.database, {
                        schema: entry.schema,
                        table: entry.table,
                      })
                    })
                  }
                >
                  {entry.schema}.{entry.table}
                  <CommandShortcut>{entry.connectionName}</CommandShortcut>
                </CommandItem>
              ))}
            </CommandGroup>
          )}
        </CommandList>
      </Command>
    </CommandDialog>
  )
}
