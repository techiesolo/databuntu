import { Moon02Icon, PlusSignIcon, Sun03Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useCallback, useEffect, useState } from "react"
import { useDefaultLayout } from "react-resizable-panels"
import { Button } from "@/components/ui/button"
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useTheme } from "@/components/theme-context"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import { ConnectionDialog } from "@/features/connections/ConnectionDialog"
import { useConnections } from "@/features/connections/connections-context"
import { useConsoles } from "@/features/console/consoles-context"
import { Workspace } from "@/features/console/Workspace"
import { HistoryPanel } from "@/features/history/HistoryPanel"
import { SchemaTree } from "@/features/explorer/SchemaTree"
import { CommandPalette } from "./CommandPalette"
import { StatusBar } from "./StatusBar"

type DialogState = { open: false } | { open: true; initial?: ConnectionConfig }

export function Shell() {
  const { resolvedTheme, setTheme } = useTheme()
  const [dialog, setDialog] = useState<DialogState>({ open: false })
  const [activeConnection, setActiveConnection] = useState<string | null>(null)
  const layout = useDefaultLayout({ id: "databuntu-main-layout", panelIds: ["explorer", "workspace"] })
  const { connections } = useConnections()
  const consoles = useConsoles()
  const activeConsole = consoles.tabs.find((t) => t.id === consoles.activeId)
  const consoleTarget = activeConnection ?? activeConsole?.connectionId ?? null

  const newConsole = useCallback(() => {
    const connection = connections.find((c) => c.id === consoleTarget)
    if (connection) consoles.open(connection.id, connection.database)
  }, [connections, consoleTarget, consoles])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === "n") {
        event.preventDefault()
        newConsole()
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [newConsole])

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-1 border-b px-2 py-1.5">
        <span className="mr-2 font-semibold">Databuntu</span>
        <Button size="sm" variant="ghost" onClick={() => setDialog({ open: true })}>
          <HugeiconsIcon icon={PlusSignIcon} className="size-3.5" />
          New connection
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={consoleTarget === null}
          title="New console (Ctrl+Shift+N)"
          onClick={newConsole}
        >
          New console
        </Button>
        <Button
          className="ml-auto"
          size="icon-sm"
          variant="ghost"
          aria-label={resolvedTheme === "dark" ? "Switch to light theme" : "Switch to dark theme"}
          onClick={() => setTheme(resolvedTheme === "dark" ? "light" : "dark")}
        >
          <HugeiconsIcon icon={resolvedTheme === "dark" ? Sun03Icon : Moon02Icon} className="size-4" />
        </Button>
      </header>
      <ResizablePanelGroup
        orientation="horizontal"
        className="min-h-0 flex-1"
        defaultLayout={layout.defaultLayout}
        onLayoutChanged={layout.onLayoutChanged}
      >
        <ResizablePanel id="explorer" defaultSize="22" minSize="12" collapsible>
          <Tabs defaultValue="explorer" className="flex h-full min-h-0 flex-col gap-0">
            <TabsList className="h-7 w-full justify-start rounded-none border-b bg-transparent p-0">
              <TabsTrigger value="explorer" className="h-7 flex-none px-3">
                Explorer
              </TabsTrigger>
              <TabsTrigger value="history" className="h-7 flex-none px-3">
                History
              </TabsTrigger>
            </TabsList>
            <TabsContent value="explorer" className="min-h-0 flex-1">
              <SchemaTree
                onEditConnection={(connection) => setDialog({ open: true, initial: connection })}
                onSelectConnection={setActiveConnection}
                onNewConsole={consoles.open}
                onOpenData={consoles.openTable}
              />
            </TabsContent>
            <TabsContent value="history" className="min-h-0 flex-1">
              <HistoryPanel />
            </TabsContent>
          </Tabs>
        </ResizablePanel>
        <ResizableHandle />
        <ResizablePanel id="workspace" minSize="30">
          <Workspace />
        </ResizablePanel>
      </ResizablePanelGroup>
      <StatusBar connectionId={activeConnection} />
      <CommandPalette
        onNewConnection={() => setDialog({ open: true })}
        onNewConsole={newConsole}
        canOpenConsole={consoleTarget !== null}
      />
      <ConnectionDialog
        open={dialog.open}
        initial={dialog.open ? dialog.initial : undefined}
        onOpenChange={(open) => !open && setDialog({ open: false })}
      />
    </div>
  )
}
