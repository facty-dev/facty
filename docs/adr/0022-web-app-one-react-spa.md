# ADR-0022 — The web app is one React SPA; the dashboard absorbs the case surfaces

**Date:** 2026-12-02
**Status:** superseded by [ADR-0023](0023-web-stack-laravel-rust-templates.md)
on 2026-12-11 (the gateway and the page layer are Rust and templates). Accepted
2026-12-02 by PO direction in the discovery session; superseded when the Python
gateway this SPA spoke to was deleted with the port.
**Supersedes:** [ADR-0011](0011-web-ui-stack-svelte-static-build.md) on the
framework choice. ADR-0011's hard constraints carry over unchanged.
**Related:** [ADR-0020](0020-ops-registry-product-contract-dashboard-factory-window.md)
(the ops registry is the contract; the dashboard is the factory window),
[ADR-0021](0021-orchestration-schema-postgres.md) (the schema the dashboard
reads), the discovery round
([docs/discovery/ost.md](../discovery/ost.md) — the dashboard and its
UI-borrowing ledger; task 006).

## Context

ADR-0011 chose Svelte 5 + Vite for the case UI (questionnaire, bullseye,
hypothesis graph, proof tree) under constraints that remain law: zero
runtime egress — every JS byte baked into the image at build time; a
static dist served by the stdlib gateway; no logic in the UI (ADR-0010);
one op set behind `facty serve`; permissive licenses only.

The dashboard is a different shape: a dashboard — case grid, activity
feed, needs-you queue, timelines, spend, and the OST tree screen
(ADR-0020 build order #1). ADR-0011's own survey found no well-maintained
Svelte-native admin shell; the dashboard would pay that assembly cost.

PO direction (2026-12-02): no commitment to the current stack; the
constraints that matter are SPA plus the current APIs. The factory also
builds its own UI with coding agents, so agent coverage of a stack is a
buildability fact, not a preference.

## Decision

One web app: **React 19 + TypeScript + Vite**, compiled at image build to
`web/dist/`, served by `facty serve` unchanged. Kit: **Tailwind v4 +
shadcn/ui** (copy-in source components we own), **TanStack Query** (the
ops/SSE client), **TanStack Table** (the case grid), **React Flow** (the
OST tree screen). **pnpm** (the house JS convention). Versions verified
against primary sources and logged in the deps-log when the scaffold
lands (rule 8); all kit licenses permissive (MIT).

The prototype's case surfaces are absorbed into the dashboard rather
than rebuilt beside it: proof tree → the verdict view, questionnaire →
the PO gate screen, hypothesis graph and bullseye → case detail. The
Svelte prototype retires when the absorbing screens land, and
`make demo-ui` re-points then.

## Why React over staying on Svelte

1. **Agent-buildability.** React + TypeScript is the best-covered
   frontend surface in model training data, and shadcn/ui ships copy-in
   source agents edit directly — the same ownership argument ADR-0011
   made for shadcn-svelte, with a larger bench behind it. The factory
   dogfoods its own product by building this UI with agents.
2. **The dashboard's hardest screens have mature React-first libraries:**
   TanStack Table for the grid, React Flow for the tree. The surveyed
   dashboards (Fusion, eve) are React-ecosystem-shaped, so the OST
   round's UI-borrowing ledger ports component-for-component.
3. **The trade ADR-0011 weighed was a different one.** A thin client for
   the case demo favored Svelte's smaller payload; the dashboard is
   table/queue/dashboard-shaped, and the ~130KB gz react-dom cost is
   noise next to the bench it buys.

Everything hard from ADR-0011 is preserved: baked assets, gateway-served
statics (`base: "./"` relative builds), no UI logic, parity with the CLI
and MCP, permissive licenses, no vendor SDKs, source in git as the source
of truth.

## Considered options

- **Stay on Svelte 5 + shadcn-svelte.** Keeps the prototype kit; thinner
  bench for table and graph screens; the dashboard — the product surface —
  pays the assembly cost ADR-0011's survey documented. Rejected.
- **htmx / server templates.** Not an SPA; rejected on the PO's
  constraint.
- **Two apps (keep the Svelte case UI; add a React dashboard).** Two builds,
  two kits, two API clients over the same registry. Rejected.

## Consequences

- `web/` is re-scaffolded (T0.2 in task 006); the prototype's API client
  and SSE patterns port; the `web/dist` serving path is untouched.
- The gateway, every op, and MCP parity are untouched — the UI stays a
  client of the registry (ADR-0020).
- The case-demo surfaces live on the dashboard's roadmap (verdict view,
  PO gate, case detail), not on a separate build.
- The image build's builder stage moves to pnpm; the runtime image still
  gets only `web/dist` — no node, no runtime egress.
