import { PostgreSQL, sql, type SQLNamespace } from "@codemirror/lang-sql"
import { setDiagnostics } from "@codemirror/lint"
import { Prec } from "@codemirror/state"
import { EditorView, keymap } from "@codemirror/view"
import CodeMirror from "@uiw/react-codemirror"
import { useEffect, useMemo, useRef } from "react"
import { useTheme } from "@/components/theme-context"

export type RunMode = "statement" | "script"

export type EditorDiagnostic = { from: number; to: number; message: string }

type Props = {
  value: string
  onChange: (value: string) => void
  schema: SQLNamespace
  diagnostic: EditorDiagnostic | null
  onRun: (mode: RunMode, view: EditorView) => void
  onCancel: () => void
  onReady?: (view: EditorView) => void
}

export function SqlEditor({ value, onChange, schema, diagnostic, onRun, onCancel, onReady }: Props) {
  const { resolvedTheme } = useTheme()
  const viewRef = useRef<EditorView | null>(null)
  const handlers = useRef({ onRun, onCancel })

  useEffect(() => {
    handlers.current = { onRun, onCancel }
  }, [onRun, onCancel])

  const extensions = useMemo(
    () => [
      sql({ dialect: PostgreSQL, schema, defaultSchema: "public", upperCaseKeywords: false }),
      Prec.highest(
        // eslint-disable-next-line react-hooks/refs
        keymap.of([
          {
            key: "Mod-Enter",
            run: (view) => {
              handlers.current.onRun("statement", view)
              return true
            },
          },
          {
            key: "Shift-Mod-Enter",
            run: (view) => {
              handlers.current.onRun("script", view)
              return true
            },
          },
          {
            key: "Mod-.",
            run: () => {
              handlers.current.onCancel()
              return true
            },
          },
        ]),
      ),
    ],
    [schema],
  )

  useEffect(() => {
    const view = viewRef.current
    if (!view) return
    const length = view.state.doc.length
    const diagnostics = diagnostic
      ? [
          {
            from: Math.min(diagnostic.from, length),
            to: Math.min(Math.max(diagnostic.to, diagnostic.from + 1), length),
            severity: "error" as const,
            message: diagnostic.message,
          },
        ]
      : []
    view.dispatch(setDiagnostics(view.state, diagnostics))
  }, [diagnostic])

  return (
    <CodeMirror
      className="h-full text-[13px]"
      height="100%"
      value={value}
      theme={resolvedTheme}
      extensions={extensions}
      onChange={onChange}
      onCreateEditor={(view) => {
        viewRef.current = view
        onReady?.(view)
      }}
      basicSetup={{ highlightActiveLine: true, foldGutter: false }}
    />
  )
}
