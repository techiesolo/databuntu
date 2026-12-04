import type { Channel } from "@tauri-apps/api/core"
import { act, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"
import { ThemeProvider } from "@/components/theme-provider"
import { UiScaleProvider } from "@/components/ui-scale-provider"
import type { ConsoleMessage } from "@/lib/bindings/ConsoleMessage"
import type { ConsolePayload } from "@/lib/bindings/ConsolePayload"
import { ConnectionsProvider } from "@/features/connections/ConnectionsProvider"
import { installIpc, sampleConnection, type Handler } from "@/test/ipc-mock"
import { ConsolesProvider } from "./ConsolesProvider"
import { Workspace } from "./Workspace"

vi.mock("@/components/result-grid/ResultGrid", () => ({
  ResultGrid: ({ rowCount, getRow }: { rowCount: number; getRow: (i: number) => unknown[] | undefined }) => (
    <div data-testid="grid">
      {Array.from({ length: rowCount }, (_, i) => (
        <div key={i}>{(getRow(i) ?? []).map((c) => (c === null ? "<null>" : String(c))).join("|")}</div>
      ))}
    </div>
  ),
}))

const TAB = "22222222-2222-4222-8222-222222222222"

function emitter(args: Record<string, unknown>, queryId: string, payloads: ConsolePayload[]) {
  const channel = args.onEvent as Channel<unknown>
  setTimeout(() => {
    payloads.forEach((payload, seq) => {
      const message: ConsoleMessage = { query_id: queryId, seq, payload }
      channel.onmessage(message)
    })
  }, 0)
  return queryId
}

function baseHandlers(sql: string, overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    connections_list: () => [sampleConnection],
    app_status: () => ({
      secret_storage_available: true,
      connections_file: "/tmp/c.json",
      startup_notice: null,
    }),
    connections_connect: () => ({ server_version: "17.6", elapsed_ms: 1 }),
    catalog_completion: () => ({ schemas: [] }),
    console_save_draft: () => null,
    console_list_drafts: () => [
      {
        tab_id: TAB,
        connection_id: sampleConnection.id,
        database: "app",
        title: "console",
        sql,
        updated_at_ms: 1,
      },
    ],
    ...overrides,
  }
}

function renderWorkspace() {
  return render(
    <ThemeProvider>
      <UiScaleProvider>
        <ConnectionsProvider>
          <ConsolesProvider>
            <Workspace />
          </ConsolesProvider>
        </ConnectionsProvider>
      </UiScaleProvider>
    </ThemeProvider>,
  )
}

describe("console workspace", () => {
  it("restores a draft, runs the statement under the cursor and shows its rows", async () => {
    const calls = installIpc(
      baseHandlers("select 1 as a, null as b;\nselect 2;", {
        query_run: (args) =>
          emitter(args, "q1", [
            {
              kind: "event",
              event: {
                type: "columns",
                columns: [
                  { name: "a", type_name: null },
                  { name: "b", type_name: null },
                ],
              },
            },
            { kind: "event", event: { type: "rows", batch: { rows: [["1", null]] } } },
            {
              kind: "event",
              event: { type: "done", done: { returns_rows: true, rows: 1, limited: false, elapsed_ms: 4 } },
            },
            { kind: "finished", status: "ok", tx_status: "idle", elapsed_ms: 5 },
          ]),
      }),
    )
    renderWorkspace()
    expect(await screen.findByRole("tab", { name: /console/ })).toBeInTheDocument()
    await userEvent.click(await screen.findByRole("button", { name: "Run" }))

    expect(await screen.findByText("1|<null>")).toBeInTheDocument()
    expect(screen.getByTestId("statement-log")).toHaveTextContent("1 row in 4 ms")
    expect(screen.getByTestId("run-status")).toHaveTextContent("ok · 5 ms")
    const run = calls.find((c) => c.cmd === "query_run")!
    expect(run.args).toMatchObject({ tabId: TAB, database: "app", sql: "select 1 as a, null as b" })
  })

  it("reports SQL errors and marks an open transaction", async () => {
    installIpc(
      baseHandlers("begin; selec 1", {
        query_run: (args) =>
          emitter(args, "q2", [
            {
              kind: "event",
              event: { type: "done", done: { returns_rows: false, rows: 0, limited: false, elapsed_ms: 1 } },
            },
            {
              kind: "event",
              event: {
                type: "error",
                error: {
                  code: "42601",
                  message: 'syntax error at or near "selec"',
                  detail: null,
                  hint: null,
                  position: 8,
                },
              },
            },
            { kind: "finished", status: "error", tx_status: "failed", elapsed_ms: 2 },
          ]),
      }),
    )
    renderWorkspace()
    await userEvent.click(await screen.findByRole("button", { name: "Run script" }))
    expect(await screen.findByText(/Error 42601/)).toBeInTheDocument()
    expect(await screen.findByText("Transaction failed")).toBeInTheDocument()
  })

  it("stops a running query through the backend", async () => {
    let release: () => void = () => {}
    const calls = installIpc(
      baseHandlers("select pg_sleep(30)", {
        query_run: (args) => {
          const channel = args.onEvent as Channel<unknown>
          release = () =>
            channel.onmessage({
              query_id: "q3",
              seq: 0,
              payload: { kind: "finished", status: "cancelled", tx_status: "idle", elapsed_ms: 300 },
            } satisfies ConsoleMessage)
          return "q3"
        },
        query_cancel: () => {
          setTimeout(() => release(), 0)
          return true
        },
      }),
    )
    renderWorkspace()
    await userEvent.click(await screen.findByRole("button", { name: "Run" }))
    const stop = await screen.findByRole("button", { name: "Stop" })
    await waitFor(() => expect(stop).toBeEnabled())
    await act(async () => {
      await userEvent.click(stop)
    })
    expect(await screen.findByText("cancelled · 300 ms")).toBeInTheDocument()
    expect(calls.find((c) => c.cmd === "query_cancel")?.args).toEqual({ tabId: TAB })
  })

  it("closes a tab through the backend and removes it", async () => {
    const calls = installIpc(baseHandlers("select 1", { console_close: () => null }))
    renderWorkspace()
    await userEvent.click(await screen.findByRole("button", { name: "Close console" }))
    await waitFor(() => expect(screen.queryByRole("tab", { name: /console/ })).not.toBeInTheDocument())
    expect(calls.find((c) => c.cmd === "console_close")?.args).toEqual({ tabId: TAB })
  })
})
