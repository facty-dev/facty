# ADR-0022 — The web app is one React SPA; the floor app absorbs the case surfaces

**Date:** 2026-12-02
**Status:** accepted (PO direction, discovery session)
**Supersedes:** [ADR-0011](0011-web-ui-stack-svelte-static-build.md) on the
framework choice. ADR-0011's hard constraints carry over unchanged.
**Related:** [ADR-0020](0020-ops-registry-product-contract-dashboard-factory-window.md)
(the ops registry is the contract; the dashboard is the factory window),
[ADR-0021](0021-orchestration-schema-postgres.md) (the schema the floor
reads), the discovery round
([docs/discovery/ost.md](../discovery/ost.md) — the floor view and its
UI-borrowing ledger; task 006).

## Context

ADR-0011 chose Svelte 5 + Vite for the case UI (questionnaire, bullseye,
hypothesis graph, proof tree) under constraints that remain law: zero
runtime egress — every JS byte baked into the image at build time; a
static dist served by the stdlib gateway; no logic in the UI (ADR-0010);
one op set behind `facty serve`; permissive licenses only.

The floor app is a different shape: a dashboard — case grid, activity
feed, needs-you queue, timelines, spend, and the OST tree screen
(ADR-0020 build order #1). ADR-0011's own survey found no well-maintained
Svelte-native admin shell; the floor would pay that assembly cost.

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

The prototype's case surfaces are absorbed into the floor app rather
than rebuilt beside it: proof tree → the verdict view, questionnaire →
the PO gate screen, hypothesis graph and bullseye → case detail. The
Svelte prototype was retired immediately on this decision (PO direction):
`web/` is deleted, `facty serve` serves the API plus a pointer page until
the scaffold lands, and `make demo-ui` re-points when the floor app does.

## Why React over staying on Svelte

1. **Agent-buildability.** React + TypeScript is the best-covered
   frontend surface in model training data, and shadcn/ui ships copy-in
   source agents edit directly — the same ownership argument ADR-0011
   made for shadcn-svelte, with a larger bench behind it. The factory
   dogfoods its own product by building this UI with agents.
2. **The floor's hardest screens have mature React-first libraries:**
   TanStack Table for the grid, React Flow for the tree. The surveyed
   dashboards (Fusion, eve) are React-ecosystem-shaped, so the OST
   round's UI-borrowing ledger ports component-for-component.
3. **The trade ADR-0011 weighed was a different one.** A thin client for
   the case demo favored Svelte's smaller payload; the floor is
   table/queue/dashboard-shaped, and the ~130KB gz react-dom cost is
   noise next to the bench it buys.

Everything hard from ADR-0011 is preserved: baked assets, gateway-served
statics, no UI logic, parity with the CLI and MCP, permissive licenses,
no vendor SDKs, source in git as the source of truth. One amendment,
found building the scaffold: the build uses an absolute `base: "/"`
instead of ADR-0011's relative base — the gateway always serves the SPA
at the root, and a relative base breaks deep links (at `/cases/x`,
`./assets/…` resolves to `/cases/assets/…`, which falls back to HTML
instead of the script).

## Considered options

- **Stay on Svelte 5 + shadcn-svelte.** Keeps the prototype kit; thinner
  bench for table and graph screens; the floor app — the product surface —
  pays the assembly cost ADR-0011's survey documented. Rejected.
- **htmx / server templates.** Not an SPA; rejected on the PO's
  constraint.
- **Two apps (keep the Svelte case UI; add a React floor).** Two builds,
  two kits, two API clients over the same registry. Rejected.

## Consequences

- `web/` is re-scaffolded (T0.2 in task 006); the prototype itself was
  deleted outright on this decision (PO direction, 2026-12-02) — its
  API-client and SSE patterns are recovered from git history into the
  scaffold; the `web/dist` serving path is untouched.
- The gateway, every op, and MCP parity are untouched — the UI stays a
  client of the registry (ADR-0020).
- The case-demo surfaces live on the floor app's roadmap (verdict view,
  PO gate, case detail), not on a separate build.
- The image build's builder stage moves to pnpm; the runtime image still
  gets only `web/dist` — no node, no runtime egress.
