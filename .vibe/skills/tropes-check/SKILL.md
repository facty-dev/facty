---
name: tropes-check
description: Check human-facing prose against the catalog of AI writing tropes (mirrored from tropes.fyi) before it ships. Load when writing or editing READMEs, docs, ADRs, PR comments, review verdicts, release notes, commit messages, or any text a human reads, and when reviewing such text for AI-slop patterns.
---

# Tropes check

Prose a human reads must not carry the tells of machine-written text. This skill holds the catalog and the check procedure.

## The catalog

`tropes.md` in this directory mirrors the full catalog of 49 AI writing tropes from [tropes.fyi](https://tropes.fyi/tropes-md) (by ossama.is). Each entry has a name, a frequency tag (`consistent`, `rising`, `new`), a category, a definition, and example patterns. Read it in full before checking prose you did not just write; skim the `consistent` entries when you did.

## The check

1. Read the draft end to end first.
2. Scan for the cataloged patterns. Highest signal first:
   - "It's not X — it's Y" (negative parallelism, the most common tell)
   - Em-dash chains doing the work of separate sentences
   - Preambles that announce what the text is about to say
   - Rule-of-three lists and counted points ("Three things stand out")
   - "Here's the kicker", "the real question is", "what actually matters is"
   - Signposted conclusions ("In summary", "To sum up")
   - Promotional adjectives ("powerful", "seamless", "robust", "elegant")
   - Grandiose stakes (a PR comment is not a civilizational moment)
3. Judge clusters, not single hits. One em-dash is punctuation; three per paragraph is the tell. Repetition and stacking are what mark text as machine-written.
4. Fix by rewriting the sentence to say the specific thing. Cut the framing; keep the fact. Do not synonym-swap — synonym cycling is itself a cataloged trope.
5. Re-read the edited passage once. Reading it aloud (mentally) catches cadence tropes that scanning misses.

## Scope

- Human-facing prose only: docs, READMEs, comments, verdicts, reports, release notes. Code, identifiers, logs, and machine formats are out of scope.
- The check runs after the substance is right. It polishes writing; it does not fix wrong content.
- A single use of any pattern is allowed. The goal is prose by a person who had something to say.

## Refreshing the catalog

The source adds tropes over time. To refresh: fetch `https://tropes.fyi/tropes-md` (the markdown is embedded in the page; no raw file is served), take the content between the `# AI Writing Tropes to Avoid` heading and the closing "Remember:" paragraph, and replace `tropes.md` in both this skill and its sibling copies.
