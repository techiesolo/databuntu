import { Cancel01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { cn } from "cn"
import { TableDataTab } from "@/features/table-editor/TableDataTab"
import { ConsoleTab } from "./ConsoleTab"
import { useConsoles } from "./consoles-context"

export function Workspace() {
  const { tabs, activeId, activate, close } = useConsoles()

  if (tabs.length === 0) {
    return (
      <div className="flex h-full items-center justify-center text-center text-muted-foreground">
        Open a console with Ctrl+Shift+N or from a connection’s context menu.
      </div>
    )
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div
        role="tablist"
        aria-label="Consoles"
        className="flex shrink-0 overflow-x-auto border-b bg-muted/40"
      >
        {tabs.map((tab) => (
          <div
            key={tab.id}
            role="tab"
            aria-selected={tab.id === activeId}
            tabIndex={0}
            onClick={() => activate(tab.id)}
            onKeyDown={(event) => event.key === "Enter" && activate(tab.id)}
            onAuxClick={(event) => event.button === 1 && void close(tab.id)}
            className={cn(
              "flex cursor-default items-center gap-1 border-r px-3 py-1.5 whitespace-nowrap select-none",
              tab.id === activeId ? "bg-background" : "text-muted-foreground hover:bg-muted",
            )}
          >
            {tab.running && (
              <span className="size-1.5 animate-pulse rounded-full bg-primary" aria-label="running" />
            )}
            {tab.txStatus === "in_transaction" && (
              <span className="size-1.5 rounded-full bg-amber-500" aria-label="in transaction" />
            )}
            {tab.txStatus === "failed" && (
              <span className="size-1.5 rounded-full bg-destructive" aria-label="transaction failed" />
            )}
            <span>
              {tab.title}
              {tab.dirty && " ●"}
            </span>
            <button
              aria-label={`Close ${tab.title}`}
              className="rounded-sm p-0.5 hover:bg-accent"
              onClick={(event) => {
                event.stopPropagation()
                void close(tab.id)
              }}
            >
              <HugeiconsIcon icon={Cancel01Icon} className="size-3" />
            </button>
          </div>
        ))}
      </div>
      <div className="min-h-0 flex-1">
        {tabs.map((tab) => (
          <div key={tab.id} className={cn("h-full", tab.id !== activeId && "hidden")}>
            {tab.kind === "table" && tab.table ? (
              <TableDataTab tab={tab} table={tab.table} />
            ) : (
              <ConsoleTab tab={tab} />
            )}
          </div>
        ))}
      </div>
    </div>
  )
}
