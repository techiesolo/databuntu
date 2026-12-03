import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"

export type FieldErrors = Partial<Record<keyof ConnectionConfig, string>>

const MAX_TIMEOUT_S = 300

export function validateConnection(config: ConnectionConfig): FieldErrors {
  const errors: FieldErrors = {}
  for (const field of ["name", "host", "database", "user"] as const) {
    if (config[field].trim() === "") errors[field] = "Required"
  }
  if (!Number.isInteger(config.port) || config.port < 1 || config.port > 65535) {
    errors.port = "Port must be between 1 and 65535"
  }
  if (
    !Number.isInteger(config.connect_timeout_s) ||
    config.connect_timeout_s < 1 ||
    config.connect_timeout_s > MAX_TIMEOUT_S
  ) {
    errors.connect_timeout_s = `Timeout must be between 1 and ${MAX_TIMEOUT_S} seconds`
  }
  return errors
}

export function newConnection(): ConnectionConfig {
  return {
    id: crypto.randomUUID(),
    name: "",
    driver: "postgres",
    host: "localhost",
    port: 5432,
    database: "postgres",
    user: "postgres",
    ssl_mode: "prefer",
    connect_timeout_s: 10,
  }
}

const LOCAL_HOSTS = new Set(["localhost", "127.0.0.1", "::1"])

export function isInsecureRemote(config: ConnectionConfig): boolean {
  const host = config.host.trim()
  if (host === "" || LOCAL_HOSTS.has(host) || host.startsWith("/")) return false
  return config.ssl_mode === "disable" || config.ssl_mode === "prefer"
}

export function sameTarget(a: ConnectionConfig, b: ConnectionConfig): boolean {
  return (
    a.driver === b.driver &&
    a.host === b.host &&
    a.port === b.port &&
    a.database === b.database &&
    a.user === b.user &&
    a.ssl_mode === b.ssl_mode &&
    a.connect_timeout_s === b.connect_timeout_s
  )
}
