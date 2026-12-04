import "@glideapps/glide-data-grid/dist/index.css"
import {
  CompactSelection,
  DataEditor,
  GridCellKind,
  type EditableGridCell,
  type GridCell,
  type GridColumn,
  type GridSelection,
  type Item,
  type Rectangle,
  type Theme,
} from "@glideapps/glide-data-grid"
import { useCallback, useEffect, useMemo, useRef, useState } from "react"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { useTheme } from "@/components/theme-context"
import { gridTheme } from "@/components/result-grid/grid-theme"
import { useUiScale } from "@/components/ui-scale-context"
import type { Cell } from "@/lib/bindings/Cell"
import type { SortKey } from "@/lib/bindings/SortKey"
import type { TableMeta } from "@/lib/bindings/TableMeta"
import type { TableRef } from "@/lib/bindings/TableRef"
import { api, errorMessage, type TableTarget } from "@/lib/ipc"
import { useConsoles, type ConsoleTabInfo } from "@/features/console/consoles-context"
import { cellText } from "@/features/console/results"
import {
  addInsert,
  changeTargets,
  editInsert,
  editRow,
  emptyChangeSet,
  isDeleted,
  keyString,
  pendingCount,
  pendingValue,
  removeInsert,
  rowKey,
  toChanges,
  toggleDelete,
  type ChangeSet,
  type Value,
} from "./change-set"

export const PAGE_SIZE = 500
export const MAX_LOADED_ROWS = 100_000

type Rows = { cells: Cell[][]; complete: boolean; loading: boolean; error: string | null }
type ValueDialog = { row: number; column: number; text: string; loading: boolean }

const emptySelection: GridSelection = {
  columns: CompactSelection.empty(),
  rows: CompactSelection.empty(),
}

const EDITED = { bgCell: "rgba(245, 158, 11, 0.22)" }
const DELETED = { bgCell: "rgba(239, 68, 68, 0.22)" }
const INSERTED = { bgCell: "rgba(16, 185, 129, 0.18)" }

