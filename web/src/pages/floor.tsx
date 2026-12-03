import { useState } from "react"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Table, TableBody, TableCell, TableHead, TableHeader, TableRow,
} from "@/components/ui/table"
import { AlertTriangle, CheckCircle2, Copy, Package } from "lucide-react"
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

function PackRow({ id, title, version }: { id: string; title?: string; version: string }) {
  const [copied, setCopied] = useState(false)
  const command = `facty case init ${id} --bundle bundles/${id}`
  return (
    <div
      data-testid="pack-row"
      className="flex flex-col gap-2 border-b py-3 last:border-0 sm:flex-row sm:items-center sm:justify-between"
    >
      <div>
        <p className="text-sm font-medium">{title ?? id}</p>
        <p className="font-mono text-xs text-muted-foreground">{command}</p>
      </div>
      <div className="flex items-center gap-2">
        <Badge variant="outline" className="font-mono text-[10px]">v{version}</Badge>
        <Button
          variant="outline"
          size="sm"
          className="h-7 font-mono text-xs"
          onClick={() =>
            navigator.clipboard
              .writeText(command)
              .then(() => setCopied(true))
              .catch(() => setCopied(false))
          }
        >
          {copied ? (
            <>
              <CheckCircle2 className="size-3" /> Copied
            </>
          ) : (
            <>
              <Copy className="size-3" /> Copy command
            </>
          )}
        </Button>
      </div>
    </div>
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
          hint={
            cases.isError
              ? "storage isn't set up yet — see below"
              : "one case is one piece of work, saved with its own history"
          }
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
          {cases.isError ? (
            <CardTitle className="flex items-center gap-2 text-base">
              <AlertTriangle className="size-4 text-destructive" />
              Cases can't load yet
            </CardTitle>
          ) : (cases.data ?? []).length === 0 ? (
            <CardTitle className="flex items-center gap-2 text-base">
              <Package className="size-4 text-muted-foreground" />
              Start your first case
            </CardTitle>
          ) : (
            <CardTitle className="flex items-center gap-2 text-base">
              <Package className="size-4 text-muted-foreground" />
              Cases
            </CardTitle>
          )}
        </CardHeader>
        <CardContent>
          {cases.isLoading ? (
            <p className="text-sm text-muted-foreground">Reading your cases…</p>
          ) : cases.isError ? (
            <div className="flex flex-col gap-3 text-sm">
              <p>
                Facty saves cases in a local storage area on this machine, and it looks like
                that area hasn't been set up yet. Set it up once and every case after that is
                saved with its full history.
              </p>
              <p>
                Run <code className="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">./facty init-db</code>{" "}
                in the facty folder, then reload this page.
              </p>
              <details className="text-xs text-muted-foreground">
                <summary className="cursor-pointer select-none">Show the exact error</summary>
                <p className="mt-2 font-mono">{String(cases.error.message)}</p>
              </details>
            </div>
          ) : (cases.data ?? []).length === 0 ? (
            <div className="flex flex-col gap-2">
              <p className="text-sm text-muted-foreground">
                A case is one piece of work on a knowledge pack — a fraud investigation, an
                outage analysis, a claim. Pick a pack, copy the command, run it.
              </p>
              {bundles.data?.map((b) => (
                <PackRow key={b.id} id={b.id} title={b.title} version={b.version} />
              ))}
              <p className="mt-2 text-xs text-muted-foreground">
                Want to point facty at your own repository? That flow is in progress.
              </p>
            </div>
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
