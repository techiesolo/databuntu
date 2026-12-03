import "@testing-library/jest-dom/vitest"
import { clearMocks } from "@tauri-apps/api/mocks"
import { cleanup } from "@testing-library/react"
import { afterEach, beforeAll, vi } from "vitest"

beforeAll(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  if (!window.matchMedia) {
    vi.stubGlobal(
      "matchMedia",
      vi.fn(() => ({ matches: false, addEventListener: () => {}, removeEventListener: () => {} })),
    )
  }
  Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 600 })
  Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 320 })
  Element.prototype.scrollIntoView = () => {}
  Element.prototype.hasPointerCapture = () => false
  Element.prototype.releasePointerCapture = () => {}
})

afterEach(() => {
  cleanup()
  clearMocks()
  localStorage.clear()
  document.documentElement.className = ""
})
