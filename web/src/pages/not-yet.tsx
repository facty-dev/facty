import type { LucideIcon } from "lucide-react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"

/** An honest placeholder: the screen exists in the shell, its live behavior
 * lands with the named slice. No invented state (rule 9). */
export function NotYet({
  title, blurb, icon: Icon, slice,
}: { title: string; blurb: string; icon: LucideIcon; slice: string }) {
  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-6">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
        <p className="text-sm text-muted-foreground">{blurb}</p>
      </div>
      <Card className="border-dashed">
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Icon className="size-4 text-muted-foreground" />
            Not built yet
          </CardTitle>
        </CardHeader>
        <CardContent className="text-sm text-muted-foreground">
          This screen renders its real state from the ops registry when{" "}
          <span className="font-mono text-xs">{slice}</span> lands (task 006). Until then the
          floor shows nothing it cannot prove.
        </CardContent>
      </Card>
    </div>
  )
}
