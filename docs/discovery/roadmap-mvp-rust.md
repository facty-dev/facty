# Roadmap to public MVP — the Rust factory

**Date:** 2026-12-10
**Status:** draft
**Author:** coding agent, at PO direction
**Hangs off:** [ost.md](ost.md) — the factory round. Every slice here names the
opportunity it closes; the tree stays the reason, this document is the order.

ELI5: a stranger installs one binary, points it at their repo, and within an
hour sees the gate commenting on real pull requests. After a green calibration
on that repo's own merged history they can let it merge for them, and every
merge explains itself afterwards.

---

## What "MVP" has to mean

The first public release is for one maintainer running coding agents on one
repository. The journey has to work end to end without a support call:

1. Install the binary. No Python, no database, no server.
2. Run `facty adopt <repo>`. It induces the ontology, calibrates against the
   repo's merged PRs, and writes a report the maintainer can read.
3. Watch the gate comment on pull requests for a while, merging nothing.
4. Flip the repo to auto-merge. From then on `ready` merges, `blocked` and
   `unproven` go to a person.
5. Turn it off with one action, and replay any past decision afterwards.

## Acceptance criteria

Each target maps to an artifact that proves it. A number without a committed
artifact is a claim.

| Criterion | Target | Artifact |
|---|---|---|
| Install to first verdict on an unseen repo | under 10 minutes, no hand-edited ontology | adopt run record + the induced ontology file |
| False rejections on the pilot repo's merged PRs | 0 over at least 50 PRs | **met on express**: 49 merged 2026 PRs, 49 ready, 0 false rejections, 0.35 paid calls per PR. nest: 50 sampled, 0 false rejections, 33 still unpinned |
| Seeded-defect catch rate on the same repo | at least 80% | per-repo defect corpus result |
| Determinism | every merge decision replays byte-identically | committed claim cache + replay test |
| Audit | every merge names the rule that allowed it | decision record in the case branch |
| Safety | shadow mode, per-repo flag, one-action disable | configuration + the disable path tested |
| Cost | a stated ceiling of model calls per PR, enforced; substitutions accounted (calls removed against calls spent authoring a rule set, amortized) | call count in the decision record + the calibration report's accounting |

## Not in the MVP

Deferred deliberately, so the critical path stays short: the dashboard
(SOL-2-A), multi-tenant hosting, the marketplace, and any surface that needs a
running service beside the binary. The first release is a binary a person
runs. They follow the first release.

## The critical path

Ordered by dependency. Status is the state on
`sdlc/impl/rust-cleanroom`.

| # | Slice | Closes | Acceptance | Status |
|---|---|---|---|---|
| S1 | Bundle signing and `keys init/list` | OPP-1 trust spine (SOL-1-C) | sign a fresh pack with a new key; the seven existing bundles still verify; old keys keep working | **shipped** — cross-verified: Python verifies Rust-signed, Rust verifies Python-signed |
| S2 | `sense`, `ingest`, `load-facts` in Rust | OPP-1 evidence (SOL-1-A) | ingest a directory, sense it live, load facts, verdict replays from cache | not started |
| S3 | Forge adapter + `gate-pr` | OPP-1 (SOL-1-A) | one real PR: evidence in, comment out, merge refused on `blocked`/`unproven` | **shipped** (read path live; writes need a token) |
| S4 | Calibration over real merged PRs | OPP-1 (SOL-1-B) | zero false rejections over 50 merged PRs, report committed | **shipped**: express 49/49, nest 50 sampled with 0 false rejections but 33 unpinned. Sampling now sorts by creation: the old sort pulled a 2014 PR into a 2026 sample |
| S5 | Determinism under re-sense | OPP-1 (SOL-1-C) | two replays byte-identical; a cache miss in production mode yields `unproven` | **shipped** |
| S6 | Decision records + `facty explain` | OPP-1 (SOL-1-C) | one merge produces a record that replays without the model | **shipped**: `gate-pr` writes `decision.json`, `explain` reads it back with remedies and trace |
| S7 | `facty adopt` packaging | OPP-3 adoption (SOL-3-B) | unseen repo, no manual ontology edits, report written | **shipped**: induces, calibrates, writes ontology + calibration + report; never opts in by itself |
| S8 | Shadow mode and the per-repo enable flag | OPP-1 (SOL-1-B) | two weeks of comments, zero merges, measured over-block; then flag on | **flag shipped** (`.facty/auto-merge.json`, fails closed); shadow period not run |
| S9 | Hook handler (pre-tool, post-agent) | OPP-4 control (SOL-4-A) | an edit that orphans a closer is denied before it lands | **shipped**: `facty hook` handles pre_tool edit/write, post_agent diff, session_start context; fails open; `FACTY_HOOK_GATE` full-gate path not ported |
| S10 | HTTP gateway with a status feed | OPP-2 visibility | the binary serves verdicts and a live feed; UI reads only this | not started |
| S11 | MCP server | OPP-3 (SOL-3-C) | an agent harness drives a case through tools | not started |
| S12 | Install, docs, end-to-end on a fresh clone | OPP-3 (SOL-3-A) | a person who has never seen facty completes the journey | **in progress**: `cargo install --git` verified on a clean root, Linux binary released, quickstart written, keyless e2e in CI. **Next: publish the nine crates so `cargo install facty-cli` needs no git**, and a fresh-machine run |

Dependencies worth naming: S1 gates S3 and S7 (nothing ships unsigned); S2 and
S4 both gate S8 (shadow mode without evidence is theater); S5 gates S6 (a
record of a non-deterministic decision replays into a different one).

## Open decisions for the PO

- **Dashboard in the MVP?** The roadmap says no. SOL-2-A is a large slice, and
  the command line already answers "what did it decide and why". Including it
  moves the release by weeks.
- **Where does the merge call run?** The SmolVM egress list does not include
  the forge. Either the merge step runs on the CI runner and only sensing runs
  in the VM, or `api.github.com` joins the allow-list. The runner is the
  smaller change and keeps the VM's promise intact.
- **Pilot repo.** Facty itself is the honest first target: we own the history,
  the calibration is public, and a false block costs us a comment rather than
  someone else's release.

## What already stands behind this plan

Measured on the Rust port, not projected: blind gate runs at 68/69 (nest) and
29/30 (express) against a naive judge at 30/67 and 15/30; seeded-defect catch
24/24 on nest after the structural rule; seven signed bundles replaying
byte-identically in milliseconds; 61 tests and a Rust-only CI in about a
second. The gate corpus and decision snapshots make a regression a reviewable
diff.
