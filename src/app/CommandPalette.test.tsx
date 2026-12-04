import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"
import { ThemeProvider } from "@/components/theme-provider"
import { UiScaleProvider } from "@/components/ui-scale-provider"
import { useConnections } from "@/features/connections/connections-context"
import { ConnectionsProvider } from "@/features/connections/ConnectionsProvider"
import { ConsolesProvider } from "@/features/console/ConsolesProvider"
import { useConsoles } from "@/features/console/consoles-context"
import { installIpc, sampleConnection } from "@/test/ipc-mock"
import { CommandPalette } from "./CommandPalette"
import { StatusBar } from "./StatusBar"

function OpenTabs() {
  const { tabs } = useConsoles()
  return <div data-testid="tabs">{tabs.map((t) => t.title).join(",")}</div>
}

function renderPalette(onNewConnection = vi.fn()) {
  render(
    <ThemeProvider>
      <UiScaleProvider>
        <ConnectionsProvider>
          <ConsolesProvider>
            <CommandPalette
              onNewConnection={onNewConnection}
              onNewConsole={() => {}}
              canOpenConsole={false}
            />
            <OpenTabs />
            <StatusBar connectionId={null} />
          </ConsolesProvider>
        </ConnectionsProvider>
      </UiScaleProvider>
    </ThemeProvider>,
  )
  return onNewConnection
}

const handlers = {
  connections_list: () => [sampleConnection],
  app_status: () => ({
    secret_storage_available: true,
    connections_file: "/tmp/c.json",
    startup_notice: null,
  }),
  console_list_drafts: () => [],
  connections_connect: () => ({ server_version: "17.6", elapsed_ms: 1 }),
  catalog_completion: () => ({
    schemas: [{ name: "app", relations: [{ name: "users", kind: "table", columns: [] }] }],
  }),
}

const openPalette = () => fireEvent.keyDown(window, { key: "P", ctrlKey: true, shiftKey: true })

describe("CommandPalette", () => {
  it("opens with Ctrl+Shift+P and runs general commands", async () => {
    installIpc(handlers)
    const onNewConnection = renderPalette()
    openPalette()
    await userEvent.click(await screen.findByText("New connection"))
    expect(onNewConnection).toHaveBeenCalled()
    expect(screen.queryByPlaceholderText(/Type a command/)).not.toBeInTheDocument()
  })

  it("zooms from the palette and resets from the status bar", async () => {
    installIpc(handlers)
    renderPalette()
    expect(await screen.findByRole("button", { name: "Zoom 100%, reset" })).toBeInTheDocument()

    openPalette()
    await userEvent.click(await screen.findByText("Zoom in"))
    expect(document.documentElement.style.fontSize).toBe("20px")
    expect(screen.getByRole("button", { name: "Zoom 111%, reset" })).toHaveTextContent("111%")

    openPalette()
    await userEvent.click(await screen.findByText("Zoom out"))
    openPalette()
    await userEvent.click(await screen.findByText("Zoom out"))
    expect(document.documentElement.style.fontSize).toBe("17px")

    await userEvent.click(screen.getByRole("button", { name: "Zoom 94%, reset" }))
    expect(document.documentElement.style.fontSize).toBe("18px")
    expect(screen.getByRole("button", { name: "Zoom 100%, reset" })).toBeInTheDocument()
  })

  it("connects a connection and then offers its tables", async () => {
    const calls = installIpc(handlers)
    renderPalette()
    openPalette()
    await userEvent.click(await screen.findByText(`Connect ${sampleConnection.name}`))
    await waitFor(() => expect(calls.some((c) => c.cmd === "connections_connect")).toBe(true))

    openPalette()
    await userEvent.type(await screen.findByPlaceholderText(/Type a command/), "users")
    await userEvent.click(await screen.findByText("app.users"))
    await waitFor(() => expect(screen.getByTestId("tabs")).toHaveTextContent("app.users"))
  })

  it("asks before disconnecting a connection that has an open transaction", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false)
    let txDraft = true
    const calls = installIpc({
      ...handlers,
      console_list_drafts: () =>
        txDraft
          ? [
              {
                tab_id: "33333333-3333-4333-8333-333333333333",
                connection_id: sampleConnection.id,
                database: "app",
                title: "console",
                sql: "begin",
                updated_at_ms: 1,
              },
            ]
          : [],
      connections_disconnect: () => null,
    })
    txDraft = true
    render(
      <ThemeProvider>
        <UiScaleProvider>
          <ConnectionsProvider>
            <ConsolesProvider>
              <CommandPalette onNewConnection={() => {}} onNewConsole={() => {}} canOpenConsole={false} />
              <MarkTransaction />
            </ConsolesProvider>
          </ConnectionsProvider>
        </UiScaleProvider>
      </ThemeProvider>,
    )
    openPalette()
    await userEvent.click(await screen.findByText(`Connect ${sampleConnection.name}`))
    await userEvent.click(await screen.findByRole("button", { name: "mark" }))
    openPalette()
    await userEvent.click(await screen.findByText(`Disconnect ${sampleConnection.name}`))
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("open transaction"))
    expect(calls.some((c) => c.cmd === "connections_disconnect")).toBe(false)
  })

  it("refreshes the schema of a connected connection", async () => {
    installIpc(handlers)
    render(
      <ThemeProvider>
        <UiScaleProvider>
          <ConnectionsProvider>
            <ConsolesProvider>
              <CommandPalette onNewConnection={() => {}} onNewConsole={() => {}} canOpenConsole={false} />
              <EpochProbe />
            </ConsolesProvider>
          </ConnectionsProvider>
        </UiScaleProvider>
      </ThemeProvider>,
    )
    openPalette()
    await userEvent.click(await screen.findByText(`Connect ${sampleConnection.name}`))
    openPalette()
    await userEvent.click(await screen.findByText(`Refresh schema of ${sampleConnection.name}`))
    expect(screen.getByTestId("epoch")).toHaveTextContent("1")
  })
})

function MarkTransaction() {
  const { tabs, setRunState } = useConsoles()
  return <button onClick={() => tabs.forEach((t) => setRunState(t.id, false, "in_transaction"))}>mark</button>
}

function EpochProbe() {
  const { schemaEpoch } = useConnections()
  return <div data-testid="epoch">{schemaEpoch[sampleConnection.id] ?? 0}</div>
}
