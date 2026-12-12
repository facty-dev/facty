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

## Update (2026-12-12): the abductive model in Postgres, and the format question closed

Two things were settled in practice that this record did not name.

**The judgement projects into Postgres, and the projection is abductive.** A review
record stays an artifact under `.facty/reviews/`, and the dashboard additionally
writes `judgement_runs` and `judgement_frames`: one row per review, one per frame,
with the frame's slots in `hstore` (`claim`, `observed` today). A new slot costs no
migration, and the claim ledger — which claim fires most, whether evidence ever
retires it — is one grouped query. That is the same shape ADR-0024 gives a
judgement on paper: claims, what was observed, survivors. So the abductive model
is in Postgres at the level a product needs to count it, while git keeps the record
that replays.

**The ontology format question is closed, by decision.** Standards interop — RDF,
OWL, SHACL, JSON-LD, Apache Ossie — is out of scope. The
[spike](../research/spike-portable-ontology-format-2026-12-12.md) found the useful
part of those specifications is conventions (a closed root, a version pin,
namespaces, an annotation bag) and that adopting the stack would cost the three
properties this repository sells: offline replay, byte-level signing and reviewable
diffs. What the engine needs is its own data model read and judged, not another
ontology language.

The consequence worth carrying forward: the ontology's induced knowledge has to be
*typed* before anything can judge with it. Eight Python-era documents in
`.facty/ontologies/` hold calibrated priors (`{claim, rate, sample, source}`) and
exemptions (`{claim, scope, source}`) that no code reads, because the Rust shape kept
four glob fields and dropped the rest. That is the outstanding work on this record's
own terms — the rules engine reading what the ontology learned — and it is a typing
job, not a format migration.

**Done the same day (2026-12-12), and it explains rather than decides.** `Ontology`
now carries `build`, `priors` and `exemptions`, with the Python-era spellings
(`convention`, `observed_rate`, `sample_size`, `condition`) as deserialization
aliases so the eight documents read unchanged. An exemption whose `scope.paths`
cover *every* changed path appears in `Decision.explanations` and in the trace, with
the pull request that shows it in use, and never among `reasons`: the verdict is
still the rules'. `Decision` skips the field when empty, so every decision pinned
before it existed still serializes byte for byte.

The model's part is authoring, not judging: `facty ontology scope` asks once, through
the same client and cache as everything else (ADR-0026), what globs a prose condition
covers, and writes nothing. A scope becomes an exemption through a person's edit,
which is what keeps the short-circuiting reading of an exemption — "this change may
pass" — a policy decision rather than something a model proposed and nobody read.
