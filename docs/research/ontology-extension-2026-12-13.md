# When the gate says no: the change or the document?

**Date:** 2026-12-13
**Status:** the proposal command is built (`facty ontology extend`); the loop does
not yet call it, and accepting a claim is still a person's edit.

A blocked changeset has two possible authors. Either the change is wrong — no
test covers it, the description contradicts the diff, a closer is orphaned — or
the document the gate judges with cannot see this kind of change at all: a new
tree, a new language, an assertion spelling it does not list. The verdict is
`blocked` for both, and the loop cannot tell them apart.

That distinction is the whole of this note.

## Which blocks are the document's fault

| Reason | Whose fault | Why |
|---|---|---|
| `unexplained-file` | the document | the path falls in no tree the ontology names |
| `hollow-test` | the change, *unless* the test's assertion spelling is absent from `assertion_tokens` | then the document is reading a real assertion as silence |
| `uncovered-source-change` | the change | the file is in a known tree; nothing exercises it |
| `description-mismatch` | the change | read it, then edit it |
| `config-only-exemption`, `unparseable-changeset` | the change | the changeset itself is the problem |

Only the first is a document gap on its own. The second becomes one only with a
fact the gate can compute: do the changed test files assert in a spelling the
document does not list? That check is not built; the classifier that would let a
run decide "extend, do not retry" needs it.

## The extension action

`facty ontology extend --repo . --ontology .facty/ontology.json [--changeset d]`
runs the *same* induction `adopt` runs at bootstrap, and diffs it against the
committed document: claims the repository supports and the document does not
make. With `--changeset` it keeps only the claims whose paths the changeset
touches.

That is the answer to "is this the same as the bootstrap": yes. Bootstrap induces
a whole document from nothing; extension induces the same document and reports
the delta against the one in force. Same function, same evidence, different
comparison. A claim carries its paths so it can be matched against a diff.

Two filters keep the proposal honest, both added after watching it fail:

- **Evidence.** The induction carries a canned list of common config patterns,
  so a repository with no Dockerfile was being offered a claim about one. A
  claim is now kept only when a tracked file matches it.
- **Coverage.** A claim is missing only when no existing claim covers it:
  `.git*` covers `.gitignore`, and re-proposing what the document already says
  is noise a person has to read and dismiss.

Run against this repository it proposes two things, both true: an assertion
spelling (`expect(`, `toBe(`) that comes from the tracked `.mjs` files under
`.agents/skills/`, and `scripts/**` as a tree no claim names.

## The rule that keeps this from becoming a loophole

**The run that is blocked may not accept the claim that unblocks it.** An
ontology edit changes what judges every future change. If the loop could rewrite
the document to get itself through, the gate would be grading its own homework,
and its whole value is that the document is independent of the change.

So the shape is: propose, stop, accept, re-run. `extend` writes nothing.
Accepting is an edit to `.facty/ontology.json` and a re-signed, version-bumped
pack — its own change, judged by the document currently in force and by a
person. Then the blocked slice is attempted again, and now the gate has
something to say.

## What is not built

- **The trigger.** Nothing classifies a block yet. The loop retries; on a
  document gap retrying is wasted tokens.
- **Acceptance as a command.** `extend` proposes; a person edits and signs by
  hand (`facty bundle sign`). An `ontology accept` that applies one claim,
  bumps the pack and re-signs would make the loop complete: propose, await a
  person, re-run.
- **The assertion-spelling fact.** The one case where `hollow-test` is the
  document's fault needs the gate to say so, or the classifier will keep
  choosing "retry" for a test it could have read.
