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
import type { Cell } from "@/lib/bindings/Cell"
import type { ColumnMeta } from "@/lib/bindings/ColumnMeta"
import { cellText } from "@/features/console/results"

export type ResultGridProps = {
  columns: ColumnMeta[]
  rowCount: number
  getRow: (index: number) => Cell[] | undefined
  version: number
}

function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim()
}

function gridTheme(): Partial<Theme> {
  return {
    accentColor: cssVar("--primary"),
    accentLight: cssVar("--accent"),
    textDark: cssVar("--foreground"),
    textMedium: cssVar("--muted-foreground"),
    textLight: cssVar("--muted-foreground"),
    textHeader: cssVar("--foreground"),
    bgCell: cssVar("--background"),
    bgCellMedium: cssVar("--muted"),
    bgHeader: cssVar("--muted"),
    bgHeaderHasFocus: cssVar("--accent"),
    bgHeaderHovered: cssVar("--accent"),
    borderColor: cssVar("--border"),
    horizontalBorderColor: cssVar("--border"),
    fontFamily: cssVar("--font-sans") || "sans-serif",
    baseFontStyle: "12px",
    headerFontStyle: "600 12px",
    cellHorizontalPadding: 6,
    cellVerticalPadding: 2,
  }
}

export function ResultGrid({ columns, rowCount, getRow, version }: ResultGridProps) {
  const { resolvedTheme } = useTheme()
  const [theme, setTheme] = useState<Partial<Theme>>(gridTheme)

  useEffect(() => {
    const frame = requestAnimationFrame(() => setTheme(gridTheme()))
    return () => cancelAnimationFrame(frame)
  }, [resolvedTheme])

  const nullTheme = useMemo(() => ({ textDark: theme.textLight }), [theme])

  const gridColumns = useMemo<GridColumn[]>(
    () =>
      columns.map((column, index) => ({
        id: `${index}`,
        title: column.name,
        width: Math.min(320, Math.max(80, column.name.length * 9 + 24)),
      })),
    [columns],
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
      rowHeight={22}
      headerHeight={26}
    />
  )
}
