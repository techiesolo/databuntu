import { useState } from "react"
import { toast } from "sonner"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"
import type { SslMode } from "@/lib/bindings/SslMode"
import { api, errorMessage } from "@/lib/ipc"
import { useConnections } from "./connections-context"
import { openTransactionTabs, useOptionalConsoles } from "@/features/console/consoles-context"
import {
  isInsecureRemote,
  newConnection,
  sameTarget,
  validateConnection,
  type FieldErrors,
} from "./validation"

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
  initial?: ConnectionConfig
}

const SSL_MODES: { value: SslMode; label: string }[] = [
  { value: "disable", label: "disable — no encryption" },
  { value: "prefer", label: "prefer — encrypt if offered" },
  { value: "require", label: "require — encrypt, do not verify" },
  { value: "verify-full", label: "verify-full — encrypt and verify host" },
]

type TestState =
  { state: "idle" } | { state: "running" } | { state: "ok"; text: string } | { state: "failed"; text: string }

export function ConnectionDialog({ open, onOpenChange, initial }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open && (
        <ConnectionForm key={initial?.id ?? "new"} initial={initial} onDone={() => onOpenChange(false)} />
      )}
    </Dialog>
  )
}

function ConnectionForm({ initial, onDone }: { initial?: ConnectionConfig; onDone: () => void }) {
  const { save, secretStorageAvailable } = useConnections()
  const consoles = useOptionalConsoles()
  const [config, setConfig] = useState<ConnectionConfig>(() => initial ?? newConnection())
  const [password, setPassword] = useState("")
  const [savePassword, setSavePassword] = useState(true)
  const [uri, setUri] = useState("")
  const [errors, setErrors] = useState<FieldErrors>({})
  const [test, setTest] = useState<TestState>({ state: "idle" })
  const [saving, setSaving] = useState(false)

  const update = <K extends keyof ConnectionConfig>(key: K, value: ConnectionConfig[K]) => {
    setConfig((current) => ({ ...current, [key]: value }))
    setErrors((current) => ({ ...current, [key]: undefined }))
  }

  const applyUri = async () => {
    try {
      const parsed = await api.parseUri(uri)
      setConfig((current) => ({
        ...parsed.config,
        id: current.id,
        name: current.name.trim() === "" ? parsed.config.name : current.name,
      }))
      if (parsed.password !== null) setPassword(parsed.password)
      setErrors({})
      setUri("")
    } catch (error) {
      toast.error(`Invalid URI: ${errorMessage(error)}`)
    }
  }

  const validated = () => {
    const found = validateConnection(config)
    setErrors(found)
    return Object.keys(found).length === 0
  }

  const runTest = async () => {
    if (!validated()) return
    setTest({ state: "running" })
    try {
      const info = await api.testConnection(config, password === "" ? null : password)
      setTest({ state: "ok", text: `Connected · PostgreSQL ${info.server_version} · ${info.elapsed_ms} ms` })
    } catch (error) {
      setTest({ state: "failed", text: errorMessage(error) })
    }
  }

  const submit = async (event: React.FormEvent) => {
    event.preventDefault()
    if (!validated()) return
    const pending = initial && !sameTarget(initial, config) ? openTransactionTabs(consoles, config.id) : []
    if (
      pending.length > 0 &&
      !window.confirm(
        "Changing the connection target closes its sessions and rolls back open transactions. Continue?",
      )
    ) {
      return
    }
    setSaving(true)
    try {
      await save(config, password === "" ? null : password, savePassword)
      onDone()
    } catch (error) {
      toast.error(`Could not save connection: ${errorMessage(error)}`)
    } finally {
      setSaving(false)
    }
  }

  return (
    <DialogContent className="sm:max-w-lg">
      <form onSubmit={submit} className="grid gap-3" noValidate>
        <DialogHeader>
          <DialogTitle>{initial ? "Edit connection" : "New PostgreSQL connection"}</DialogTitle>
          <DialogDescription>
            Passwords are stored in the system keyring, never in the config file.
          </DialogDescription>
        </DialogHeader>

        <div className="flex gap-2">
          <Input
            aria-label="Connection URI"
            placeholder="postgres://user:password@host:5432/database"
            value={uri}
            onChange={(e) => setUri(e.target.value)}
          />
          <Button type="button" variant="outline" disabled={uri.trim() === ""} onClick={applyUri}>
            Apply URI
          </Button>
        </div>

        <Field label="Name" error={errors.name}>
          <Input id="name" value={config.name} onChange={(e) => update("name", e.target.value)} />
        </Field>
        <div className="grid grid-cols-[1fr_7rem] gap-2">
          <Field label="Host" error={errors.host}>
            <Input id="host" value={config.host} onChange={(e) => update("host", e.target.value)} />
          </Field>
          <Field label="Port" error={errors.port}>
            <Input
              id="port"
              inputMode="numeric"
              value={Number.isNaN(config.port) ? "" : String(config.port)}
              onChange={(e) => update("port", e.target.value === "" ? Number.NaN : Number(e.target.value))}
            />
          </Field>
        </div>
        <Field label="Database" error={errors.database}>
          <Input id="database" value={config.database} onChange={(e) => update("database", e.target.value)} />
        </Field>
        <div className="grid grid-cols-2 gap-2">
          <Field label="User" error={errors.user}>
            <Input id="user" value={config.user} onChange={(e) => update("user", e.target.value)} />
          </Field>
          <Field label="Password">
            <Input
              id="password"
              type="password"
              autoComplete="off"
              placeholder={initial ? "unchanged" : ""}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </Field>
        </div>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox checked={savePassword} onCheckedChange={(checked) => setSavePassword(checked === true)} />
          Save password in keyring
        </label>
        {!secretStorageAvailable && savePassword && (
          <Alert>
            <AlertDescription>
              No system keyring is available; the password is kept in memory until Databuntu exits.
            </AlertDescription>
          </Alert>
        )}
        <Field label="SSL mode">
          <Select value={config.ssl_mode} onValueChange={(value) => update("ssl_mode", value as SslMode)}>
            <SelectTrigger id="ssl_mode" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {SSL_MODES.map((mode) => (
                <SelectItem key={mode.value} value={mode.value}>
                  {mode.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        {isInsecureRemote(config) && (
          <Alert>
            <AlertDescription>
              Traffic to a remote host may be unencrypted with this SSL mode. Use require or verify-full.
            </AlertDescription>
          </Alert>
        )}

        {test.state !== "idle" && (
          <p
            role="status"
            className={test.state === "failed" ? "text-sm text-destructive" : "text-sm text-muted-foreground"}
          >
            {test.state === "running" ? "Testing…" : test.text}
          </p>
        )}

        <DialogFooter>
          <Button type="button" variant="outline" disabled={test.state === "running"} onClick={runTest}>
            Test
          </Button>
          <Button type="submit" disabled={saving}>
            Save
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  )
}

function Field({ label, error, children }: { label: string; error?: string; children: React.ReactNode }) {
  const id = label.toLowerCase().replace(/\s+/g, "_")
  return (
    <div className="grid gap-1">
      <Label htmlFor={id}>{label}</Label>
      {children}
      {error && (
        <span className="text-xs text-destructive" role="alert">
          {error}
        </span>
      )}
    </div>
  )
}
