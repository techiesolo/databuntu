import { Channel, invoke } from "@tauri-apps/api/core"
import type { AppStatus } from "./bindings/AppStatus"
import type { ApplyResult } from "./bindings/ApplyResult"
import type { ColumnValue } from "./bindings/ColumnValue"
import type { PageRequest } from "./bindings/PageRequest"
import type { RowChange } from "./bindings/RowChange"
import type { TableMeta } from "./bindings/TableMeta"
import type { TablePage } from "./bindings/TablePage"
import type { TableRef } from "./bindings/TableRef"
import type { CompletionSnapshot } from "./bindings/CompletionSnapshot"
import type { ConsoleDraft } from "./bindings/ConsoleDraft"
import type { ConsoleMessage } from "./bindings/ConsoleMessage"
import type { HistoryEntry } from "./bindings/HistoryEntry"
import type { ConnectionConfig } from "./bindings/ConnectionConfig"
import type { CoreError } from "./bindings/CoreError"
import type { ErrorKind } from "./bindings/ErrorKind"
import type { MetaNode } from "./bindings/MetaNode"
import type { ParsedConnectionUri } from "./bindings/ParsedConnectionUri"
import type { ServerInfo } from "./bindings/ServerInfo"
import type { SqlErrorInfo } from "./bindings/SqlErrorInfo"

export class IpcError extends Error {
  readonly kind: ErrorKind
  readonly sql: SqlErrorInfo | null

  constructor(error: CoreError) {
    super(error.message)
    this.name = "IpcError"
    this.kind = error.kind
    this.sql = error.sql
  }
}

function isCoreError(value: unknown): value is CoreError {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as CoreError).kind === "string" &&
    typeof (value as CoreError).message === "string"
  )
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (error) {
    if (isCoreError(error)) throw new IpcError(error)
    throw new IpcError({ kind: "internal", message: String(error), sql: null })
  }
}

export const api = {
  appStatus: () => call<AppStatus>("app_status"),
  listConnections: () => call<ConnectionConfig[]>("connections_list"),
  parseUri: (uri: string) => call<ParsedConnectionUri>("connections_parse_uri", { uri }),
  saveConnection: (config: ConnectionConfig, password: string | null, savePassword: boolean) =>
    call<ConnectionConfig>("connections_save", { config, password, savePassword }),
  deleteConnection: (id: string) => call<void>("connections_delete", { id }),
  testConnection: (config: ConnectionConfig, password: string | null) =>
    call<ServerInfo>("connections_test", { config, password }),
  connect: (id: string, password: string | null) => call<ServerInfo>("connections_connect", { id, password }),
  disconnect: (id: string) => call<void>("connections_disconnect", { id }),
  catalogChildren: (id: string, path: string[]) => call<MetaNode[]>("catalog_children", { id, path }),
  completion: (id: string, database: string) =>
    call<CompletionSnapshot>("catalog_completion", { id, database }),
  runQuery: (request: RunQuery, onMessage: (message: ConsoleMessage) => void) => {
    const channel = new Channel<unknown>()
    channel.onmessage = (data) => onMessage(decodeMessage(data))
    return call<string>("query_run", { ...request, onEvent: channel })
  },
  cancelQuery: (tabId: string) => call<boolean>("query_cancel", { tabId }),
  closeConsole: (tabId: string) => call<void>("console_close", { tabId }),
  saveDraft: (draft: ConsoleDraft) => call<void>("console_save_draft", { draft }),
  listDrafts: () => call<ConsoleDraft[]>("console_list_drafts"),
  history: (filter: string, limit: number) => call<HistoryEntry[]>("history_list", { filter, limit }),
  clearHistory: () => call<void>("history_clear"),
  tableMeta: (target: TableTarget) => call<TableMeta>("table_meta", target),
  tablePage: (tabId: string, target: TableTarget, request: PageRequest) =>
    call<TablePage>("table_page", { tabId, ...target, request }),
  tableCell: (tabId: string, target: TableTarget, key: ColumnValue[], column: string) =>
    call<string | null>("table_cell", { tabId, ...target, key, column }),
  tableCancel: (tabId: string) => call<boolean>("table_cancel", { tabId }),
  tablePreview: (target: TableTarget, changes: RowChange[]) =>
    call<string>("table_preview", { ...target, changes }),
  tableApply: (target: TableTarget, changes: RowChange[]) =>
    call<ApplyResult>("table_apply", { ...target, changes }),
}

export type TableTarget = { id: string; database: string; table: TableRef }

export type RunQuery = {
  tabId: string
  connectionId: string
  database: string
  sql: string
  maxRows: number | null
}

const decoder = new TextDecoder()

export function decodeMessage(data: unknown): ConsoleMessage {
  if (data instanceof ArrayBuffer) return JSON.parse(decoder.decode(data)) as ConsoleMessage
  if (ArrayBuffer.isView(data)) return JSON.parse(decoder.decode(data)) as ConsoleMessage
  if (Array.isArray(data))
    return JSON.parse(decoder.decode(new Uint8Array(data as number[]))) as ConsoleMessage
  return data as ConsoleMessage
}

export type Api = typeof api

export function errorMessage(error: unknown): string {
  if (error instanceof IpcError || isCoreError(error)) {
    const detail = error.sql?.detail ? ` — ${error.sql.detail}` : ""
    return `${error.message}${detail}`
  }
  return error instanceof Error ? error.message : String(error)
}

export function needsPassword(error: unknown): boolean {
  return error instanceof IpcError && (error.kind === "password_required" || error.kind === "auth")
}
