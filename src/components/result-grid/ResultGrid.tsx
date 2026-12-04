import "@glideapps/glide-data-grid/dist/index.css"
import {
  DataEditor,
  GridCellKind,
  type GridCell,
  type GridColumn,
  type Item,
  type Theme,
} from "@glideapps/glide-data-grid"
import { useCallback, useEffect, useMemo, useState } from "react"
import { useTheme } from "@/components/theme-context"
import { gridTheme } from "@/components/result-grid/grid-theme"
import { useUiScale } from "@/components/ui-scale-context"
import type { Cell } from "@/lib/bindings/Cell"
import type { ColumnMeta } from "@/lib/bindings/ColumnMeta"
import { cellText } from "@/features/console/results"

export type ResultGridProps = {
  columns: ColumnMeta[]
  rowCount: number
  getRow: (index: number) => Cell[] | undefined
  version: number
}

export function ResultGrid({ columns, rowCount, getRow, version }: ResultGridProps) {
  const { resolvedTheme } = useTheme()
  const { factor, px } = useUiScale()
  const [theme, setTheme] = useState<Partial<Theme>>(() => gridTheme(factor))

  useEffect(() => {
    const frame = requestAnimationFrame(() => setTheme(gridTheme(factor)))
    return () => cancelAnimationFrame(frame)
  }, [resolvedTheme, factor])

  const nullTheme = useMemo(() => ({ textDark: theme.textLight }), [theme])

  const gridColumns = useMemo<GridColumn[]>(
    () =>
      columns.map((column, index) => ({
        id: `${index}`,
        title: column.name,
        width: Math.min(px(360), Math.max(px(90), (column.name.length * 9 + 24) * factor)),
      })),
    [columns, factor, px],
  )

  const getCellContent = useCallback(
    ([col, row]: Item): GridCell => {
      const cell = getRow(row)?.[col]
      if (cell === null) {
        return {
          kind: GridCellKind.Text,
          data: "",
          displayData: "<null>",
          allowOverlay: false,
          themeOverride: nullTheme,
          copyData: "",
        }
      }
      const text = cellText(cell)
      return { kind: GridCellKind.Text, data: text, displayData: text, allowOverlay: true, readonly: true }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [getRow, version, nullTheme],
  )

  return (
    <DataEditor
      width="100%"
      height="100%"
      theme={theme}
      columns={gridColumns}
      rows={rowCount}
      getCellContent={getCellContent}
      getCellsForSelection
      rowMarkers="number"
      smoothScrollX
      smoothScrollY
      rowHeight={px(28)}
      headerHeight={px(32)}
    />
  )
}
