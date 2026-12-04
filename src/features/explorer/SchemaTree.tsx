import {
  ArrowDown01Icon,
  ArrowRight01Icon,
  CodeIcon,
  ColumnInsertIcon,
  Database01Icon,
  Folder01Icon,
  Key01Icon,
  Layers01Icon,
  Plug01Icon,
  Table01Icon,
  ViewIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon, type IconSvgElement } from "@hugeicons/react"
import { useVirtualizer } from "@tanstack/react-virtual"
import { cn } from "cn"
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react"
import { toast } from "sonner"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@/components/ui/context-menu"
import { Input } from "@/components/ui/input"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import { api, errorMessage, IpcError, needsPassword } from "@/lib/ipc"
import { useConnections } from "@/features/connections/connections-context"
import { PasswordPrompt } from "@/features/connections/PasswordPrompt"
import { useUiScale } from "@/components/ui-scale-context"
import { useGuardedDisconnect } from "@/features/console/consoles-context"
import {
  connectionKey,
  descendantKeys,
  flattenTree,
  keyFor,
  ownedBy,
  qualifiedName,
  type ChildState,
  type Row,
  type RowKind,
} from "./tree-model"

const ICONS: Partial<Record<RowKind, IconSvgElement>> = {
  connection: Plug01Icon,
  database: Database01Icon,
  schema: Layers01Icon,
  group: Folder01Icon,
  table: Table01Icon,
  view: ViewIcon,
  materialized_view: ViewIcon,
  function: CodeIcon,
  sequence: CodeIcon,
  column: ColumnInsertIcon,
  index: Key01Icon,
  key: Key01Icon,
}

type Props = {
  onEditConnection: (connection: ConnectionConfig) => void
  onSelectConnection?: (connectionId: string) => void
  onNewConsole?: (connectionId: string, database: string, sql?: string) => void
  onOpenData?: (connectionId: string, database: string, table: { schema: string; table: string }) => void
}

type Prompt = { connection: ConnectionConfig; error: string | null }

function consoleSqlFor(row: Row): string {
  const selectable = row.kind === "table" || row.kind === "view" || row.kind === "materialized_view"
  return selectable ? `select *\nfrom ${qualifiedName(row)}\nlimit 100;\n` : ""
}

