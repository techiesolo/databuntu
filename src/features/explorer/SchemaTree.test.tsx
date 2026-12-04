import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it } from "vitest"
import { ThemeProvider } from "@/components/theme-provider"
import { UiScaleProvider } from "@/components/ui-scale-provider"
import type { MetaNode } from "@/lib/bindings/MetaNode"
import { useConnections } from "@/features/connections/connections-context"
import { ConnectionsProvider } from "@/features/connections/ConnectionsProvider"
import { coreError, installIpc, sampleConnection, type Handler } from "@/test/ipc-mock"
import { SchemaTree } from "./SchemaTree"

const meta = (
  path: string[],
  kind: MetaNode["kind"],
  hasChildren = true,
  detail: string | null = null,
): MetaNode => ({
  path,
  kind,
  name: path[path.length - 1],
  detail,
  has_children: hasChildren,
})

const catalog: Record<string, MetaNode[]> = {
  "[]": [meta(["app"], "database"), meta(["postgres"], "database")],
  '["app"]': [meta(["app", "public"], "schema"), meta(["app", "Reporting"], "schema")],
  '["app","public"]': [meta(["app", "public", "tables"], "group", true, "2")],
}

function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    connections_list: () => [sampleConnection],
    app_status: () => ({ secret_storage_available: true, connections_file: "/tmp/c.json" }),
    connections_connect: () => ({ server_version: "17.6", elapsed_ms: 3 }),
    catalog_children: (args) => {
      const nodes = catalog[JSON.stringify(args.path)]
      if (!nodes) throw coreError("not_found", "unknown path")
      return nodes
    },
    ...overrides,
  }
}

function renderTree(rootPx?: number) {
  return render(
    <ThemeProvider>
      <UiScaleProvider rootPx={rootPx}>
        <ConnectionsProvider>
          <SchemaTree onEditConnection={() => {}} />
        </ConnectionsProvider>
      </UiScaleProvider>
    </ThemeProvider>,
  )
}

const item = (name: string) => screen.findByText(name, { selector: "[role=treeitem] span" })

