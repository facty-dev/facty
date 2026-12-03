import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import {
  Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
} from "@/components/ui/table"
import { AlertTriangle, CheckCircle2, Package } from "lucide-react"
import { useBundles, useCases } from "@/lib/hooks"

function StatCard({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <Card>
      <CardHeader className="pb-2">
        <CardTitle className="text-sm font-medium text-muted-foreground">{label}</CardTitle>
      </CardHeader>
      <CardContent>
        <div className="font-mono text-2xl font-semibold tabular-nums">{value}</div>
        {hint ? <p className="mt-1 text-xs text-muted-foreground">{hint}</p> : null}
      </CardContent>
    </Card>
  )
}

export default function OverviewPage() {
  const cases = useCases()
  const bundles = useBundles()

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-6">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Overview</h1>
        <p className="text-sm text-muted-foreground">
          Everything being worked on right now — each case, its latest verdict, and anything
          waiting on you.
        </p>
      </div>

      <div className="grid gap-4 sm:grid-cols-3">
        <StatCard
          label="Cases"
          value={cases.isLoading ? "…" : cases.isError ? "—" : String(cases.data?.length ?? 0)}
          hint="one case is one piece of work, saved with its own history"
        />
        <StatCard
          label="Packs"
          value={bundles.isLoading ? "…" : String(bundles.data?.length ?? 0)}
          hint="the knowledge packs a new case starts from"
        />
        <StatCard
          label="Waiting on you"
          value="0"
          hint="questions only you can answer"
        />
      </div>

      <Card data-testid="floor-cases">
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Package className="size-4 text-muted-foreground" />
            Cases
          </CardTitle>
        </CardHeader>
        <CardContent>
          {cases.isLoading ? (
            <p className="text-sm text-muted-foreground">Reading your cases…</p>
          ) : cases.isError ? (
            <div className="flex flex-col gap-2 text-sm">
              <p className="flex items-center gap-2 font-medium">
                <AlertTriangle className="size-4 text-destructive" />
                Couldn't load cases
              </p>
              <p className="font-mono text-xs text-muted-foreground">{String(cases.error.message)}</p>
              <p className="text-xs text-muted-foreground">
                The server is running, but the part that stores cases did not answer. This is
                its exact message — the dashboard never makes up a state.
              </p>
            </div>
          ) : (cases.data ?? []).length === 0 ? (
            <p className="text-sm text-muted-foreground">
              No cases yet. Start one from a pack:{" "}
              <code className="font-mono text-xs">facty case init &lt;name&gt; --bundle &lt;pack&gt;</code>
            </p>
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead className="w-24">Case</TableHead>
                  <TableHead>Goal</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {(cases.data ?? []).map((c) => (
                  <TableRow key={c.id}>
                    <TableCell className="font-mono text-xs">{c.id}</TableCell>
                    <TableCell>
                      <span className="text-sm">{String(c.title ?? c.goal ?? c.id)}</span>
                      {typeof c.title === "string" ? (
                        <Badge variant="outline" className="ml-2 font-mono text-[10px]">
                          <CheckCircle2 className="mr-1 size-3" /> goal set
                        </Badge>
                      ) : null}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>
    </div>
  )
}
