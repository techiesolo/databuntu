import type { DataEditorProps, GridCell } from "@glideapps/glide-data-grid"
import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"
import { ThemeProvider } from "@/components/theme-provider"
import { UiScaleProvider } from "@/components/ui-scale-provider"
import { Toaster } from "@/components/ui/sonner"
import type { TableMeta } from "@/lib/bindings/TableMeta"
import { ConnectionsProvider } from "@/features/connections/ConnectionsProvider"
import { ConsolesProvider } from "@/features/console/ConsolesProvider"
import { installIpc, sampleConnection, type Handler } from "@/test/ipc-mock"
import { TableDataTab } from "./TableDataTab"

vi.mock("@glideapps/glide-data-grid", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@glideapps/glide-data-grid")>()
  const { CompactSelection, GridCellKind } = actual
  const { useEffect } = await import("react")
  return {
    ...actual,
    DataEditor: (props: DataEditorProps) => <StubGrid {...props} />,
  }

  function StubGrid(props: DataEditorProps) {
    useEffect(() => {
      props.onVisibleRegionChanged?.(
        { x: 0, y: 0, width: props.columns.length, height: props.rows },
        0,
        0,
        {} as never,
      )
    })
    return (
      <table data-testid="grid">
        <thead>
          <tr>
            {props.columns.map((column, col) => (
              <th
                key={col}
                onClick={(event) => props.onHeaderClicked?.(col, { shiftKey: event.shiftKey } as never)}
              >
                {column.title}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: props.rows }, (_, row) => (
            <tr key={row}>
              {props.columns.map((_, col) => {
                const cell = props.getCellContent([col, row]) as GridCell & {
                  data?: string
                  displayData?: string
                }
                return (
                  <td
                    key={col}
                    data-testid={`cell-${row}-${col}`}
                    onClick={() =>
                      props.onGridSelectionChange?.({
                        current: {
                          cell: [col, row],
                          range: { x: col, y: row, width: 1, height: 1 },
                          rangeStack: [],
                        },
                        rows: CompactSelection.empty(),
                        columns: CompactSelection.empty(),
                      })
                    }
                    onDoubleClick={() => {
                      if (!cell.allowOverlay) return
                      const value = window.prompt("value")
                      if (value !== null)
                        props.onCellEdited?.([col, row], {
                          kind: GridCellKind.Text,
                          data: value,
                          displayData: value,
                          allowOverlay: true,
                        })
                    }}
                  >
                    {cell.displayData}
                  </td>
                )
              })}
            </tr>
          ))}
        </tbody>
      </table>
    )
  }
})

const editableMeta: TableMeta = {
  kind: "table",
  key: ["id"],
  columns: [
    { name: "id", type_name: "bigint", nullable: false, has_default: true, generated: true },
    { name: "name", type_name: "text", nullable: true, has_default: false, generated: false },
  ],
}

function handlers(meta: TableMeta, overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    connections_list: () => [sampleConnection],
    app_status: () => ({
      secret_storage_available: true,
      connections_file: "/tmp/c.json",
      startup_notice: null,
    }),
    console_list_drafts: () => [],
    table_meta: () => meta,
    table_page: () => ({
      columns: ["id", "name"],
      rows: [
        ["1", "alice"],
        ["2", null],
      ],
    }),
    ...overrides,
  }
}

const tab = {
  id: "t1",
  kind: "table" as const,
  table: { schema: "app", table: "users" },
  dirty: false,
  connectionId: sampleConnection.id,
  database: "app",
  title: "app.users",
  sql: "",
  running: false,
  txStatus: null,
}

function renderTab() {
  return render(
    <ThemeProvider>
      <UiScaleProvider>
        <ConnectionsProvider>
          <ConsolesProvider>
            <TableDataTab tab={tab} table={tab.table} />
            <Toaster />
          </ConsolesProvider>
        </ConnectionsProvider>
      </UiScaleProvider>
    </ThemeProvider>,
  )
}

