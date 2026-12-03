import { Moon02Icon, PlusSignIcon, Sun03Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"
import { useDefaultLayout } from "react-resizable-panels"
import { Button } from "@/components/ui/button"
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable"
import { useTheme } from "@/components/theme-context"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import { ConnectionDialog } from "@/features/connections/ConnectionDialog"
import { SchemaTree } from "@/features/explorer/SchemaTree"
import { StatusBar } from "./StatusBar"

type DialogState = { open: false } | { open: true; initial?: ConnectionConfig }

export function Shell() {
  const { resolvedTheme, setTheme } = useTheme()
  const [dialog, setDialog] = useState<DialogState>({ open: false })
  const [activeConnection, setActiveConnection] = useState<string | null>(null)
  const layout = useDefaultLayout({ id: "databuntu-main-layout", panelIds: ["explorer", "workspace"] })

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-1 border-b px-2 py-1">
        <span className="mr-2 font-semibold">Databuntu</span>
        <Button size="sm" variant="ghost" onClick={() => setDialog({ open: true })}>
          <HugeiconsIcon icon={PlusSignIcon} className="size-3.5" />
          New connection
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
          <SchemaTree
            onEditConnection={(connection) => setDialog({ open: true, initial: connection })}
            onSelectConnection={setActiveConnection}
          />
        </ResizablePanel>
        <ResizableHandle />
        <ResizablePanel id="workspace" minSize="30">
          <div className="flex h-full items-center justify-center text-muted-foreground">
            Select a connection in the explorer.
          </div>
        </ResizablePanel>
      </ResizablePanelGroup>
      <StatusBar connectionId={activeConnection} />
      <ConnectionDialog
        open={dialog.open}
        initial={dialog.open ? dialog.initial : undefined}
        onOpenChange={(open) => !open && setDialog({ open: false })}
      />
    </div>
  )
}
