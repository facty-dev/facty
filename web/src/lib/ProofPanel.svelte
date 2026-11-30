<script>
  // The proof chain behind one explanation, as an indented tree: each row
  // is a step — what the rule needed, and the fact or rule that satisfied
  // it. The raw text version lives in the case docs; this is the same
  // tree, readable.
  import { ui } from "./store.svelte.js";
  import { Badge } from "$lib/components/ui/badge/index.js";

  function rows(tree, depth = 0, out = []) {
    if (!tree) return out;
    const goal = `${tree.goal?.subject ?? "?"} ${tree.goal?.predicate ?? "?"}`;
    if (tree.by === "fact") {
      out.push({ depth, goal, by: "fact", ref: tree.fact, source: tree.source });
    } else {
      out.push({ depth, goal, by: "rule", ref: tree.rule, fact: tree.fact });
      for (const p of tree.premises || []) rows(p, depth + 1, out);
    }
    return out;
  }
</script>

{#if ui.selected && ui.proofs[ui.selected]}
  {#each ui.proofs[ui.selected] as p}
    <div class="my-2 rounded-lg border p-2.5">
      <div class="flex flex-wrap items-center gap-2">
        <Badge variant={p.provable ? "default" : "destructive"}>
          {p.provable ? "proven" : "not provable yet"}
        </Badge>
        <code class="text-xs">
          {p.claim.subject} {p.claim.predicate} =
          {p.claim.valueBool ?? p.claim.valueNum ?? p.claim.valueString ?? "*"}
        </code>
      </div>
      {#if p.proof}
        <div class="mt-2 space-y-1">
          {#each rows(p.proof) as row, i}
            <div class="flex items-baseline gap-2" style="padding-left: {row.depth * 16}px">
              {#if row.by === "fact"}
                <span class="shrink-0 text-[10px] font-bold uppercase text-[color:var(--proven)]">fact</span>
                <code class="text-xs">{row.ref}</code>
                <span class="text-xs text-muted-foreground">{row.goal}</span>
                {#if row.source}<span class="text-[11px] text-muted-foreground">· {row.source}</span>{/if}
              {:else}
                <span class="shrink-0 text-[10px] font-bold uppercase text-[color:var(--open)]">rule</span>
                <code class="text-xs">{row.ref}</code>
                <span class="text-xs">{row.goal}</span>
                {#if row.fact}<span class="text-[11px] text-muted-foreground">→ {row.fact}</span>{/if}
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
{:else if ui.selected}
  <div class="text-sm text-muted-foreground">proving…</div>
{:else}
  <div class="text-sm text-muted-foreground">
    pick an explanation to see the chain of rules and documents behind it
  </div>
{/if}
