# ADR-0020: The ops registry is the product contract; the dashboard is the factory window

**Status:** accepted (2026-12-02)

## Context

ADR-0019 settles the substrate (git as system of record, LadybugDB as
the embedded session view). Left open: the shape of the web UI and the
CRUD layer under the new substrate, with two constraints — a future
**paid superset** must be hostable without forking the product, and
the OSS dashboard must stay **purely for the end user** running a
neurosymbolic software factory with many parallel agents. No
reinventing generic tooling.

## The decision

1. **The ops registry is the versioned product contract.** Every
   client — CLI, web UI, MCP server, and any future hosted tier —
   speaks the same op set (`/api/ops`, ADR-0010 §4 parity). The
   registry is the API; changes to it are the only breaking changes.
   The gateway (stdlib, thin transport) stays the single process the
   browser talks to; the browser never sees the store, its files, or
   any credentials — unchanged by ADR-0019.
2. **The hosted superset is a tier above the contract, not a fork.**
   A paid service adds its own routes at its edge — accounts, teams,
   billing, cloud sync, cross-repo coordination — and runs per-tenant
   facty gateways underneath, speaking the same registry. The OSS
   core stays single-tenant by design (git is per-org); multi-tenancy
   and its plumbing (auth, billing — off-the-shelf, not built here)
   belong to that tier. Nothing closed leaks into the dashboard.
3. **The dashboard is the factory window** — the human's supervision
   surface for many parallel agents: the case grid, the verdict feed,
   live agent activity over the SSE watch, the case graph, the
   feedback channel. Read-mostly by design: agents write through ops.
4. **CRUD is schema-driven and edit-through-ops.** The artifact types
   live in `schema.py`; the UI generates per-type artifact views from
   the schema (the FrameViewer pattern borrowed from auto-ontology's
   console — ideas, not code). No hand-written per-type forms, no ORM,
   no generic CRUD framework. Every mutation is an ops call — which
   under ADR-0019 is a git commit. Schema validation sits at the ops
   boundary (the gateway is the only writer), per ADR-0019.
5. **The query path stays one route.** `/api/query` remains the LLM/
   UI read surface; its payload follows the substrate (the ADR-0019
   migration swaps the WOQL payload for the gateway-validated Cypher
   form). One route, one guard (read-only), any client.

## What we deliberately do not build

Auth, billing, team management, cloud sync, generic admin panels, an
ORM. The component kit the dashboard already has (Svelte + shadcn-
svelte + the shadcn primitives) is the generic tooling; the paid
tier's plumbing will be off-the-shelf at its own edge when it exists.

## Consequences

- The commercial architecture costs nothing today and is already
  load-bearing (parity by construction).
- Contract discipline: op additions are safe; op changes are version
  events on the registry. `/api/ops` is the compatibility list.
- The UI's data flow never forks: view models derive from ops
  responses and the schema — the factory view, the artifact views,
  and the graph all read the same gateway.
- The ADR-0019 migration touches the UI exactly once (the query
  payload), because the UI never knew the substrate in the first
  place.

## Build order (the implementation this enables)

1. The factory-floor view — the dashboard home: all cases, live
   agent turns and verdicts (SSE), the feed a supervisor scans.
2. Schema-driven artifact views — typed lists/forms from schema.py,
   edit-through-ops, the FrameViewer pattern in Svelte.
3. The substrate migration's single UI touch: the `/api/query`
   payload swap (part of the ADR-0019 program).