export function TableDataTab({ tab, table }: { tab: ConsoleTabInfo; table: TableRef }) {
  const { setDirty } = useConsoles()
  const { resolvedTheme } = useTheme()
  const { factor, px } = useUiScale()
  const target = useMemo<TableTarget>(
    () => ({ id: tab.connectionId, database: tab.database, table }),
    [tab.connectionId, tab.database, table],
  )
  const [meta, setMeta] = useState<TableMeta | null>(null)
  const [metaError, setMetaError] = useState<string | null>(null)
  const [rows, setRows] = useState<Rows>({ cells: [], complete: false, loading: false, error: null })
  const [filterDraft, setFilterDraft] = useState("")
  const [filter, setFilter] = useState<string | null>(null)
  const [order, setOrder] = useState<SortKey[]>([])
  const [changes, setChanges] = useState<ChangeSet>(emptyChangeSet)
  const [selection, setSelection] = useState<GridSelection>(emptySelection)
  const [preview, setPreview] = useState<string | null>(null)
  const [valueDialog, setValueDialog] = useState<ValueDialog | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const [theme, setTheme] = useState<Partial<Theme>>(() => gridTheme(factor))
  const [reloads, setReloads] = useState(0)
  const generation = useRef(0)
  const loaded = useRef(0)
  const inFlight = useRef(false)

  useEffect(() => {
    const frame = requestAnimationFrame(() => setTheme(gridTheme(factor)))
    return () => cancelAnimationFrame(frame)
  }, [resolvedTheme, factor])

  const pending = pendingCount(changes)
  useEffect(() => {
    setDirty(tab.id, pending > 0)
  }, [pending, setDirty, tab.id])

  const reloadMeta = useCallback(async () => {
    try {
      const loaded = await api.tableMeta(target)
      setChanges(emptyChangeSet)
      setMeta(loaded)
      setReloads((n) => n + 1)
    } catch (error) {
      setMetaError(errorMessage(error))
    }
  }, [target])

  useEffect(() => {
    const frame = requestAnimationFrame(() => void reloadMeta())
    return () => cancelAnimationFrame(frame)
  }, [reloadMeta])

  const loadMore = useCallback(
    async (reset: boolean, limit = PAGE_SIZE) => {
      if (!reset && inFlight.current) return
      inFlight.current = true
      const run = reset ? ++generation.current : generation.current
      const offset = reset ? 0 : loaded.current
      setRows((current) =>
        reset
          ? { cells: [], complete: false, loading: true, error: null }
          : { ...current, loading: true, error: null },
      )
      try {
        const page = await api.tablePage(tab.id, target, { filter, order, offset, limit })
        if (run !== generation.current) return
        const expected = meta?.columns.map((c) => c.name) ?? []
        if (page.columns.join("\u0000") !== expected.join("\u0000")) {
          generation.current += 1
          toast.warning(`${tab.title} changed structure; reloading it and discarding pending changes.`)
          await reloadMeta()
          return
        }
        loaded.current = offset + page.rows.length
        setRows((current) => {
          const cells = reset ? page.rows : [...current.cells, ...page.rows]
          return {
            cells,
            complete: page.rows.length < limit || cells.length >= MAX_LOADED_ROWS,
            loading: false,
            error: null,
          }
        })
      } catch (error) {
        if (run !== generation.current) return
        setRows((current) => ({ ...current, loading: false, error: errorMessage(error), complete: true }))
      } finally {
        if (run === generation.current) inFlight.current = false
      }
    },
    [filter, order, target, tab.id, tab.title, meta, reloadMeta],
  )

  useEffect(() => {
    if (!meta) return
    const frame = requestAnimationFrame(() => void loadMore(true))
    return () => cancelAnimationFrame(frame)
  }, [meta, loadMore, reloads])

  const editable = meta !== null && meta.kind === "table" && meta.key !== null
  const loadedCount = rows.cells.length
  const rowCount = loadedCount + changes.inserts.length

  const columns = useMemo<GridColumn[]>(
    () =>
      (meta?.columns ?? []).map((column) => {
        const sort = order.findIndex((o) => o.column === column.name)
        const arrow = sort < 0 ? "" : order[sort].descending ? " ↓" : " ↑"
        return {
          id: column.name,
          title: `${column.name}${arrow}`,
          width: Math.min(px(360), Math.max(px(100), (column.name.length * 9 + 40) * factor)),
        }
      }),
    [meta, order, factor, px],
  )

  const getCellContent = useCallback(
    ([col, row]: Item): GridCell => {
      const column = meta?.columns[col]
      if (!meta || !column) return { kind: GridCellKind.Loading, allowOverlay: false }
      if (row >= loadedCount) {
        const insert = changes.inserts[row - loadedCount]
        const value = insert?.values.get(column.name)
        const placeholder = column.generated || column.has_default ? "<default>" : ""
        const set = insert?.values.has(column.name) ?? false
        return {
          kind: GridCellKind.Text,
          data: value ?? "",
          displayData: set ? (value ?? "<null>") : placeholder,
          allowOverlay: !column.generated && !submitting,
          readonly: column.generated || submitting,
          themeOverride: INSERTED,
        }
      }
      const cells = rows.cells[row]
      const key = rowKey(meta, cells)
      const id = key ? keyString(key) : null
      const deleted = id !== null && changes.deletes.has(id)
      const update = id !== null ? changes.updates.get(id) : undefined
      const edited = update?.values.has(column.name) ?? false
      const raw = cells[col]
      const value: Value | undefined = edited ? (update?.values.get(column.name) ?? null) : undefined
      const truncated = raw !== null && typeof raw === "object"
      const shown = edited ? value : raw
      const text =
        shown === null || shown === undefined ? "" : typeof shown === "string" ? shown : cellText(shown)
      const canEdit = editable && !submitting && !column.generated && !truncated && !deleted
      return {
        kind: GridCellKind.Text,
        data: text,
        displayData: shown === null ? "<null>" : text,
        allowOverlay: canEdit,
        readonly: !canEdit,
        themeOverride: deleted
          ? DELETED
          : edited
            ? EDITED
            : shown === null
              ? { textDark: theme.textLight }
              : undefined,
      }
    },
    [meta, loadedCount, changes, rows.cells, editable, submitting, theme],
  )

  const setValue = useCallback(
    (row: number, col: number, value: Value) => {
      const column = meta?.columns[col]
      if (!meta || !column || column.generated || submitting) return
      if (row >= loadedCount) {
        const insert = changes.inserts[row - loadedCount]
        if (insert) setChanges((current) => editInsert(current, insert.id, column.name, value))
        return
      }
      const cells = rows.cells[row]
      if (cells) setChanges((current) => editRow(current, meta, cells, column.name, value))
    },
    [meta, loadedCount, changes.inserts, rows.cells, submitting],
  )

  const onCellEdited = useCallback(
    ([col, row]: Item, cell: EditableGridCell) => {
      if (cell.kind === GridCellKind.Text) setValue(row, col, cell.data)
    },
    [setValue],
  )

  const onHeaderClicked = useCallback(
    (col: number, event: { shiftKey: boolean }) => {
      const column = meta?.columns[col]
      if (!column) return
      setOrder((current) => {
        const existing = current.find((o) => o.column === column.name)
        const next: SortKey | null = !existing
          ? { column: column.name, descending: false }
          : existing.descending
            ? null
            : { column: column.name, descending: true }
        const others = event.shiftKey ? current.filter((o) => o.column !== column.name) : []
        return next ? [...others, next] : others
      })
    },
    [meta],
  )

  const onVisibleRegionChanged = useCallback(
    (range: Rectangle) => {
      if (loadedCount > 0 && !rows.loading && !rows.complete && range.y + range.height >= loadedCount - 50) {
        void loadMore(false)
      }
    },
    [rows.loading, rows.complete, loadedCount, loadMore],
  )

  const current = selection.current?.cell
  const selectedRows = useMemo(() => {
    const picked = selection.rows.toArray()
    if (picked.length > 0) return picked
    return current ? [current[1]] : []
  }, [selection.rows, current])

  const deleteSelected = () => {
    if (!meta) return
    let next = changes
    for (const row of [...selectedRows].sort((a, b) => b - a)) {
      if (row >= loadedCount) {
        const insert = changes.inserts[row - loadedCount]
        if (insert) next = removeInsert(next, insert.id)
      } else if (rows.cells[row]) {
        next = toggleDelete(next, meta, rows.cells[row])
      }
    }
    setChanges(next)
  }

  const openValue = async () => {
    if (!meta || !current) return
    const [col, row] = current
    const cells = rows.cells[row]
    const raw = cells?.[col]
    if (!cells || raw === undefined) return
    const pending = pendingValue(changes, meta, cells, meta.columns[col].name)
    if (pending !== undefined || raw === null || typeof raw === "string") {
      setValueDialog({
        row,
        column: col,
        text: pending ?? (typeof raw === "string" ? raw : ""),
        loading: false,
      })
      return
    }
    const key = rowKey(meta, cells)
    if (!key) return
    setValueDialog({ row, column: col, text: "", loading: true })
    try {
      const full = await api.tableCell(tab.id, target, key, meta.columns[col].name)
      setValueDialog({ row, column: col, text: full ?? "", loading: false })
    } catch (error) {
      setValueDialog(null)
      toast.error(errorMessage(error))
    }
  }

  const showPreview = async () => {
    try {
      setPreview(await api.tablePreview(target, toChanges(changes)))
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const locateRejected = (index: number, message: string) => {
    if (!meta) return
    const targetChange = changeTargets(changes)[index]
    let row = -1
    let label = `change ${index + 1}`
    if (targetChange?.kind === "row") {
      const wanted = keyString(targetChange.key)
      row = rows.cells.findIndex((cells) => {
        const key = rowKey(meta, cells)
        return key !== null && keyString(key) === wanted
      })
      label = targetChange.key.map((k) => `${k.column}=${k.value}`).join(", ")
    } else if (targetChange?.kind === "insert") {
      row = loadedCount + changes.inserts.findIndex((i) => i.id === targetChange.id)
      label = "new row"
    }
    if (row >= 0) {
      setSelection({
        current: { cell: [0, row], range: { x: 0, y: row, width: 1, height: 1 }, rangeStack: [] },
        rows: CompactSelection.empty(),
        columns: CompactSelection.empty(),
      })
    }
    toast.error(`Nothing was saved — ${label} failed: ${message}`)
  }

  const submit = async () => {
    setSubmitting(true)
    try {
      const result = await api.tableApply(target, toChanges(changes))
      if (result.outcome === "applied") {
        toast.success(`${result.affected} change${result.affected === 1 ? "" : "s"} committed`)
        setChanges(emptyChangeSet)
        setPreview(null)
        await loadMore(true, Math.max(PAGE_SIZE, loaded.current))
      } else {
        setPreview(null)
        locateRejected(result.index, errorMessage(result.error))
      }
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      setSubmitting(false)
    }
  }

  if (metaError) return <div className="p-3 text-destructive">{metaError}</div>
  if (!meta) return <div className="p-3 text-muted-foreground">Loading {tab.title}…</div>

  const currentColumn = current ? meta.columns[current[0]] : undefined
  const currentRowCells = current && current[1] < loadedCount ? rows.cells[current[1]] : undefined
  const currentEditable =
    editable &&
    !submitting &&
    currentColumn !== undefined &&
    !currentColumn.generated &&
    current !== undefined &&
    !(currentRowCells !== undefined && isDeleted(changes, meta, currentRowCells))

  return (
    <div className="flex h-full min-h-0 flex-col">
      <form
        className="flex items-center gap-1.5 border-b px-2 py-1.5 text-xs"
        onSubmit={(event) => {
          event.preventDefault()
          setFilter(filterDraft.trim() === "" ? null : filterDraft)
        }}
      >
        <span className="font-mono text-muted-foreground">WHERE</span>
        <Input
          aria-label="Row filter"
          className="h-7 flex-1 font-mono"
          placeholder="e.g. id > 100 and email like '%@example.com'"
          value={filterDraft}
          onChange={(event) => setFilterDraft(event.target.value)}
        />
        <Button size="sm" variant="outline" type="submit">
          Apply
        </Button>
        <Button
          size="sm"
          variant="ghost"
          type="button"
          disabled={submitting}
          onClick={() => {
            if (pending > 0 && !window.confirm("Refreshing discards your pending changes. Continue?")) return
            void reloadMeta()
          }}
        >
          Refresh
        </Button>
        {rows.loading && (
          <Button
            size="sm"
            variant="ghost"
            type="button"
            onClick={() =>
              api.tableCancel(tab.id).catch((error: unknown) => toast.error(errorMessage(error)))
            }
          >
            Cancel
          </Button>
        )}
      </form>
      <div className="flex items-center gap-1.5 border-b px-2 py-1.5 text-xs">
        <Button
          size="sm"
          variant="ghost"
          disabled={!editable || submitting}
          onClick={() => setChanges((c) => addInsert(c))}
        >
          Add row
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={!editable || submitting || selectedRows.length === 0}
          onClick={deleteSelected}
        >
          Delete row
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={!currentEditable || currentColumn?.nullable === false}
          onClick={() => current && setValue(current[1], current[0], null)}
        >
          Set NULL
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={!current || current[1] >= loadedCount}
          onClick={() => void openValue()}
        >
          View value
        </Button>
        <span className="ml-2 text-muted-foreground">
          {loadedCount.toLocaleString()} rows{rows.complete ? "" : "+"}
          {rows.loading && " · loading…"}
        </span>
        <span className="ml-auto" />
        {pending > 0 && <span className="text-muted-foreground">{pending} pending</span>}
        <Button
          size="sm"
          variant="ghost"
          disabled={pending === 0 || submitting}
          onClick={() => setChanges(emptyChangeSet)}
        >
          Revert
        </Button>
        <Button size="sm" variant="outline" disabled={pending === 0} onClick={() => void showPreview()}>
          Preview
        </Button>
        <Button size="sm" disabled={pending === 0 || submitting} onClick={() => void submit()}>
          Submit
        </Button>
      </div>
      {!editable && (
        <div className="border-b bg-muted px-2 py-0.5 text-xs text-muted-foreground" role="status">
          Read-only:{" "}
          {meta.kind === "table"
            ? "the table has no primary key or non-null unique key"
            : `this is a ${meta.kind.replace("_", " ")}`}
        </div>
      )}
      {rows.error && (
        <div className="border-b bg-destructive/10 px-2 py-1 text-destructive">{rows.error}</div>
      )}
      <div className="min-h-0 flex-1">
        <DataEditor
          width="100%"
          height="100%"
          theme={theme}
          columns={columns}
          rows={rowCount}
          getCellContent={getCellContent}
          getCellsForSelection
          onCellEdited={onCellEdited}
          onHeaderClicked={onHeaderClicked}
          onVisibleRegionChanged={onVisibleRegionChanged}
          gridSelection={selection}
          onGridSelectionChange={setSelection}
          editOnType={false}
          rowMarkers="both"
          smoothScrollX
          smoothScrollY
          rowHeight={px(28)}
          headerHeight={px(32)}
        />
      </div>
      <Dialog open={preview !== null} onOpenChange={(open) => !open && setPreview(null)}>
        <DialogContent className="sm:max-w-3xl">
          <DialogHeader>
            <DialogTitle>Pending changes</DialogTitle>
            <DialogDescription>
              Runs in one transaction; values are sent as bound parameters.
            </DialogDescription>
          </DialogHeader>
          <pre className="max-h-96 overflow-auto rounded bg-muted p-2 font-mono text-xs whitespace-pre-wrap">
            {preview}
          </pre>
          <DialogFooter>
            <Button disabled={submitting} onClick={() => void submit()}>
              Submit
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog open={valueDialog !== null} onOpenChange={(open) => !open && setValueDialog(null)}>
        {valueDialog && (
          <ValueEditor
            key={`${valueDialog.row}:${valueDialog.column}:${valueDialog.loading}`}
            dialog={valueDialog}
            columnName={meta.columns[valueDialog.column]?.name ?? ""}
            editable={
              editable &&
              !submitting &&
              !meta.columns[valueDialog.column]?.generated &&
              !(rows.cells[valueDialog.row] && isDeleted(changes, meta, rows.cells[valueDialog.row]))
            }
            onSave={(text) => {
              setValue(valueDialog.row, valueDialog.column, text)
              setValueDialog(null)
            }}
          />
        )}
      </Dialog>
    </div>
  )
}

function ValueEditor({
  dialog,
  columnName,
  editable,
  onSave,
}: {
  dialog: ValueDialog
  columnName: string
  editable: boolean
  onSave: (text: string) => void
}) {
  const [text, setText] = useState(dialog.text)
  return (
    <DialogContent className="sm:max-w-3xl">
      <DialogHeader>
        <DialogTitle>{columnName}</DialogTitle>
        <DialogDescription>
          {dialog.loading ? "Loading full value…" : `${text.length.toLocaleString()} characters`}
        </DialogDescription>
      </DialogHeader>
      <textarea
        aria-label="Cell value"
        className="h-80 w-full resize-none rounded border bg-background p-2 font-mono text-xs"
        readOnly={!editable || dialog.loading}
        value={text}
        onChange={(event) => setText(event.target.value)}
      />
      <DialogFooter>
        <Button disabled={!editable || dialog.loading} onClick={() => onSave(text)}>
          Apply
        </Button>
      </DialogFooter>
    </DialogContent>
  )
}
