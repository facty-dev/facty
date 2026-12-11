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

---

## Live demos on private targets (2026-12-11)

The demo has to be a genuine pull request in a genuine repository, with the bot
as the actor and a verdict a person can check. Private mirrors make that
possible during working hours; the public fork is for the scripted version
later.

### Targets

| Target | Repository | Why it is in the set |
|---|---|---|
| express | `facty-dev/lab-express` (private mirror) | small, fast to review, one language |
| nest | `facty-dev/lab-nest` (private mirror, to add) | monorepo layout, the corpus the bench measures |
| facty | `facty-dev/facty-lab` (private) | the tool reviewing its own kind of change |

A mirror, not a submodule or a copied tree: a replay has to branch from the
commit the pull request was opened against, and only the mirror keeps that
history. Push `refs/heads/*` and `refs/tags/*` explicitly — `--mirror` is
refused on the hidden `refs/pull/*` refs — then disable the inherited
workflows so facty's check stands alone.

### Cases

Each case is a (target, base, diff, description, expected verdict) tuple, kept
in the lab as `demos/cases.tsv` so the same set can be replayed against a
public fork unchanged.

| Case | Expected | What it proves |
|---|---|---|
| express#3216, the real diff | `ready` | a real merged change passes, with its test |
| a description that claims docs-only over a source diff | `blocked` (description does not match) | the claim is checked against the diff, not believed |
| a diff with an orphaned closer | `blocked` (changeset does not parse) | the mechanical layer works with no model call |
| a source change with no test | `blocked` (source change not accounted for) | coverage is judged, not assumed |
| a pull request with no pinned claim and no key | `unproven` | the gate abstains rather than guessing |

### Harness

`scripts/replay.sh` in the lab, with these properties:

- Idempotent: re-running a case replaces its branches and closes the old pull
  request, so a demo can be rehearsed repeatedly.
- Self-checking: waits for the workflow run, reads the verdict from the
  decision artifact or the comment, and exits non-zero when it differs from the
  expectation. A demo that cannot fail is not a test.
- Recorded: writes `demos/<case>.json` with the pull request URL, the verdict,
  the reasons, the calls and the tokens, so the demo leaves evidence.

### Order of work

1. The replay script and three express cases, rehearsed privately (today).
2. Add the `lab-nest` mirror and two cases there, to prove the layout handling
   on a monorepo.
3. The four negative cases (description mismatch, orphaned closer, uncovered
   source, abstention), each authored as a diff so it is reproducible.
4. A full rehearsal in one pass: every case green against its expectation, and
   the evidence files committed to the lab.
5. Only then, the public run: the same `demos/cases.tsv` against
   `facty-dev/express`, at a planned time, with the lab still available for
   anything unplanned.

### The bench against real pull requests

The harness above proves one case at a time. The goal is the same corpus the
bench measures locally, replayed as real pull requests, so a run produces the
same numbers through GitHub as it does through the local subprocess.

One run, one identity:

| Where | What carries it |
|---|---|
| Every pull request | labels `facty-bench` and `facty-run-<id>` |
| Every branch | `replay/<case>` (stable, replaced on re-run) |
| Every verdict | the decision artifact on the run, and the PR comment |
| The result file | `runs/pr-<id>.jsonl`, same schema as the local arms |

The run id is generated once per invocation and passed to every case, so
`gh pr list --label facty-run-<id>` is the whole run, and cleanup is the same
query. A case that already has a pull request gets it closed and replaced, so a
run is idempotent and repeatable as facty changes.

Scoring reuses `bench-rs score`: the row records the PR URL, the verdict the
bot posted, the expectation, and the case's family. Accuracy, false blocks and
catch rate are then computed exactly as for the local arms. What cannot be
measured through PRs is call and token cost unless the decision is downloaded;
the artifact carries those numbers, so the arm fetches it for the row.

Then the factory loop on top: a run against a repository whose
`.facty/auto-merge.json` is enabled merges every `ready` pull request and
routes `blocked` and `unproven` to a person. That is the auto-merge claim,
exercised on the same cases, with the same labels making the run auditable
afterwards.

Order: run ids and labels (done in the lab harness), a `pr` arm in `bench-rs`
that consumes the same corpus, then the auto-merge rehearsal on
`facty-dev/lab-express`, then the public fork.

### Auto-merge and the target repository's own CI

Merging is on by default (PO, 2026-12-11). Adopting the gate should mean the
verdict means something, so `.facty/auto-merge.json` is an opt-*out*
(`{"enabled": false}`), not an opt-in. A file that cannot be parsed also
disables merging.

That makes the boundary with the target's CI the important design question, and
the answer is a layer, not a replacement:

- **Before merging**, facty reads the head commit's check runs and commit
  statuses. Any failure, cancellation, timeout, or still-running check means no
  merge, whatever the verdict says. The repository's own rules win.
- **The gate's own check is excluded by name** (`--ignore-check`), because it is
  running while it decides. Without that, the gate would refuse itself forever.
- **`--ignore-ci`** exists for a repository where facty is the only check, and
  it is a deliberate, named choice rather than a default.
- **Permissions**: the workflow needs `checks: read` and `statuses: read` in
  addition to `contents: write` and `pull-requests: write`. Missing them
  produces a 403, which the gate treats as a refusal — correctly.

What facty never does: run the target's CI, require its jobs, or reinterpret a
red build as a pass. If a maintainer's suite fails, the pull request waits.

**Cold start could read CI, though.** Not to gate, but to learn: `adopt` could
read `.github/workflows/*` and the branch protection settings to discover test
commands, the check names a merge will be judged by, and language/tooling
hints. That would sharpen induction (where tests start, which commands run) and
make the adoption report name the checks facty will defer to. Reading is not
coupling: nothing is executed, nothing is required, and a repository with no CI
behaves exactly as today. It is a candidate for the S7 follow-up, measured
against the current induction before it ships.

### Staging: the bench corpus through real pull requests (2026-12-12)

First staging run, `staging-01`, against `facty-dev/lab-express`: three express
cases replayed as real pull requests, every pull request labelled
`facty-run-staging-01`, rows written in the bench schema.

| Case | Local bench | GitHub staging | Expected |
|---|---|---|---|
| express#3216 (clean) | ready | ready | ready |
| ex-4855 (description vs diff) | blocked | blocked | blocked |
| ex-5551 (description vs diff) | blocked | blocked | blocked |

Three of three match. That is the point of the split: `facty-bench` stays the
public benchmark, with the corpus and the harness but no private artifacts;
`facty-lab` holds the staging runs, the mirrors and the evidence. The measurement
is the same at both layers because the case carries everything — the diff, the
description, and the expectation.

Two caveats worth keeping in view. The local arm replays pinned claims while
staging senses live, so a case can differ on a model misread rather than a rule;
the staging run should therefore be repeated before a disagreement is blamed on
the code. And until 2026-12-12 the mirror reviewed the v0.1.0 release, which is
not staging at all; it now builds `main`, so a case that passes here has passed
the code that is about to ship.

Next: widen `staging-01` to the full express corpus, add `lab-nest`, and record
the drift between local and staging per run. A run that disagrees with itself
across layers is the most useful signal the bench can produce.

### What would make a demo dishonest

Replaying only the cases that pass, editing a diff until the gate agrees, or
showing a comment without the decision record that produced it. The set above
includes three blocks and an abstention for that reason.
