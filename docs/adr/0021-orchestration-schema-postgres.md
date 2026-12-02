# ADR-0021: The orchestration schema is Postgres-backed relational state

**Status:** accepted (2026-12-02) — the storage split, named before the
factory-floor build needs it.

## Context

ADR-0019 settles the decision layer (git as system of record, LadybugDB
as the session query view). ADR-0020 settles the product surface (the
ops registry as the contract; the dashboard as the factory window). The
supervisory state a many-agent factory needs — runs, agents, sessions,
activity streams — is a different workload from either: high-churn,
transactional, operational. Details of Postgres interop are deferred;
this ADR only fixes the boundary.

## The decision

**Three stores, each in its natural role:**

1. **Git** — the system of record for decision artifacts (facts,
   rules, verdicts, derivations, ontologies), per ADR-0019.
2. **LadybugDB** — the session query view over those artifacts, behind
   the gateway's read routes, per ADR-0019.
3. **Postgres** — the orchestration schema: runs, agents, sessions,
   activity streams. High-churn supervisory state — the workload
   git-as-record is worst at (churn bloats commit history) and
   Postgres is native at. **Deferred but possible:** a single Postgres
   per deployment hosting both this schema and (pg_ladybug mode 2) the
   Ladybug artifact view — two logical stores, one process, never
   conflated (deps-log, pg_ladybug survey).

**The boundary rule:** anything that must replay with the verdict
stays an artifact in git (Turn docs today are exactly this — they are
part of the case's audit story). Anything supervisory — does a run
exist, is an agent alive, what is queued — is orchestration state in
Postgres. Nothing is double-tracked in both.

**The API stance:** the web UI never integrates any store deeply and
never integrates LadybugDB at all — it talks to the standard backend
API (ADR-0020's ops registry), which routes artifact ops to
git/Ladybug and orchestration ops to Postgres. The registry gains
orchestration routes under the same contract discipline; the
factory-floor view reads them.

## Consequences

- The dashboard's live-agent surface (case grid, run status, activity
  feed) is a Postgres read through the API — not a case-branch scan.
- Orchestration tables live behind normal migrations in the facty
  deployment; schema details are deferred to the factory-floor build.
- ADR-0020's "deliberately not built" list is unchanged: auth,
  billing, teams, cloud sync remain future-tier. Postgres here is the
  local single-tenant factory's own operational store, not a
  multi-tenant feature.
