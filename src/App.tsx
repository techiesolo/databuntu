import { Button } from "@/components/ui/button"
import { useTheme } from "@/components/theme-context"

export default function App() {
  const { resolvedTheme, setTheme } = useTheme()

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-1 border-b px-2 py-1">
        <span className="font-semibold">Databuntu</span>
        <Button
          className="ml-auto"
          size="sm"
          variant="outline"
          onClick={() => setTheme(resolvedTheme === "dark" ? "light" : "dark")}
        >
          {resolvedTheme === "dark" ? "Light" : "Dark"}
        </Button>
      </header>
      <main className="flex min-h-0 flex-1 items-center justify-center text-muted-foreground">
        No connections yet
      </main>
    </div>
  )
}
