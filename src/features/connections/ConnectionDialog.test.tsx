import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it } from "vitest"
import { ThemeProvider } from "@/components/theme-provider"
import { UiScaleProvider } from "@/components/ui-scale-provider"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import { installIpc, sampleConnection } from "@/test/ipc-mock"
import { ConnectionDialog } from "./ConnectionDialog"
import { ConnectionsProvider } from "./ConnectionsProvider"

function renderDialog(initial?: ConnectionConfig) {
  return render(
    <ThemeProvider>
      <UiScaleProvider>
        <ConnectionsProvider>
          <ConnectionDialog open initial={initial} onOpenChange={() => {}} />
        </ConnectionsProvider>
      </UiScaleProvider>
    </ThemeProvider>,
  )
}

const baseHandlers = {
  connections_list: () => [],
  app_status: () => ({ secret_storage_available: true, connections_file: "/tmp/c.json" }),
}

describe("ConnectionDialog", () => {
  it("blocks saving and shows field errors when required fields are empty", async () => {
    const calls = installIpc({ ...baseHandlers, connections_save: (args) => args.config })
    renderDialog()
    await userEvent.clear(screen.getByLabelText("Host"))
    await userEvent.click(screen.getByRole("button", { name: "Save" }))
    expect(await screen.findAllByRole("alert")).toHaveLength(2)
    expect(calls.some((c) => c.cmd === "connections_save")).toBe(false)
  })

  it("fills the form from a pasted URI using the backend parser", async () => {
    installIpc({
      ...baseHandlers,
      connections_parse_uri: () => ({
        config: {
          ...sampleConnection,
          id: "ignored",
          name: "sales@db",
          host: "db",
          port: 6543,
          database: "sales",
        },
        password: "s3cret",
      }),
    })
    renderDialog()
    await userEvent.type(screen.getByLabelText("Connection URI"), "postgres://alice:s3cret@db:6543/sales")
    await userEvent.click(screen.getByRole("button", { name: "Apply URI" }))
    await waitFor(() => expect(screen.getByLabelText("Host")).toHaveValue("db"))
    expect(screen.getByLabelText("Port")).toHaveValue("6543")
    expect(screen.getByLabelText("Name")).toHaveValue("sales@db")
    expect(screen.getByLabelText("Password")).toHaveValue("s3cret")
  })

  it("saves with the password and keyring choice", async () => {
    const calls = installIpc({ ...baseHandlers, connections_save: (args) => args.config })
    renderDialog()
    await userEvent.type(screen.getByLabelText("Name"), "My DB")
    await userEvent.type(screen.getByLabelText("Password"), "pw")
    await userEvent.click(screen.getByRole("checkbox"))
    await userEvent.click(screen.getByRole("button", { name: "Save" }))
    await waitFor(() => expect(calls.some((c) => c.cmd === "connections_save")).toBe(true))
    const save = calls.find((c) => c.cmd === "connections_save")!
    expect(save.args).toMatchObject({ password: "pw", savePassword: false })
    expect((save.args.config as ConnectionConfig).name).toBe("My DB")
  })

  it("reports the server version or the error from Test", async () => {
    let attempt = 0
    installIpc({
      ...baseHandlers,
      connections_test: () => {
        attempt += 1
        if (attempt === 1) return { server_version: "17.6", elapsed_ms: 12 }
        throw { kind: "auth", message: "password authentication failed", sql: null }
      },
    })
    renderDialog(sampleConnection)
    await userEvent.click(screen.getByRole("button", { name: "Test" }))
    expect(await screen.findByRole("status")).toHaveTextContent("PostgreSQL 17.6 · 12 ms")
    await userEvent.click(screen.getByRole("button", { name: "Test" }))
    expect(await screen.findByRole("status")).toHaveTextContent("password authentication failed")
  })
})
