import { describe, expect, it } from "vitest"
import { coreError, installIpc } from "@/test/ipc-mock"
import { api, errorMessage, IpcError, needsPassword } from "./ipc"

describe("ipc client", () => {
  it("passes arguments using Tauri's camelCase convention", async () => {
    const calls = installIpc({ connections_save: (args) => args.config })
    await api.saveConnection({} as never, "pw", true)
    expect(calls[0]).toMatchObject({ cmd: "connections_save", args: { password: "pw", savePassword: true } })
  })

  it("turns backend errors into typed IpcError instances", async () => {
    installIpc({
      connections_connect: () => {
        throw coreError("password_required", "password authentication failed")
      },
    })
    const error = await api.connect("id", null).catch((e: unknown) => e)
    expect(error).toBeInstanceOf(IpcError)
    expect((error as IpcError).kind).toBe("password_required")
    expect(needsPassword(error)).toBe(true)
  })

  it("formats plain backend error objects returned as values", () => {
    expect(
      errorMessage({
        kind: "sql",
        message: "null value in column",
        sql: {
          code: "23502",
          message: "null value in column",
          detail: "Failing row",
          hint: null,
          position: null,
        },
      }),
    ).toBe("null value in column — Failing row")
  })

  it("wraps unexpected failures as internal errors", async () => {
    installIpc({
      app_status: () => {
        throw "plain string failure"
      },
    })
    const error = await api.appStatus().catch((e: unknown) => e)
    expect((error as IpcError).kind).toBe("internal")
    expect(errorMessage(error)).toBe("plain string failure")
    expect(needsPassword(error)).toBe(false)
  })
})
