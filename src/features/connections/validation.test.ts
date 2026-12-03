import { describe, expect, it } from "vitest"
import { isInsecureRemote, newConnection, validateConnection } from "./validation"

describe("validateConnection", () => {
  it("accepts a complete connection", () => {
    expect(validateConnection({ ...newConnection(), name: "local" })).toEqual({})
  })

  it("flags blank required fields", () => {
    const errors = validateConnection({ ...newConnection(), name: " ", host: "", database: "", user: "" })
    expect(Object.keys(errors).sort()).toEqual(["database", "host", "name", "user"])
  })

  it("rejects ports outside 1-65535 and non-integers", () => {
    for (const port of [0, 65536, Number.NaN, 54.5]) {
      expect(validateConnection({ ...newConnection(), name: "x", port }).port).toBeDefined()
    }
    expect(validateConnection({ ...newConnection(), name: "x", port: 65535 }).port).toBeUndefined()
  })

  it("rejects connect timeouts outside 1-300 seconds", () => {
    expect(
      validateConnection({ ...newConnection(), name: "x", connect_timeout_s: 0 }).connect_timeout_s,
    ).toBeDefined()
    expect(
      validateConnection({ ...newConnection(), name: "x", connect_timeout_s: 301 }).connect_timeout_s,
    ).toBeDefined()
  })
})

describe("isInsecureRemote", () => {
  it("warns only for remote hosts without enforced encryption", () => {
    const base = { ...newConnection(), name: "x" }
    expect(isInsecureRemote({ ...base, host: "localhost", ssl_mode: "disable" })).toBe(false)
    expect(isInsecureRemote({ ...base, host: "  ", ssl_mode: "disable" })).toBe(false)
    expect(isInsecureRemote({ ...base, host: "/var/run/postgresql", ssl_mode: "disable" })).toBe(false)
    expect(isInsecureRemote({ ...base, host: "db.example.com", ssl_mode: "prefer" })).toBe(true)
    expect(isInsecureRemote({ ...base, host: "db.example.com", ssl_mode: "require" })).toBe(false)
  })
})
