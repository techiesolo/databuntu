import { Toaster } from "@/components/ui/sonner"
import { TooltipProvider } from "@/components/ui/tooltip"
import { Shell } from "@/app/Shell"
import { ConnectionsProvider } from "@/features/connections/ConnectionsProvider"
import { ConsolesProvider } from "@/features/console/ConsolesProvider"

export default function App() {
  return (
    <TooltipProvider>
      <ConnectionsProvider>
        <ConsolesProvider>
          <Shell />
        </ConsolesProvider>
        <Toaster position="bottom-right" />
      </ConnectionsProvider>
    </TooltipProvider>
  )
}