export function SchemaTree({ onEditConnection, onSelectConnection, onNewConsole, onOpenData }: Props) {
  const { connections, status, connect, remove, save, schemaEpoch } = useConnections()
  const guardedDisconnect = useGuardedDisconnect()
  const seenEpochs = useRef<Record<string, number>>({})
  const loading = useRef(new Set<string>())
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set())
  const [children, setChildren] = useState<Map<string, ChildState>>(() => new Map())
  const [filter, setFilter] = useState("")
  const [selected, setSelected] = useState<string | null>(null)
  const [prompt, setPrompt] = useState<Prompt | null>(null)
  const scrollRef = useRef<HTMLDivElement>(null)
  const { px } = useUiScale()
  const rowHeight = px(28)

  const connected = useMemo(
    () => new Set(Object.keys(status).filter((id) => status[id]?.state === "connected")),
    [status],
  )

  const rows = useMemo(
    () => flattenTree(connections, connected, expanded, children, filter),
    [connections, connected, expanded, children, filter],
  )

  const setChild = useCallback((key: string, state: ChildState) => {
    setChildren((current) => new Map(current).set(key, state))
  }, [])

  const load = useCallback(
    async (connectionId: string, path: string[]) => {
      const key = keyFor(connectionId, path)
      if (loading.current.has(key)) return
      loading.current.add(key)
      setChild(key, { status: "loading" })
      try {
        const nodes = await api.catalogChildren(connectionId, path)
        setChild(key, { status: "loaded", nodes })
      } catch (error) {
        setChild(key, { status: "error", message: errorMessage(error) })
      } finally {
        loading.current.delete(key)
      }
    },
    [setChild],
  )

  const expand = useCallback((key: string) => {
    setExpanded((current) => new Set(current).add(key))
  }, [])

  const collapse = useCallback((key: string) => {
    setExpanded((current) => {
      const next = new Set(current)
      next.delete(key)
      return next
    })
  }, [])

  const forget = useCallback((connectionId: string) => {
    setExpanded((current) => new Set([...current].filter((key) => !ownedBy(connectionId, key))))
    setChildren((current) => new Map([...current].filter(([key]) => !ownedBy(connectionId, key))))
  }, [])

  useEffect(() => {
    const changed = Object.keys(schemaEpoch).filter((id) => seenEpochs.current[id] !== schemaEpoch[id])
    if (changed.length === 0) return
    seenEpochs.current = { ...schemaEpoch }
    const frame = requestAnimationFrame(() => {
      for (const id of changed) {
        const root = connectionKey(id)
        setExpanded((current) => new Set([...current].filter((key) => key === root || !ownedBy(id, key))))
        setChildren((current) => new Map([...current].filter(([key]) => !ownedBy(id, key))))
        if (expanded.has(root) && status[id]?.state === "connected") void load(id, [])
      }
    })
    return () => cancelAnimationFrame(frame)
  }, [schemaEpoch, expanded, status, load])

  const openConnection = useCallback(
    async (connection: ConnectionConfig, password: string | null = null) => {
      await connect(connection.id, password)
      forget(connection.id)
      expand(connectionKey(connection.id))
      await load(connection.id, [])
    },
    [connect, expand, forget, load],
  )

  const tryOpenConnection = useCallback(
    async (connection: ConnectionConfig) => {
      try {
        await openConnection(connection)
      } catch (error) {
        if (needsPassword(error)) {
          setPrompt({
            connection,
            error: error instanceof IpcError && error.kind === "auth" ? errorMessage(error) : null,
          })
        } else toast.error(`${connection.name}: ${errorMessage(error)}`)
      }
    },
    [openConnection],
  )

  const submitPassword = async (password: string, remember: boolean) => {
    if (!prompt) return
    const { connection } = prompt
    try {
      await openConnection(connection, password)
      setPrompt(null)
      if (remember) await save(connection, password, true)
    } catch (error) {
      setPrompt({ connection, error: errorMessage(error) })
    }
  }

  const toggle = useCallback(
    (row: Row) => {
      if (!row.expandable) return
      if (row.expanded) {
        collapse(row.key)
        return
      }
      if (row.kind === "connection") {
        const live = status[row.connectionId]?.state
        const connection = connections.find((c) => c.id === row.connectionId)
        if (live !== "connected" && connection) {
          void tryOpenConnection(connection)
          return
        }
        forget(row.connectionId)
        expand(row.key)
        void load(row.connectionId, [])
        return
      }
      expand(row.key)
      if (!children.has(row.key) || children.get(row.key)?.status === "error") {
        void load(row.connectionId, row.path)
      }
    },
    [children, collapse, connections, expand, forget, load, status, tryOpenConnection],
  )

  const refresh = useCallback(
    (row: Row) => {
      const stale = descendantKeys(children, row.connectionId, row.key)
      setChildren((current) => {
        const next = new Map(current)
        for (const key of [row.key, ...stale]) next.delete(key)
        return next
      })
      if (row.expanded) void load(row.connectionId, row.path)
    },
    [children, load],
  )

  const closeConnection = async (connectionId: string) => {
    if (await guardedDisconnect(connectionId)) forget(connectionId)
  }

  const deleteConnection = async (connection: ConnectionConfig) => {
    if (!window.confirm(`Delete connection "${connection.name}"? Its saved password is removed too.`)) return
    try {
      await remove(connection.id)
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const copy = (text: string) => {
    void navigator.clipboard.writeText(text).then(
      () => toast.success(`Copied ${text}`),
      (error: unknown) => toast.error(errorMessage(error)),
    )
  }

  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 12,
  })

  useEffect(() => {
    virtualizer.measure()
  }, [virtualizer, rowHeight])

  const selectedIndex = rows.findIndex((row) => row.key === selected)

  const select = (index: number) => {
    const row = rows[index]
    if (!row) return
    setSelected(row.key)
    onSelectConnection?.(row.connectionId)
    virtualizer.scrollToIndex(index)
  }

  const openData = (row: Row) => {
    const [database, schema, , table] = row.path
    if (database && schema && table) onOpenData?.(row.connectionId, database, { schema, table })
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const row = rows[selectedIndex]
    switch (event.key) {
      case "F4":
        if (row && (row.kind === "table" || row.kind === "view" || row.kind === "materialized_view"))
          openData(row)
        break
      case "ArrowDown":
        select(Math.min(rows.length - 1, selectedIndex + 1))
        break
      case "ArrowUp":
        select(Math.max(0, selectedIndex - 1))
        break
      case "ArrowRight":
        if (row?.expandable && !row.expanded) toggle(row)
        else if (row?.expanded) select(selectedIndex + 1)
        break
      case "ArrowLeft":
        if (row?.expanded) toggle(row)
        else if (row?.parentKey) select(rows.findIndex((r) => r.key === row.parentKey))
        break
      case "Enter":
        if (row) toggle(row)
        break
      default:
        return
    }
    event.preventDefault()
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b p-1">
        <Input
          aria-label="Filter schema tree"
          placeholder="Filter loaded objects…"
          className="h-7"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
      </div>
      <div
        ref={scrollRef}
        role="tree"
        aria-label="Database explorer"
        tabIndex={0}
        onKeyDown={onKeyDown}
        className="min-h-0 flex-1 overflow-auto outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        {connections.length === 0 && (
          <p className="p-3 text-muted-foreground">No connections yet. Use “New connection” to add one.</p>
        )}
        <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
          {virtualizer.getVirtualItems().map((item) => {
            const row = rows[item.index]
            const connection = connections.find((c) => c.id === row.connectionId)
            const live = status[row.connectionId]
            return (
              <ContextMenu key={row.key}>
                <ContextMenuTrigger asChild>
                  <div
                    role="treeitem"
                    aria-level={row.depth + 1}
                    aria-expanded={row.expandable ? row.expanded : undefined}
                    aria-selected={row.key === selected}
                    data-kind={row.kind}
                    onClick={() => select(item.index)}
                    onDoubleClick={() => toggle(row)}
                    className={cn(
                      "absolute left-0 flex w-full cursor-default items-center gap-1 pr-2 whitespace-nowrap select-none",
                      row.key === selected ? "bg-accent text-accent-foreground" : "hover:bg-muted",
                      row.kind === "error" && "text-destructive",
                      row.kind === "loading" && "text-muted-foreground italic",
                    )}
                    style={{
                      top: item.start,
                      height: rowHeight,
                      paddingLeft: px(6) + row.depth * px(16),
                    }}
                  >
                    <span
                      className="flex size-4 shrink-0 items-center justify-center"
                      onClick={(event) => {
                        event.stopPropagation()
                        toggle(row)
                      }}
                    >
                      {row.expandable && (
                        <HugeiconsIcon
                          icon={row.expanded ? ArrowDown01Icon : ArrowRight01Icon}
                          className="size-3"
                        />
                      )}
                    </span>
                    {ICONS[row.kind] && (
                      <HugeiconsIcon
                        icon={ICONS[row.kind]!}
                        className="size-3.5 shrink-0 text-muted-foreground"
                      />
                    )}
                    <span className="min-w-0 truncate">{row.label}</span>
                    {row.kind === "connection" && live?.state === "connected" && (
                      <span
                        className="size-1.5 shrink-0 rounded-full bg-emerald-500"
                        aria-label="connected"
                      />
                    )}
                    {row.kind === "connection" && live?.state === "error" && (
                      <span className="size-1.5 shrink-0 rounded-full bg-destructive" aria-label="error" />
                    )}
                    {row.detail && (
                      <span className="ml-1 w-0 min-w-0 flex-1 truncate text-xs text-muted-foreground">
                        {row.detail}
                      </span>
                    )}
                  </div>
                </ContextMenuTrigger>
                <ContextMenuContent>
                  {row.kind === "connection" && connection ? (
                    <>
                      {live?.state === "connected" ? (
                        <ContextMenuItem onSelect={() => void closeConnection(connection.id)}>
                          Disconnect
                        </ContextMenuItem>
                      ) : (
                        <ContextMenuItem onSelect={() => void tryOpenConnection(connection)}>
                          Connect
                        </ContextMenuItem>
                      )}
                      <ContextMenuItem disabled={live?.state !== "connected"} onSelect={() => refresh(row)}>
                        Refresh
                      </ContextMenuItem>
                      <ContextMenuSeparator />
                      <ContextMenuItem
                        disabled={!onNewConsole}
                        onSelect={() => onNewConsole?.(connection.id, connection.database)}
                      >
                        New console
                      </ContextMenuItem>
                      <ContextMenuItem onSelect={() => onEditConnection(connection)}>Edit…</ContextMenuItem>
                      <ContextMenuItem
                        variant="destructive"
                        onSelect={() => void deleteConnection(connection)}
                      >
                        Delete
                      </ContextMenuItem>
                    </>
                  ) : (
                    <>
                      <ContextMenuItem disabled={!row.expandable} onSelect={() => refresh(row)}>
                        Refresh
                      </ContextMenuItem>
                      <ContextMenuItem onSelect={() => copy(row.label)}>Copy name</ContextMenuItem>
                      <ContextMenuItem onSelect={() => copy(qualifiedName(row))}>
                        Copy qualified name
                      </ContextMenuItem>
                      {row.path.length > 0 && (
                        <>
                          <ContextMenuSeparator />
                          <ContextMenuItem
                            disabled={!onNewConsole}
                            onSelect={() => onNewConsole?.(row.connectionId, row.path[0], consoleSqlFor(row))}
                          >
                            New console
                          </ContextMenuItem>
                        </>
                      )}
                      {(row.kind === "table" || row.kind === "view" || row.kind === "materialized_view") && (
                        <ContextMenuItem disabled={!onOpenData} onSelect={() => openData(row)}>
                          Open data
                        </ContextMenuItem>
                      )}
                    </>
                  )}
                </ContextMenuContent>
              </ContextMenu>
            )
          })}
        </div>
      </div>
      <PasswordPrompt
        connection={prompt?.connection ?? null}
        error={prompt?.error ?? null}
        onSubmit={(password, remember) => void submitPassword(password, remember)}
        onCancel={() => setPrompt(null)}
      />
    </div>
  )
}
