# Decision records — how they evolve

An ADR is a record of a decision *at a moment*, not a description of the system.
`docs/ARCHITECTURE.md` describes the system; this directory says why it is shaped
that way, and what it was shaped like before.

## The rule: keep the decision, mark the change

A decision is never silently rewritten. When reality moves:

1. **Leave the original Decision text alone.** It records what was believed with
   the information available, and rewriting it destroys the only evidence that
   the thinking changed.
2. **Add a dated block at the end:** `## Update (YYYY-MM-DD): <what changed>`.
   It says what moved, what stands instead, and where to look. Two or three
   paragraphs is plenty; the ADR is not the place to re-argue the new decision.
3. **Change the `Status` line when the decision no longer holds.**
   `superseded by [ADR-0042](0042-…md)`, `deprecated`, or
   `proposed (never built) — see the update`. Keep the original date beside it.
4. **Bump the date in the header** when the record changes. MADR's own template
   defines that field as "when the decision was last updated", so this is the
   one header edit that is sanctioned rather than a rewrite.

The practice is Nygard's, and it is worth quoting because it is short:
"If a decision is reversed, we will keep the old one around, but mark it as
superseded. (It's still relevant to know that it was the decision, but is no
longer the decision.)" A later ADR that changes a decision marks the old one
`deprecated` or `superseded` "with a reference to its replacement".

What this looks like in practice, as of 2026-12-12: ADR-0005 (the cleanroom
stack) keeps its decision and gained an update naming where the Rust port landed;
ADR-0009 (the TerminusDB upgrade) is marked superseded by ADR-0019 and keeps its
text; ADR-0010 (the triadic runtime) is marked as never built, with a table of
what stands instead.

## The consolidation pass, once the stack settles

Thirty ADRs with layered update blocks is honest and becomes tiring to read. When
the stack stops moving for long enough that the updates have stopped arriving, do
one **thematic consolidation** rather than continuing to accrete:

- One new ADR per theme absorbs what several older ones decided: the substrate
  (git + LadybugDB + Postgres), the model surface (client, harness, MCP), the
  product surface (CLI, dashboard, ops registry), the judgement (claims and
  falsifiers).
- The absorbed ADRs get `superseded by ADR-NNNN` on their status line and are
  **kept**, because the numbering is monotonic and references to them exist in
  commits, task files and PR text.
- The consolidated ADR carries the history in one table: what was decided, when,
  and why it changed. A reader who wants "what is true now" reads four records
  instead of thirty.

That pass is deliberately not scheduled. Doing it while the stack is still moving
would consolidate a state that is about to change again, and the update blocks are
doing their job until then.

## Numbering and naming

Four digits, monotonic, never reused: `NNNN-kebab-case-title.md`. Two series
collide at `0010` (backward chaining and the triadic runtime) — a mistake worth
knowing about; do not renumber, because the numbers are cited. The next free
number is one above the highest, and `ls docs/adr | sort | tail -1` is the honest
way to find it.

## Sources read (2026-12-12)

- Michael Nygard, *Documenting Architecture Decisions* (2011) —
  `cognitect.com/blog/2011/11/15/documenting-architecture-decisions`. The
  supersede-and-keep rule quoted above.
- `adr.github.io` — the decision log framing, and the point that ADR usage extends
  beyond architecture to "any decision record".
- MADR template (raw, `adr/madr` `develop`) — the `status:` vocabulary
  (`proposed | rejected | accepted | deprecated | … | superseded by ADR-0123`) and
  the `date` field as "when the decision was last updated".
