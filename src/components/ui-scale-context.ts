import { createContext, useContext } from "react"

export const DEFAULT_ROOT_PX = 18
const REFERENCE_ROOT_PX = 16

export type UiScale = {
  rootPx: number
  factor: number
  px: (size: number) => number
}

export function scaleHelpers(rootPx: number): UiScale {
  const factor = rootPx / REFERENCE_ROOT_PX
  return { rootPx, factor, px: (size) => Math.round(size * factor) }
}

export const UiScaleContext = createContext<UiScale | null>(null)

export function useUiScale() {
  const context = useContext(UiScaleContext)
  if (!context) throw new Error("useUiScale must be used within a UiScaleProvider")
  return context
}
