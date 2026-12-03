import { useState } from "react"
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
import type { ConnectionConfig } from "@/lib/bindings/ConnectionConfig"

type Props = {
  connection: ConnectionConfig | null
  error: string | null
  onSubmit: (password: string, remember: boolean) => void
  onCancel: () => void
}

export function PasswordPrompt({ connection, error, onSubmit, onCancel }: Props) {
  return (
    <Dialog open={connection !== null} onOpenChange={(open) => !open && onCancel()}>
      {connection && (
        <PromptForm key={connection.id} connection={connection} error={error} onSubmit={onSubmit} />
      )}
    </Dialog>
  )
}

function PromptForm({
  connection,
  error,
  onSubmit,
}: {
  connection: ConnectionConfig
  error: string | null
  onSubmit: Props["onSubmit"]
}) {
  const [password, setPassword] = useState("")
  const [remember, setRemember] = useState(false)

  return (
    <DialogContent className="sm:max-w-sm">
      <form
        className="grid gap-3"
        onSubmit={(event) => {
          event.preventDefault()
          onSubmit(password, remember)
        }}
      >
        <DialogHeader>
          <DialogTitle>Password for {connection.name}</DialogTitle>
          <DialogDescription>
            {connection.user}@{connection.host}:{connection.port}/{connection.database}
          </DialogDescription>
        </DialogHeader>
        <Input
          aria-label="Password"
          type="password"
          autoFocus
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        <label className="flex items-center gap-2 text-sm">
          <Checkbox checked={remember} onCheckedChange={(checked) => setRemember(checked === true)} />
          Save password in keyring
        </label>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <DialogFooter>
          <Button type="submit">Connect</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  )
}
