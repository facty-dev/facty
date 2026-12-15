# Architecture — one binary, three stores, two surfaces

> **Status:** describes the tree as it is on 2026-12-12. The gondolin/pi isolation
> model this page once described is retired (ADR-0005); so are TerminusDB, Dagster
> and pydantic-ai (ADR-0019 and the Rust port). The triadic runtime (ADR-0010) was
> proposed and never built. What shipped is below, and the last section says what
> did not.
>
> **This page is the implementation.** For the same system at stack granularity —
> which choices are invariants and which are this tree's ecosystem picks, and what a
> cleanroom port must reproduce — read [STACK.md](STACK.md).

## The shape

```
┌──────────────────────────── surfaces ─────────────────────────────┐
│  `facty <op>` (CLI, ADR-0004)      `facty mcp` (stdio, tools/*)    │
│  dashboard: crates/facty-serve (Laravel-Rust + Postgres, ADR-0023) │
│                          │                                        │
│                   the ops registry                                │
│        crates/facty-cli/src/ops.rs — one table, two surfaces       │
└──────────────────────────┬─────────────────────────────────────────┘
                           ▼
┌──────────────────────── the binary ───────────────────────────────┐
│ facty-engine   rules, constraints, claims/falsifiers — no LLM,     │
│                no clock, no network (tests/purity.rs enforces it)  │
│ facty-gate     the review gate; sensing + proposing (one HTTP      │
│                client, one disk cache)                             │
│ facty-bundle   signed packs (Ed25519)      facty-author  the loop  │
│ facty-store    git-backed stores            facty-git   worktrees  │
│ facty-model    the artifact types           facty-forge GitHub API │
└──────────────────────────┬─────────────────────────────────────────┘
                           ▼
┌──────────────────────── the stores ───────────────────────────────┐
│ git        system of record: cases on branches, strategy/tree.json, │
│            .facty/reviews/, .facty/runs/ (ADR-0019)                │
│ fact index  the entailments of those artifacts, cached by hash      │
│             and rebuilt on change; never a store of its own (0027)  │
│ Postgres   the dashboard's projection: one table per node, one      │
│            frame per claim, ltree paths, hstore slots (ADR-0025)    │
└────────────────────────────────────────────────────────────────────┘
```

The arrow from surfaces to binary is the product claim: the CLI and the MCP server
call the same functions, so they cannot drift, and `facty ops` prints the table a
test checks both directions against.

## Where an agent run sits

```
facty run EXP-3 ──► scripts/vibe-harness.sh ──► vibe -p (one attempt per turn)
   │                     │                            │
   │                     │ brief on stdin             ├─ reads the spec
   │                     │ cwd = the worktree         ├─ writes source + test
   │                     └─ VIBE_ACTIVE_MODEL from     └─ runs the tests
   │                        .vibe/config.toml
   ├─ stops only when: tests pass, the gate does not refuse, and the diff
   │  touches the ontology's source and tests
   └─ records .facty/runs/EXP-3.json + the harness log per attempt
```

`scripts/vibe-guard.sh` denies push, commit, reset, `worktree add` and `rm -rf`
through a `pre_tool` hook, so a loop cannot publish. Publishing is
`--push`/`--open-pr`, and merging is a human act or the `auto-merge` label with a
`.facty/auto-merge.json` policy file.

## Isolation and secrets, as they actually stand

- **Today:** an agent run is isolated by Vibe's own permission model on the host
  (approval policy, `outside_workdir`, per-tool allow/deny) plus the guard hook.
  That is weaker than a VM, and it is what runs.
- **Pending:** the SmolVM image. The root `Dockerfile`, `compose.yaml` and
  `entrypoint.sh` were deleted with the Python tree (`b4a62dc`), so no command in
  this repo builds one. When it returns the shape is one machine per workspace,
  booted from that image, no docker-in-docker inside, egress on an explicit
  allow-list (api.mistral.ai, registry.npmjs.org, api.uprelic.com), and the guest
  sees `MISTRAL_API_KEY=<placeholder>` while the host substitutes the real value
  (ADR-0005's open item).
- **Secrets:** never in a log, a file, a commit or a fixture. Local dev reads the
  subscription token from `~/.pi/agent/auth.json`; a production `MISTRAL_API_KEY`
  wins over it.

## What did not ship, and what replaced it

| Proposed | Status | What stands instead |
|---|---|---|
| gondolin/pi sessions (ADR-0001) | retired, ADR-0005 | Vibe CLI, guarded by a hook |
| TerminusDB as the store (ADR-0005, ADR-0009) | retired, ADR-0019 | git is the system of record; the query view became a cache (ADR-0027) |
| Dagster evidence pipelines (ADR-0010 triadic) | never built | `facty adopt` induces the ontology; the gate senses a diff |
| pydantic-ai for sensing (ADR-0005) | replaced by Rust | one `ureq` client in `facty-gate/src/sense.rs`, same cache contract |
| the triadic runtime's `facty serve` | never built | the CLI, the MCP server, and the dashboard in `crates/facty-serve` |
| turn dispatcher with per-turn `Step.mode` | roadmap | the `facty run` loop plus the ops registry |
| provider abstraction (rule 11) | policy only | one hardcoded endpoint; the shim is ADR-0026's named experiment |

## Why socket-path-only mattered (historical, ADR-0001)

Under gondolin's pid-based session GC, sandbox signal failures could delete live
sessions' registry files; socket-path IPC avoided it. SmolVM machines are
addressable by name, so the issue does not arise; the rule's spirit (never signal
foreign processes from a sandbox) still applies.
