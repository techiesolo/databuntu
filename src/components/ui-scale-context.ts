import { createContext, useContext } from "react"

export const DEFAULT_ROOT_PX = 18
export const ROOT_PX_STEPS = [14, 15, 16, 17, 18, 20, 22, 24] as const
const REFERENCE_ROOT_PX = 16

export type UiScale = {
  rootPx: number
  factor: number
  px: (size: number) => number
}

export type UiScaleState = UiScale & {
  level: number
  zoomIn: () => void
  zoomOut: () => void
  resetZoom: () => void
}

export function scaleHelpers(rootPx: number): UiScale {
  const factor = rootPx / REFERENCE_ROOT_PX
  return { rootPx, factor, px: (size) => Math.round(size * factor) }
}

export function isRootPxStep(value: number): boolean {
  return (ROOT_PX_STEPS as readonly number[]).includes(value)
}

export function nextRootPx(current: number, direction: 1 | -1): number {
  const steps = direction === 1 ? ROOT_PX_STEPS : [...ROOT_PX_STEPS].reverse()
  return steps.find((step) => (direction === 1 ? step > current : step < current)) ?? steps[steps.length - 1]
}

export function zoomLevel(rootPx: number): number {
  return Math.round((rootPx / DEFAULT_ROOT_PX) * 100)
}

export const UiScaleContext = createContext<UiScaleState | null>(null)

export function useUiScale() {
  const context = useContext(UiScaleContext)
  if (!context) throw new Error("useUiScale must be used within a UiScaleProvider")
  return context
}
