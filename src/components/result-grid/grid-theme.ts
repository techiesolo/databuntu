import type { Theme } from "@glideapps/glide-data-grid"

const OKLCH = /^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)(?:deg)?\s*(?:\/\s*([\d.]+)(%?))?\s*\)$/i

function toByte(linear: number): number {
  const clamped = Math.min(1, Math.max(0, linear))
  const srgb = clamped <= 0.0031308 ? 12.92 * clamped : 1.055 * clamped ** (1 / 2.4) - 0.055
  return Math.round(srgb * 255)
}

export function toCanvasColor(color: string): string {
  const match = OKLCH.exec(color.trim())
  if (!match) return color.trim()
  const lightness = Number(match[1]) / (match[2] === "%" ? 100 : 1)
  const chroma = Number(match[3])
  const hue = (Number(match[4]) * Math.PI) / 180
  const alpha = match[5] === undefined ? 1 : Number(match[5]) / (match[6] === "%" ? 100 : 1)

  const a = chroma * Math.cos(hue)
  const b = chroma * Math.sin(hue)
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3

  const red = toByte(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s)
  const green = toByte(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s)
  const blue = toByte(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)
  return alpha >= 1 ? `rgb(${red}, ${green}, ${blue})` : `rgba(${red}, ${green}, ${blue}, ${alpha})`
}

function cssColor(name: string): string {
  return toCanvasColor(getComputedStyle(document.documentElement).getPropertyValue(name))
}

export function gridTheme(factor = 1): Partial<Theme> {
  const px = (size: number) => Math.round(size * factor)
  const font = getComputedStyle(document.documentElement).getPropertyValue("--font-sans").trim()
  return {
    accentColor: cssColor("--primary"),
    accentLight: cssColor("--accent"),
    textDark: cssColor("--foreground"),
    textMedium: cssColor("--muted-foreground"),
    textLight: cssColor("--muted-foreground"),
    textHeader: cssColor("--foreground"),
    textBubble: cssColor("--foreground"),
    bgIconHeader: cssColor("--muted-foreground"),
    fgIconHeader: cssColor("--background"),
    bgCell: cssColor("--background"),
    bgCellMedium: cssColor("--muted"),
    bgHeader: cssColor("--muted"),
    bgHeaderHasFocus: cssColor("--accent"),
    bgHeaderHovered: cssColor("--accent"),
    bgBubble: cssColor("--muted"),
    bgBubbleSelected: cssColor("--accent"),
    bgSearchResult: cssColor("--accent"),
    borderColor: cssColor("--border"),
    horizontalBorderColor: cssColor("--border"),
    drilldownBorder: cssColor("--border"),
    linkColor: cssColor("--primary"),
    fontFamily: font || "sans-serif",
    baseFontStyle: `${px(14)}px`,
    headerFontStyle: `600 ${px(14)}px`,
    markerFontStyle: `${px(12)}px`,
    cellHorizontalPadding: px(8),
    cellVerticalPadding: px(4),
  }
}
