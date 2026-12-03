import { act, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"
import { useTheme } from "./theme-context"
import { ThemeProvider } from "./theme-provider"

type Listener = () => void

function mockSystemTheme(initialDark: boolean) {
  const listeners = new Set<Listener>()
  const media = {
    matches: initialDark,
    addEventListener: (_: string, listener: Listener) => listeners.add(listener),
    removeEventListener: (_: string, listener: Listener) => listeners.delete(listener),
  }
  vi.stubGlobal(
    "matchMedia",
    vi.fn(() => media),
  )
  return {
    setDark(dark: boolean) {
      media.matches = dark
      listeners.forEach((listener) => listener())
    },
  }
}

function Probe() {
  const { theme, resolvedTheme, setTheme } = useTheme()
  return (
    <div>
      <span data-testid="theme">{theme}</span>
      <span data-testid="resolved">{resolvedTheme}</span>
      <button onClick={() => setTheme("dark")}>dark</button>
      <button onClick={() => setTheme("system")}>system</button>
    </div>
  )
}

describe("ThemeProvider", () => {
  beforeEach(() => {
    vi.unstubAllGlobals()
  })

  it("follows the system preference by default and applies the class to <html>", () => {
    mockSystemTheme(true)
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    )
    expect(screen.getByTestId("theme")).toHaveTextContent("system")
    expect(screen.getByTestId("resolved")).toHaveTextContent("dark")
    expect(document.documentElement).toHaveClass("dark")
  })

  it("reacts to system theme changes while in system mode", () => {
    const system = mockSystemTheme(false)
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    )
    expect(document.documentElement).toHaveClass("light")
    act(() => system.setDark(true))
    expect(document.documentElement).toHaveClass("dark")
    expect(document.documentElement).not.toHaveClass("light")
  })

  it("persists an explicit choice and restores it on next mount", async () => {
    mockSystemTheme(false)
    const { unmount } = render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    )
    await userEvent.click(screen.getByText("dark"))
    expect(localStorage.getItem("databuntu-theme")).toBe("dark")
    unmount()
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    )
    expect(screen.getByTestId("theme")).toHaveTextContent("dark")
    expect(document.documentElement).toHaveClass("dark")
  })

  it("ignores a corrupted stored value", () => {
    mockSystemTheme(false)
    localStorage.setItem("databuntu-theme", "purple")
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    )
    expect(screen.getByTestId("theme")).toHaveTextContent("system")
    expect(screen.getByTestId("resolved")).toHaveTextContent("light")
  })

  it("throws when used outside the provider", () => {
    vi.spyOn(console, "error").mockImplementation(() => {})
    expect(() => render(<Probe />)).toThrow("useTheme must be used within a ThemeProvider")
  })
})
