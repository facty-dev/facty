import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import {
  Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
} from "@/components/ui/table"
import { AlertTriangle, CheckCircle2, Package } from "lucide-react"
import { useBundles, useCases, useOps } from "@/lib/hooks"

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

export default function FloorPage() {
  const cases = useCases()
  const bundles = useBundles()
  const ops = useOps()

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-6">
      <div>
        <h1 className="text-2xl font-semibold tracking-tight">Floor</h1>
        <p className="text-sm text-muted-foreground">
          Every case in the factory, its verdicts, and what waits on a human.
        </p>
      </div>

      <div className="grid gap-4 sm:grid-cols-3">
        <StatCard
          label="Cases"
          value={cases.isLoading ? "…" : cases.isError ? "—" : String(cases.data?.length ?? 0)}
          hint={cases.isError ? undefined : "cases are git worktrees (ADR-0019)"}
        />
        <StatCard
          label="Signed bundles"
          value={bundles.isLoading ? "…" : String((bundles.data ?? []).filter((b) => b.signed).length)}
          hint="the only pack, case and demo form (ADR-0006)"
        />
        <StatCard
          label="Needs you"
          value="0"
          hint="the orchestration engine arrives with slice 1 (task 006)"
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
            <p className="text-sm text-muted-foreground">Reading the case store…</p>
          ) : cases.isError ? (
            <div className="flex flex-col gap-2 text-sm">
              <p className="flex items-center gap-2 font-medium">
                <AlertTriangle className="size-4 text-destructive" />
                Case store unreachable
              </p>
              <p className="font-mono text-xs text-muted-foreground">{String(cases.error.message)}</p>
              <p className="text-xs text-muted-foreground">
                The gateway is up ({ops.data ? `${ops.data.get.length} read ops` : "…"}), but the
                case store behind it did not answer. The floor shows the store's own reason; it
                never invents a state.
              </p>
            </div>
          ) : (cases.data ?? []).length === 0 ? (
            <p className="text-sm text-muted-foreground">
              No cases yet — <code className="font-mono text-xs">facty case init &lt;id&gt; --bundle &lt;dir&gt;</code>{" "}
              starts one.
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
