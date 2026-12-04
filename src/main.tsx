import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import "./index.css"
import App from "./App.tsx"
import { ThemeProvider } from "./components/theme-provider.tsx"
import { UiScaleProvider } from "./components/ui-scale-provider.tsx"

const rootElement = document.getElementById("root")
if (!rootElement) throw new Error("missing #root element")

createRoot(rootElement).render(
  <StrictMode>
    <ThemeProvider>
      <UiScaleProvider>
        <App />
      </UiScaleProvider>
    </ThemeProvider>
  </StrictMode>,
)
