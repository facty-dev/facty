<script>
  // The case graph: facts, rules, and the derivation edges between them —
  // the reasoning as one picture. Click a node for its details; the fact
  // detail runs a scoped WOQL query through the gateway (woql.js) and falls
  // back to the locally loaded derivations if the query can't run.
  import { onDestroy } from "svelte";
  import { forceSimulation, forceX, forceY, forceCollide, forceLink, forceManyBody } from "d3-force";
  import { ui } from "./store.svelte.js";
  import { derivationsFor } from "./woql.js";
  import { Badge } from "$lib/components/ui/badge/index.js";

  const W = 860, H = 340;
  let nodes = $state([]);
  let edges = $state([]);
  let selectedNode = $state(null);
  let detail = $state(null);   // { kind, doc, chain? }
  let sim;

  $effect(() => {
    // reading ui.docs re-runs the layout when the case updates (SSE push)
    const facts = ui.byType("Fact");
    const rules = ui.byType("Rule");
    const derivations = ui.byType("Derivation");
    ui.case; ui.docs;

    const byId = Object.fromEntries(facts.map((f) => [f.id, f]));
    const ns = [
      ...facts.map((f) => ({
        id: f.id, kind: "fact", label: f.predicate, doc: f,
        x: 170, y: H / 2,
      })),
      ...rules.map((r) => ({
        id: "rule:" + r.id, kind: "rule", label: r.id.replace(/^r-/, ""), doc: r,
        x: W / 2, y: H / 2,
      })),
    ];
    const index = Object.fromEntries(ns.map((n, i) => [n.id, i]));
    const es = [];
    for (const d of derivations) {
      const r = "rule:" + d.rule;
      if (index[r] === undefined) continue;
      for (const p of d.via || [])
        if (index[p] !== undefined) es.push({ source: index[p], target: index[r], kind: "premise" });
      if (index[d.fact] !== undefined) es.push({ source: index[r], target: index[d.fact], kind: "conclusion" });
    }
    if (sim) sim.stop();
    sim = forceSimulation(ns)
      .force("link", forceLink(es).distance(70).strength(0.25))
      .force("colX", forceX((n) => (n.kind === "fact" ? 170 : W / 2 + 120)).strength(0.12))
      .force("y", forceY(H / 2).strength(0.08))
      .force("collide", forceCollide(24))
      .force("charge", forceManyBody().strength(-120))
      .stop();
    for (let i = 0; i < 200; i++) sim.tick();
    nodes = ns;
    edges = es;
  });

  onDestroy(() => sim?.stop());

  const factValue = (f) =>
    f.valueString ?? f.valueNum ?? f.valueBool ?? f.value ?? "";

  async function select(node) {
    selectedNode = node.id;
    if (node.kind === "fact") {
      detail = { kind: "fact", doc: node.doc, chain: null };
      try {
        const chain = await derivationsFor(ui.case, node.doc.id);
        detail = { kind: "fact", doc: node.doc, chain };
      } catch {
        const d = ui.byType("Derivation").find((x) => x.fact === node.doc.id);
        detail = { kind: "fact", doc: node.doc, chain: d || null };
      }
    } else if (node.kind === "rule") {
      const fired = ui.byType("Derivation").filter((d) => d.rule === node.doc.id);
      detail = { kind: "rule", doc: node.doc, fired };
    }
  }
</script>

