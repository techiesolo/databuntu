import { useLayoutEffect, useMemo, type ReactNode } from "react"
import { DEFAULT_ROOT_PX, scaleHelpers, UiScaleContext } from "./ui-scale-context"

type UiScaleProviderProps = {
  children: ReactNode
  rootPx?: number
}

export function UiScaleProvider({ children, rootPx = DEFAULT_ROOT_PX }: UiScaleProviderProps) {
  const scale = useMemo(() => scaleHelpers(rootPx), [rootPx])

  useLayoutEffect(() => {
    document.documentElement.style.fontSize = `${rootPx}px`
  }, [rootPx])

  return <UiScaleContext.Provider value={scale}>{children}</UiScaleContext.Provider>
}
