<script>
  // The verdict as an answer card: the conclusion first and biggest, what
  // backs it as a readable list, the ruled-out explanations collapsed
  // behind one click. The PR-comment UX patterns, applied to the case view.
  import { ui } from "./store.svelte.js";
  import { Badge } from "$lib/components/ui/badge/index.js";

  const pct = (s) => Math.round((s ?? 0) * 100);
</script>

{#if ui.conclusion}
  <div class="rounded-xl border-l-4 border-[color:var(--proven)] bg-muted/30 p-5">
    <div class="text-xs font-medium uppercase tracking-wide text-muted-foreground">
      The conclusion
    </div>
    <p class="mt-1.5 text-xl font-semibold leading-snug">{ui.conclusion.statement}</p>
    <p class="mt-2 text-sm text-muted-foreground">
      backed by {ui.conclusion.support} independent check{ui.conclusion.support === 1 ? "" : "s"}
      {#if ui.ruledOut.length} · {ui.ruledOut.length} alternative{ui.ruledOut.length === 1 ? "" : "s"} ruled out{/if}
    </p>

    {#if ui.ranking.length}
      <div class="mt-4 space-y-2">
        <div class="text-sm font-medium">How the explanations stack up</div>
        {#each ui.ranking as r}
          {@const h = ui.byType("Hypothesis").find((x) => x.id === r.hypothesis)}
          <button class="w-full rounded-lg border p-2.5 text-left hover:bg-muted/50"
                  onclick={() => ui.selectHypothesis(r.hypothesis)}>
            <div class="flex items-center gap-2">
              {#if r.hypothesis === ui.verdict?.winner}
                <Badge class="shrink-0">best explanation</Badge>
              {:else if r.status === "pruned" || h?.status === "pruned"}
                <Badge variant="outline" class="shrink-0">ruled out</Badge>
              {/if}
              <span class="min-w-0 flex-1 truncate text-sm" class:line-through={h?.status === "pruned"}>
                {h?.statement || r.hypothesis}
              </span>
              <span class="shrink-0 text-xs tabular-nums text-muted-foreground">{pct(r.score)}%</span>
            </div>
            <div class="mt-1.5 h-1.5 overflow-hidden rounded-full bg-muted">
              <div class="h-full rounded-full bg-[color:var(--proven)]" style="width: {pct(r.score)}%"></div>
            </div>
          </button>
        {/each}
      </div>
    {/if}
  </div>
{:else if ui.questions.length}
  <div class="rounded-xl border p-5">
    <div class="text-xl font-semibold">A few questions first</div>
    <p class="mt-1.5 text-sm text-muted-foreground">
      Answer the questions below — the conclusion appears here once the evidence is in.
    </p>
  </div>
{:else}
  <div class="rounded-xl border p-5">
    <div class="text-xl font-semibold">Everything needed is in</div>
    <p class="mt-1.5 text-sm text-muted-foreground">
      Press <b>Run the investigation</b> above — the conclusion appears here.
    </p>
  </div>
{/if}

{#if ui.ruledOut.length}
  <details class="mt-3 rounded-xl border p-4 text-sm">
    <summary class="cursor-pointer font-medium">
      What the evidence rules out ({ui.ruledOut.length})
    </summary>
    <ul class="mt-2 space-y-2">
      {#each ui.ruledOut as r}
        <li class="rounded-lg border p-2.5">
          <div class="text-muted-foreground line-through">{r.statement}</div>
          <div class="mt-1 text-xs">{r.why}</div>
        </li>
      {/each}
    </ul>
  </details>
{/if}