<svg width="100%" viewBox="0 0 {W} {H + 26}" class="rounded-lg bg-muted/30">
  <defs>
    <marker id="arrow" viewBox="0 0 10 10" refX="18" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 0 0 L 10 5 L 0 10 z" fill="var(--muted-foreground)" />
    </marker>
  </defs>
  {#each edges as e (e.source + "-" + e.target)}
    {@const s = nodes[e.source]}
    {@const t = nodes[e.target]}
    <line x1={s.x} y1={s.y} x2={t.x} y2={t.y}
          stroke={e.kind === "conclusion" ? "var(--proven)" : "var(--muted-foreground)"}
          stroke-width={e.kind === "conclusion" ? 2 : 1}
          opacity={e.kind === "conclusion" ? 0.7 : 0.35}
          marker-end="url(#arrow)" />
  {/each}
  {#each nodes as n (n.id)}
    <g class="cursor-pointer" onclick={() => select(n)}>
      {#if n.kind === "fact"}
        <circle cx={n.x} cy={n.y} r={selectedNode === n.id ? 13 : 10}
                fill="var(--proven)" opacity={0.8}
                stroke={selectedNode === n.id ? "var(--ring)" : "none"} stroke-width="3" />
        <text x={n.x} y={n.y + 3.5} text-anchor="middle" font-size="9" font-weight="700"
              fill="var(--background)">{n.doc.id}</text>
        <text x={n.x} y={n.y + 24} text-anchor="middle" font-size="9.5" class="fill-muted-foreground">
          {n.label}
        </text>
      {:else}
        <rect x={n.x - 9} y={n.y - 9} width="18" height="18" rx="3" transform="rotate(45 {n.x} {n.y})"
              fill="var(--open)" opacity={0.75}
              stroke={selectedNode === n.id ? "var(--ring)" : "none"} stroke-width="3" />
        <text x={n.x} y={n.y + 3.5} text-anchor="middle" font-size="9" font-weight="700"
              fill="var(--background)">{n.label.slice(0, 2)}</text>
        <text x={n.x} y={n.y + 26} text-anchor="middle" font-size="9.5" class="fill-muted-foreground">
          {n.label}
        </text>
      {/if}
    </g>
  {/each}
  <g transform="translate(10, {H + 8})" font-size="10" class="fill-muted-foreground">
    <circle cx="6" cy="4" r="6" fill="var(--proven)" />
    <text x="17" y="7">fact — what the evidence says</text>
    <rect x="150" y="-2" width="11" height="11" rx="2" fill="var(--open)" />
    <text x="167" y="7">rule — the fixed check that connects them</text>
    <line x1="330" y1="4" x2="356" y2="4" stroke="var(--proven)" stroke-width="2" marker-end="url(#arrow)" />
    <text x="362" y="7">a rule concluded this fact</text>
    <line x1="480" y1="4" x2="506" y2="4" stroke="var(--muted-foreground)" stroke-width="1" opacity="0.6" marker-end="url(#arrow)" />
    <text x="512" y="7">this evidence went into a rule</text>
  </g>
</svg>

{#if detail?.kind === "fact"}
  <div class="mt-2 rounded-lg border p-3 text-sm">
    <div class="flex flex-wrap items-baseline gap-2">
      <span class="font-semibold">{detail.doc.subject} {detail.doc.predicate}</span>
      <code class="rounded bg-muted px-1.5 py-0.5 text-xs">{factValue(detail.doc)}</code>
      <Badge variant="outline" class="text-[11px]">{Math.round((detail.doc.confidence ?? 1) * 100)}% confidence</Badge>
    </div>
    {#if detail.doc.source}
      <div class="mt-1 text-xs text-muted-foreground">from {detail.doc.source}</div>
    {/if}
    {#if detail.chain}
      <div class="mt-2 text-xs">
        Derived by rule <code class="rounded bg-muted px-1">{detail.chain.rule}</code>
        from {detail.chain.via.length} piece{detail.chain.via.length === 1 ? "" : "s"} of evidence
        ({detail.chain.via.join(", ")}) — asked of the database directly, not from the loaded page.
      </div>
    {:else}
      <div class="mt-2 text-xs text-muted-foreground">
        Sensed or answered directly — no rule derived it.
      </div>
    {/if}
  </div>
{:else if detail?.kind === "rule"}
  <div class="mt-2 rounded-lg border p-3 text-sm">
    <div class="font-semibold">{detail.doc.id}</div>
    <div class="mt-1 text-xs text-muted-foreground">
      Concluded {detail.fired.length} fact{detail.fired.length === 1 ? "" : "s"} on this case
      ({detail.fired.map((d) => d.fact).join(", ") || "none yet"}).
    </div>
  </div>
{/if}
