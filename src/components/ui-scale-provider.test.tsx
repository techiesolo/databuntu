import { fireEvent, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"
import { DEFAULT_ROOT_PX, nextRootPx, scaleHelpers, useUiScale, zoomLevel } from "./ui-scale-context"
import { UiScaleProvider } from "./ui-scale-provider"

function Probe() {
  const { rootPx, factor, px, level } = useUiScale()
  return <span data-testid="scale">{`${rootPx} ${factor} ${px(28)} ${level}%`}</span>
}

const renderProbe = () =>
  render(
    <UiScaleProvider>
      <Probe />
      <textarea aria-label="editor" />
    </UiScaleProvider>,
  )

const press = (key: string, init: Partial<KeyboardEventInit> = {}, target: Element | Window = window) =>
  fireEvent.keyDown(target, { key, ctrlKey: true, ...init })

const rootFontSize = () => document.documentElement.style.fontSize

describe("scale helpers", () => {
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

  it("steps through the zoom levels and clamps at both ends", () => {
    expect(nextRootPx(18, 1)).toBe(20)
    expect(nextRootPx(18, -1)).toBe(17)
    expect(nextRootPx(24, 1)).toBe(24)
    expect(nextRootPx(14, -1)).toBe(14)
    expect(nextRootPx(19, 1)).toBe(20)
    expect(nextRootPx(19, -1)).toBe(18)
  })

  it("reports the level relative to the default", () => {
    expect(zoomLevel(DEFAULT_ROOT_PX)).toBe(100)
    expect(zoomLevel(20)).toBe(111)
    expect(zoomLevel(22)).toBe(122)
    expect(zoomLevel(14)).toBe(78)
  })
})

describe("UiScaleProvider", () => {
  it("applies the 18px default to <html> and exposes the helpers", () => {
    expect(DEFAULT_ROOT_PX).toBe(18)
    renderProbe()
    expect(rootFontSize()).toBe("18px")
    expect(screen.getByTestId("scale")).toHaveTextContent("18 1.125 32 100%")
  })

  it("zooms with Ctrl+= / Ctrl++ / Ctrl+- / Ctrl+0 and stores the size", () => {
    renderProbe()
    press("=")
    expect(rootFontSize()).toBe("20px")
    expect(localStorage.getItem("databuntu-ui-scale")).toBe("20")
    press("+", { shiftKey: true })
    expect(rootFontSize()).toBe("22px")
    expect(screen.getByTestId("scale")).toHaveTextContent("122%")
    press("-")
    press("-")
    press("-")
    expect(rootFontSize()).toBe("17px")
    press("0")
    expect(rootFontSize()).toBe("18px")
    expect(localStorage.getItem("databuntu-ui-scale")).toBe("18")
  })

  it("clamps at the smallest and largest size", () => {
    localStorage.setItem("databuntu-ui-scale", "14")
    renderProbe()
    press("-")
    expect(rootFontSize()).toBe("14px")
    for (let i = 0; i < 12; i++) press("=")
    expect(rootFontSize()).toBe("24px")
  })

  it("zooms while focus is in a text field", () => {
    renderProbe()
    press("=", {}, screen.getByLabelText("editor"))
    expect(rootFontSize()).toBe("20px")
  })

  it("leaves other key combinations alone", () => {
    renderProbe()
    for (const init of [
      { key: "=", ctrlKey: false },
      { key: "=", ctrlKey: true, altKey: true },
      { key: "1", ctrlKey: true },
    ]) {
      const event = new KeyboardEvent("keydown", { ...init, cancelable: true })
      window.dispatchEvent(event)
      expect(event.defaultPrevented).toBe(false)
    }
    expect(rootFontSize()).toBe("18px")
    const handled = new KeyboardEvent("keydown", { key: "=", ctrlKey: true, cancelable: true })
    window.dispatchEvent(handled)
    expect(handled.defaultPrevented).toBe(true)
  })

  it("restores a stored size", () => {
    localStorage.setItem("databuntu-ui-scale", "22")
    renderProbe()
    expect(rootFontSize()).toBe("22px")
  })

  it.each(["abc", "19", "", "1e9", "-18"])("falls back to the default for stored %j", (stored) => {
    localStorage.setItem("databuntu-ui-scale", stored)
    renderProbe()
    expect(rootFontSize()).toBe("18px")
  })

  it("keeps working when storage throws", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied")
    })
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("denied")
    })
    renderProbe()
    expect(rootFontSize()).toBe("18px")
    press("=")
    expect(rootFontSize()).toBe("20px")
  })

  it("refuses to be used outside the provider", () => {
    expect(() => render(<Probe />)).toThrow("useUiScale must be used within a UiScaleProvider")
  })
})
