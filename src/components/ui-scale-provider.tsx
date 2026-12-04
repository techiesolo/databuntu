import { useCallback, useEffect, useLayoutEffect, useMemo, useState, type ReactNode } from "react"
import {
  DEFAULT_ROOT_PX,
  isRootPxStep,
  nextRootPx,
  scaleHelpers,
  UiScaleContext,
  zoomLevel,
} from "./ui-scale-context"

type UiScaleProviderProps = {
  children: ReactNode
  storageKey?: string
}

function readStoredRootPx(storageKey: string): number {
  try {
    const stored = Number(localStorage.getItem(storageKey))
    return isRootPxStep(stored) ? stored : DEFAULT_ROOT_PX
  } catch {
    return DEFAULT_ROOT_PX
  }
}

function zoomDirection(event: KeyboardEvent): 1 | -1 | 0 | null {
  if (!event.ctrlKey || event.altKey || event.metaKey) return null
  if (event.key === "=" || event.key === "+") return 1
  if (event.key === "-" || event.key === "_") return -1
  if (event.key === "0") return 0
  return null
}

export function UiScaleProvider({ children, storageKey = "databuntu-ui-scale" }: UiScaleProviderProps) {
  const [rootPx, setRootPx] = useState(() => readStoredRootPx(storageKey))

  const zoomIn = useCallback(() => setRootPx((current) => nextRootPx(current, 1)), [])
  const zoomOut = useCallback(() => setRootPx((current) => nextRootPx(current, -1)), [])
  const resetZoom = useCallback(() => setRootPx(DEFAULT_ROOT_PX), [])

  useLayoutEffect(() => {
    document.documentElement.style.fontSize = `${rootPx}px`
  }, [rootPx])

  useEffect(() => {
    try {
      localStorage.setItem(storageKey, String(rootPx))
    } catch {
      void 0
    }
  }, [rootPx, storageKey])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const direction = zoomDirection(event)
      if (direction === null) return
      event.preventDefault()
      if (direction === 1) zoomIn()
      else if (direction === -1) zoomOut()
      else resetZoom()
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [zoomIn, zoomOut, resetZoom])

  const value = useMemo(
    () => ({ ...scaleHelpers(rootPx), level: zoomLevel(rootPx), zoomIn, zoomOut, resetZoom }),
    [rootPx, zoomIn, zoomOut, resetZoom],
  )

  return <UiScaleContext.Provider value={value}>{children}</UiScaleContext.Provider>
}
