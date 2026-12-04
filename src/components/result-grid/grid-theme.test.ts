import { describe, expect, it } from "vitest"
import { gridTheme, toCanvasColor } from "./grid-theme"

describe("toCanvasColor", () => {
  it("converts achromatic oklch to the matching grey", () => {
    expect(toCanvasColor("oklch(1 0 0)")).toBe("rgb(255, 255, 255)")
    expect(toCanvasColor("oklch(0 0 0)")).toBe("rgb(0, 0, 0)")
    expect(toCanvasColor("oklch(0.5 0 0)")).toBe("rgb(99, 99, 99)")
  })

  it("converts chromatic colours and percentages", () => {
    expect(toCanvasColor("oklch(62.8% 0.2577 29.23)")).toBe("rgb(255, 0, 0)")
    expect(toCanvasColor(" oklch(0.452 0.313 264.05) ")).toBe("rgb(0, 0, 255)")
  })

  it("keeps alpha and passes other formats through", () => {
    expect(toCanvasColor("oklch(1 0 0 / 10%)")).toBe("rgba(255, 255, 255, 0.1)")
    expect(toCanvasColor("#123456")).toBe("#123456")
    expect(toCanvasColor("rgb(1, 2, 3)")).toBe("rgb(1, 2, 3)")
  })
})

describe("gridTheme", () => {
  it("sizes fonts and paddings at the 16px reference", () => {
    expect(gridTheme()).toMatchObject({
      baseFontStyle: "14px",
      headerFontStyle: "600 14px",
      markerFontStyle: "12px",
      cellHorizontalPadding: 8,
      cellVerticalPadding: 4,
    })
  })

  it("scales and rounds with the UI factor", () => {
    expect(gridTheme(1.125)).toMatchObject({
      baseFontStyle: "16px",
      headerFontStyle: "600 16px",
      markerFontStyle: "14px",
      cellHorizontalPadding: 9,
      cellVerticalPadding: 5,
    })
  })
})