describe("SchemaTree", () => {
  it("connects on expand and lists databases, then schemas lazily", async () => {
    const calls = installIpc(handlers())
    renderTree()
    await userEvent.dblClick(await item("Local PG"))
    expect(await item("app")).toBeInTheDocument()
    expect(await item("postgres")).toBeInTheDocument()
    expect(calls.filter((c) => c.cmd === "connections_connect")).toHaveLength(1)

    await userEvent.dblClick(await item("app"))
    expect(await item("Reporting")).toBeInTheDocument()
    const requested = calls.filter((c) => c.cmd === "catalog_children").map((c) => c.args.path)
    expect(requested).toEqual([[], ["app"]])
  })

  it.each([
    [16, "28px", "6px", "22px"],
    [24, "42px", "9px", "33px"],
  ])(
    "sizes rows and indentation from the UI scale (root %ipx)",
    async (rootPx, height, rootIndent, childIndent) => {
      installIpc(handlers())
      renderTree(rootPx)
      await userEvent.dblClick(await item("Local PG"))
      const connection = (await item("Local PG")).closest<HTMLElement>("[role=treeitem]")!
      const database = (await item("app")).closest<HTMLElement>("[role=treeitem]")!
      expect(connection.style.height).toBe(height)
      expect(connection.style.paddingLeft).toBe(rootIndent)
      expect(database.style.paddingLeft).toBe(childIndent)
      expect(database.style.top).toBe(height)
    },
  )

  it("re-measures row positions when the UI scale changes on a mounted tree", async () => {
    installIpc(handlers())
    const tree = (rootPx: number) => (
      <ThemeProvider>
        <UiScaleProvider rootPx={rootPx}>
          <ConnectionsProvider>
            <SchemaTree onEditConnection={() => {}} />
          </ConnectionsProvider>
        </UiScaleProvider>
      </ThemeProvider>
    )
    const { rerender } = render(tree(16))
    await userEvent.dblClick(await item("Local PG"))
    const database = () =>
      screen.getByText("app", { selector: "[role=treeitem] span" }).closest<HTMLElement>("[role=treeitem]")!
    await item("app")
    expect(database().style.top).toBe("28px")

    rerender(tree(24))
    await waitFor(() => expect(database().style.top).toBe("42px"))
    expect(database().style.height).toBe("42px")
  })

  it("prompts for a password when the server requires one and retries with it", async () => {
    let attempts = 0
    const calls = installIpc(
      handlers({
        connections_connect: (args) => {
          attempts += 1
          if (args.password !== "pw") throw coreError("password_required", "password missing")
          return { server_version: "17.6", elapsed_ms: 3 }
        },
      }),
    )
    renderTree()
    await userEvent.dblClick(await item("Local PG"))
    const password = await screen.findByLabelText("Password")
    await userEvent.type(password, "wrong")
    await userEvent.click(screen.getByRole("button", { name: "Connect" }))
    expect(await screen.findByText("password missing")).toBeInTheDocument()

    await userEvent.clear(screen.getByLabelText("Password"))
    await userEvent.type(screen.getByLabelText("Password"), "pw")
    await userEvent.click(screen.getByRole("button", { name: "Connect" }))
    expect(await item("app")).toBeInTheDocument()
    expect(attempts).toBe(3)
    expect(calls.some((c) => c.cmd === "connections_save")).toBe(false)
    await waitFor(() => expect(screen.queryByLabelText("Password")).not.toBeInTheDocument())
  })

  it("explains auth failures and saves a remembered password only after it works", async () => {
    const calls = installIpc(
      handlers({
        connections_connect: (args) => {
          if (args.password !== "right") throw coreError("auth", 'no pg_hba.conf entry for host "10.0.0.5"')
          return { server_version: "17.6", elapsed_ms: 3 }
        },
        connections_save: (args) => args.config,
      }),
    )
    renderTree()
    await userEvent.dblClick(await item("Local PG"))
    expect(await screen.findByText(/no pg_hba.conf entry/)).toBeInTheDocument()

    await userEvent.type(screen.getByLabelText("Password"), "typo")
    await userEvent.click(screen.getByRole("checkbox"))
    await userEvent.click(screen.getByRole("button", { name: "Connect" }))
    await screen.findByText(/no pg_hba.conf entry/)
    expect(calls.some((c) => c.cmd === "connections_save")).toBe(false)

    await userEvent.clear(screen.getByLabelText("Password"))
    await userEvent.type(screen.getByLabelText("Password"), "right")
    await userEvent.click(screen.getByRole("button", { name: "Connect" }))
    await waitFor(() => expect(calls.some((c) => c.cmd === "connections_save")).toBe(true))
    const save = calls.find((c) => c.cmd === "connections_save")!
    expect(save.args).toMatchObject({ password: "right", savePassword: true })
    const connectIndex = calls.findLastIndex((c) => c.cmd === "connections_connect")
    expect(calls.indexOf(save)).toBeGreaterThan(connectIndex)
  })

  it("reloads an expanded connection when its schema is refreshed", async () => {
    const calls = installIpc(handlers())
    render(
      <ThemeProvider>
        <UiScaleProvider>
          <ConnectionsProvider>
            <SchemaTree onEditConnection={() => {}} />
            <RefreshButton />
          </ConnectionsProvider>
        </UiScaleProvider>
      </ThemeProvider>,
    )
    await userEvent.dblClick(await item("Local PG"))
    await userEvent.dblClick(await item("app"))
    await item("Reporting")
    const before = calls.filter((c) => c.cmd === "catalog_children").length
    await userEvent.click(screen.getByRole("button", { name: "refresh" }))
    await waitFor(() => expect(screen.queryByText("Reporting")).not.toBeInTheDocument())
    await waitFor(() => expect(calls.filter((c) => c.cmd === "catalog_children").length).toBe(before + 1))
    expect(calls.at(-1)?.args.path).toEqual([])
  })

  it("shows a catalog error inline under the node", async () => {
    installIpc(handlers())
    renderTree()
    await userEvent.dblClick(await item("Local PG"))
    await userEvent.dblClick(await item("postgres"))
    expect(await screen.findByText("unknown path")).toBeInTheDocument()
  })

  it("supports keyboard navigation and expansion", async () => {
    installIpc(handlers())
    renderTree()
    const tree = screen.getByRole("tree")
    await item("Local PG")
    fireEvent.keyDown(tree, { key: "ArrowDown" })
    fireEvent.keyDown(tree, { key: "ArrowRight" })
    expect(await item("app")).toBeInTheDocument()
    fireEvent.keyDown(tree, { key: "ArrowDown" })
    fireEvent.keyDown(tree, { key: "ArrowRight" })
    expect(await item("public")).toBeInTheDocument()
    const selected = screen.getAllByRole("treeitem").find((el) => el.getAttribute("aria-selected") === "true")
    expect(selected).toHaveTextContent("app")
    fireEvent.keyDown(tree, { key: "ArrowLeft" })
    await waitFor(() => expect(screen.queryByText("public")).not.toBeInTheDocument())
  })

  it("filters loaded objects by name", async () => {
    installIpc(handlers())
    renderTree()
    await userEvent.dblClick(await item("Local PG"))
    await userEvent.dblClick(await item("app"))
    await item("Reporting")
    await userEvent.type(screen.getByLabelText("Filter schema tree"), "report")
    await waitFor(() => expect(screen.queryByText("public")).not.toBeInTheDocument())
    expect(screen.getByText("Reporting")).toBeInTheDocument()
    expect(screen.queryByText("postgres")).not.toBeInTheDocument()
  })
})

function RefreshButton() {
  const { refreshSchema } = useConnections()
  return <button onClick={() => refreshSchema(sampleConnection.id)}>refresh</button>
}
