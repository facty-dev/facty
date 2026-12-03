import type { LucideIcon } from "lucide-react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"

/** An honest placeholder: the screen exists, its live behavior arrives with
 * the named work. Plain names only — no internal vocabulary (rule 10). */
export function NotYet({
  title, blurb, icon: Icon, coming,
}: { title: string; blurb: string; icon: LucideIcon; coming: string }) {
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
          Nothing here is made up. This screen fills in with real information once{" "}
          {coming} is ready.
        </CardContent>
      </Card>
    </div>
  )
}
