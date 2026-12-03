import { Toaster } from "@/components/ui/sonner"
import { TooltipProvider } from "@/components/ui/tooltip"
import { Shell } from "@/app/Shell"
import { ConnectionsProvider } from "@/features/connections/ConnectionsProvider"

export default function App() {
  return (
    <TooltipProvider>
      <ConnectionsProvider>
        <Shell />
        <Toaster position="bottom-right" />
      </ConnectionsProvider>
    </TooltipProvider>
  )
}