describe("TableDataTab", () => {
  it("loads rows, shows NULLs and re-sorts through the backend when a header is clicked", async () => {
    const calls = installIpc(handlers(editableMeta))
    renderTab()
    expect(await screen.findByText("alice")).toBeInTheDocument()
    expect(screen.getByTestId("cell-1-1")).toHaveTextContent("<null>")
    await userEvent.click(screen.getByText("name"))
    await waitFor(() =>
      expect(calls.filter((c) => c.cmd === "table_page").at(-1)?.args).toMatchObject({
        request: { order: [{ column: "name", descending: false }], offset: 0 },
      }),
    )
    expect(screen.getByText("name ↑")).toBeInTheDocument()
  })

  it("collects edits, previews them and submits one change set", async () => {
    vi.spyOn(window, "prompt").mockReturnValue("alicia")
    const calls = installIpc(
      handlers(editableMeta, {
        table_preview: () => "update ...;",
        table_apply: () => ({ outcome: "applied", affected: 2 }),
      }),
    )
    renderTab()
    await userEvent.dblClick(await screen.findByTestId("cell-0-1"))
    await userEvent.click(screen.getByTestId("cell-1-1"))
    await userEvent.click(screen.getByRole("button", { name: "Delete row" }))
    expect(screen.getByText("2 pending")).toBeInTheDocument()

    await userEvent.click(screen.getByRole("button", { name: "Preview" }))
    expect(await screen.findByText("update ...;")).toBeInTheDocument()
    await userEvent.click(screen.getAllByRole("button", { name: "Submit" }).at(-1)!)
    await waitFor(() => expect(calls.some((c) => c.cmd === "table_apply")).toBe(true))
    expect(calls.find((c) => c.cmd === "table_apply")?.args.changes).toEqual([
      { op: "delete", key: [{ column: "id", value: "2" }] },
      { op: "update", key: [{ column: "id", value: "1" }], set: [{ column: "name", value: "alicia" }] },
    ])
    await waitFor(() => expect(screen.queryByText("2 pending")).not.toBeInTheDocument())
  })

  it("keeps changes when the backend rejects the set", async () => {
    vi.spyOn(window, "prompt").mockReturnValue("x")
    installIpc(
      handlers(editableMeta, {
        table_apply: () => ({
          outcome: "rejected",
          index: 0,
          error: {
            kind: "conflict",
            message: "the row was changed or deleted by another session",
            sql: null,
          },
        }),
      }),
    )
    renderTab()
    await userEvent.dblClick(await screen.findByTestId("cell-0-1"))
    await userEvent.click(screen.getAllByRole("button", { name: "Submit" })[0])
    expect(await screen.findByText("1 pending")).toBeInTheDocument()
  })

  it("loads further pages while scrolling and stops at a short page", async () => {
    const full = Array.from({ length: 500 }, (_, i) => [String(i + 1), `row ${i + 1}`])
    const calls = installIpc(
      handlers(editableMeta, {
        table_page: (args) => {
          const offset = (args.request as { offset: number }).offset
          return { columns: ["id", "name"], rows: offset === 0 ? full : [["501", "last"]] }
        },
      }),
    )
    renderTab()
    expect(await screen.findByText("last")).toBeInTheDocument()
    expect(screen.getByText(/501 rows/)).toBeInTheDocument()
    const offsets = calls
      .filter((c) => c.cmd === "table_page")
      .map((c) => (c.args.request as { offset: number }).offset)
    expect(offsets).toEqual([0, 500])
  })

  it("reloads the table definition when the server returns different columns", async () => {
    let pages = 0
    const calls = installIpc(
      handlers(editableMeta, {
        table_page: () => {
          pages += 1
          return pages === 1
            ? { columns: ["id", "dropped", "name"], rows: [["1", "x", "alice"]] }
            : { columns: ["id", "name"], rows: [["1", "alice"]] }
        },
      }),
    )
    renderTab()
    expect(await screen.findByText("alice")).toBeInTheDocument()
    expect(calls.filter((c) => c.cmd === "table_meta")).toHaveLength(2)
  })

  it("names the rejected row and keeps deleted rows from being edited", async () => {
    installIpc(
      handlers(editableMeta, {
        table_apply: () => ({
          outcome: "rejected",
          index: 0,
          error: {
            kind: "conflict",
            message: "the row was changed or deleted by another session",
            sql: null,
          },
        }),
      }),
    )
    renderTab()
    await userEvent.click(await screen.findByTestId("cell-1-1"))
    await userEvent.click(screen.getByRole("button", { name: "Delete row" }))
    expect(screen.getByRole("button", { name: "Set NULL" })).toBeDisabled()
    await userEvent.click(screen.getAllByRole("button", { name: "Submit" })[0])
    expect(await screen.findByText(/id=2 failed: the row was changed/)).toBeInTheDocument()
  })

  it("is read-only without a key and refuses edits", async () => {
    const prompt = vi.spyOn(window, "prompt").mockReturnValue("x")
    installIpc(handlers({ ...editableMeta, key: null }))
    renderTab()
    expect(await screen.findByText(/Read-only: the table has no primary key/)).toBeInTheDocument()
    await userEvent.dblClick(await screen.findByTestId("cell-0-1"))
    expect(prompt).not.toHaveBeenCalled()
    expect(screen.getByRole("button", { name: "Add row" })).toBeDisabled()
  })
})
