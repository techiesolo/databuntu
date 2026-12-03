import { mockIPC } from "@tauri-apps/api/mocks"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import type { CoreError } from "@/lib/bindings/CoreError"

export type Handler = (args: Record<string, unknown>) => unknown

export function coreError(kind: CoreError["kind"], message: string): CoreError {
  return { kind, message, sql: null }
}

export function installIpc(handlers: Record<string, Handler>) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = []
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>
    calls.push({ cmd, args })
    const handler = handlers[cmd]
    if (!handler) throw coreError("internal", `unexpected command ${cmd}`)
    return handler(args)
  })
  return calls
}

export const sampleConnection: ConnectionConfig = {
  id: "11111111-1111-4111-8111-111111111111",
  name: "Local PG",
  driver: "postgres",
  host: "localhost",
  port: 5432,
  database: "app",
  user: "alice",
  ssl_mode: "prefer",
  connect_timeout_s: 10,
}
