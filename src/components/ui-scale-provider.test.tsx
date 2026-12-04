import { render, screen } from "@testing-library/react"
import { describe, expect, it } from "vitest"
import { DEFAULT_ROOT_PX, scaleHelpers, useUiScale } from "./ui-scale-context"
import { UiScaleProvider } from "./ui-scale-provider"

function Probe() {
  const { rootPx, factor, px } = useUiScale()
  return <span data-testid="scale">{`${rootPx} ${factor} ${px(28)}`}</span>
}

describe("scaleHelpers", () => {
  it("is the identity at the 16px reference", () => {
    const scale = scaleHelpers(16)
    expect(scale.factor).toBe(1)
    expect(scale.px(28)).toBe(28)
  })

  it("scales and rounds to whole pixels", () => {
    const scale = scaleHelpers(18)
    expect(scale.factor).toBe(1.125)
    expect(scale.px(28)).toBe(32)
    expect(scale.px(14)).toBe(16)
    expect(scale.px(4)).toBe(5)
    expect(scaleHelpers(14).px(6)).toBe(5)
  })
})

describe("UiScaleProvider", () => {
  it("applies the 18px default to <html> and exposes the helpers", () => {
    expect(DEFAULT_ROOT_PX).toBe(18)
    render(
      <UiScaleProvider>
        <Probe />
      </UiScaleProvider>,
    )
    expect(document.documentElement.style.fontSize).toBe("18px")
    expect(screen.getByTestId("scale")).toHaveTextContent("18 1.125 32")
  })

  it("follows a changed root size", () => {
    const { rerender } = render(
      <UiScaleProvider rootPx={22}>
        <Probe />
      </UiScaleProvider>,
    )
    expect(document.documentElement.style.fontSize).toBe("22px")
    rerender(
      <UiScaleProvider rootPx={16}>
        <Probe />
      </UiScaleProvider>,
    )
    expect(document.documentElement.style.fontSize).toBe("16px")
    expect(screen.getByTestId("scale")).toHaveTextContent("16 1 28")
  })

  it("refuses to be used outside the provider", () => {
    expect(() => render(<Probe />)).toThrow("useUiScale must be used within a UiScaleProvider")
  })
})
