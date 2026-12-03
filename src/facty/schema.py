"""The artifact model as a TerminusDB v12 schema (schema = ontology).

Pack files are authored directly in this shape (JSON-LD documents) — loading
them is a plain insert, and the DB enforces the shape at write time.

The artifact model shape (originally TerminusDB v12 JSON-LD, now the
canonical JSON schema for the git store — see
docs/research/deps-log.md):
  scalar field          "xsd:string" / "xsd:decimal" / "xsd:boolean" / "xsd:integer" / "xsd:date"
  optional scalar       {"@type": "Optional", "@class": "xsd:string"}
  set of datatype       {"@type": "Set", "@class": "xsd:string"}   (optional by nature)
  set of subdocument    {"@type": "Set", "@class": "Condition"}     (class needs @subdocument + @key)
  key                   "@key": {"@type": "Hash", "@fields": ["id"]}

Polymorphic values are typed, not stringly-normalized: exactly one of
valueString / valueBool / valueNum (or `var` for a {"var": name} binding).
"""

from __future__ import annotations

OPT_STR = {"@type": "Optional", "@class": "xsd:string"}
STR_SET = {"@type": "Set", "@class": "xsd:string"}

# exactly one of these per Condition/FactTemplate/Constraint
VALUE_FIELDS = {
    "valueString": {"@type": "Optional", "@class": "xsd:string"},
    "valueBool": {"@type": "Optional", "@class": "xsd:boolean"},
    "valueNum": {"@type": "Optional", "@class": "xsd:decimal"},
    "var": {"@type": "Optional", "@class": "xsd:string"},  # presence = bind-any (existence)
}

# v12.1 (versioned search): the @context enables the VectorLink index
# (`store_indices`); classes with @metadata.embedding are auto-embedded on every
# commit, versioned per commit. Query = GraphQL over the doc (NO commas),
# template = Handlebars rendering to the embeddable text.
SCHEMA: list[dict] = [
    {"@type": "@context", "@base": "terminusdb:///data/", "@schema": "terminusdb:///schema#",
     "@metadata": {"terminusdb": {"options": ["store_indices"]}}},
    {"@type": "Class", "@id": "Condition", "@subdocument": [],
     "@key": {"@type": "Random"},
     "subject": "xsd:string", "predicate": "xsd:string", **VALUE_FIELDS,
     # comparison conditions (rules.py CMP_OPS): cmp = lt|le|gt|ge; the value is
     # compared either to the condition's own literal or to another fact's value
     # (compareToSubject/compareToPredicate, valueField = valueNum default)
     "cmp": OPT_STR, "compareToSubject": OPT_STR, "compareToPredicate": OPT_STR,
     "valueField": OPT_STR},
    {"@type": "Class", "@id": "Fact",
     "id": "xsd:string", "type": "xsd:string",          # case | evidence | derived
     "subject": "xsd:string", "predicate": "xsd:string", **VALUE_FIELDS,
     "confidence": "xsd:decimal", "source": "xsd:string",
     "observedAt": {"@type": "Optional", "@class": "xsd:date"},
     # set at load time (BYO-key embeddings, disk-cached, stored content-addressed);
     # lets the deterministic engine flag semantic contradiction candidates (ADR-0009)
     "embeddingSha256": OPT_STR, "embeddingModel": OPT_STR,
     "embeddingDim": {"@type": "Optional", "@class": "xsd:integer"},
     "@key": {"@type": "Hash", "@fields": ["id"]},
     # native versioned embedding (12.1): lets the deterministic engine run
     # semantic-contradiction detection over facts from the commit-indexed
     # vectors — logged in ADR-0009, never an LLM call
     "@metadata": {"embedding": {
         "query": "query($id: ID){ Fact(id: $id) { _id subject predicate valueString valueBool valueNum source } }",
         "template": "Fact {{subject}} {{predicate}} = {{valueString}}{{valueBool}}{{valueNum}} (source: {{source}}). ID: {{_id}}."}}},
    # FactTemplate: the derived-fact blueprint inside a derive action. Must be
    # a @subdocument — if it were a Fact reference, TerminusDB would create a
    # real Fact node for it and the engine would see the conclusion as a premise.
    {"@type": "Class", "@id": "FactTemplate", "@subdocument": [],
     "@key": {"@type": "Random"},
     "id": "xsd:string", "type": "xsd:string",
     "subject": "xsd:string", "predicate": "xsd:string", **VALUE_FIELDS,
     "confidence": "xsd:decimal"},  # no `source`: Fact-only field is the class discriminator
    {"@type": "Class", "@id": "Question", "@subdocument": [],
     "@key": {"@type": "Random"},
     "id": "xsd:string", "text": "xsd:string", "slot": "xsd:string",
     "mandatory": "xsd:boolean", "priority": "xsd:integer", "status": "xsd:string",
     "raisedBy": OPT_STR, "discriminates": STR_SET},
    # OpenQuestion: a question opened at runtime by a rule's `open` action.
    # Top-level (Hash key) because subdocuments can't be inserted standalone.
    {"@type": "Class", "@id": "OpenQuestion",
     "id": "xsd:string", "text": "xsd:string", "slot": "xsd:string",
     "mandatory": "xsd:boolean", "priority": "xsd:integer", "status": "xsd:string",
     "raisedBy": OPT_STR, "discriminates": STR_SET,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    {"@type": "Class", "@id": "Action", "@subdocument": [],
     "@key": {"@type": "Random"},
     "op": "xsd:string",                                 # derive | raise | open
     "fact": {"@type": "Optional", "@class": "FactTemplate"},
     "hypotheses": STR_SET,
     "question": {"@type": "Optional", "@class": "Question"}},
    {"@type": "Class", "@id": "Rule",
     "id": "xsd:string", "version": "xsd:string", "pack": "xsd:string",
     "when": {"@type": "Set", "@class": "Condition"},
     "then": {"@type": "Set", "@class": "Action"},
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    {"@type": "Class", "@id": "Hypothesis",
     "id": "xsd:string", "statement": "xsd:string", "status": "xsd:string",
     "prior": "xsd:decimal",
     "claims": {"@type": "Set", "@class": "Condition"},
     "killer": OPT_STR, "horse_fate": OPT_STR, "mechanism": OPT_STR,
     "evidenceFor": STR_SET, "evidenceAgainst": STR_SET, "discriminatingTests": STR_SET,
     "support": {"@type": "Optional", "@class": "xsd:decimal"},
     "prunedBy": OPT_STR,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # ── project ontology layer: repo-specific, explored before judging ────
    # DomainLayer captures what the BASE ontology doesn't cover: the specific
    # concerns of this repo's domain (auth flows, API contracts, build
    # conventions, whatever matters HERE). Populated by the exploration turn
    # (induction), consumed by the pack's rules (deduction).
    {"@type": "Class", "@id": "DomainLayer",
     "id": "xsd:string",                      # slug: "api-contracts", "auth-flows"
     "name": "xsd:string",                    # human-readable
     "question": "xsd:string",                # what this layer answers about a changeset
     "paths": {"@type": "Set", "@class": "xsd:string"},  # which files it concerns
     "rules": {"@type": "Set", "@class": "xsd:string"},   # conventions, quoted
     "source": OPT_STR,                       # where discovered: "file:line" or "PR#123"
     "@key": {"@type": "Hash", "@fields": ["id"]}},

    # ── abductive base layer (ADR-0014) ────────────────────────────────────
    # The investigation itself as data. Members and separates are document
    # LINKS, not string sets -- relations as nodes are what makes WOQL path()
    # able to traverse "which rivals does this test split".
    {"@type": "Class", "@id": "RivalSet",
     "id": "xsd:string", "question": "xsd:string",
     "exhaustive": OPT_STR,          # declared | unknown -- an unknown set must say so
     "members": {"@type": "Set", "@class": "Hypothesis"},
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    {"@type": "Class", "@id": "Test",
     "id": "xsd:string", "description": "xsd:string",
     "kind": "xsd:string",          # measure | run | read | compare
     "cost": "xsd:string",          # low | medium | high
     "executedBy": OPT_STR,         # ops-layer tool name; execution is not ontology
     "separates": {"@type": "Set", "@class": "Hypothesis"},
     "@key": {"@type": "Hash", "@fields": ["id"]}},

    {"@type": "Class", "@id": "Constraint",
     "id": "xsd:string", "type": "xsd:string",           # eliminate | support
     "hypothesis": "xsd:string",
     "when": {"@type": "Set", "@class": "Condition"},
     "reason": OPT_STR, "field": OPT_STR, **VALUE_FIELDS,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    {"@type": "Class", "@id": "Derivation",
     "id": "xsd:string", "fact": "xsd:string", "rule": "xsd:string",
     "via": STR_SET,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    {"@type": "Class", "@id": "Ranking", "@subdocument": [],
     "@key": {"@type": "Random"},
     "hypothesis": "xsd:string", "score": "xsd:decimal", "claimsProven": "xsd:decimal",
     "support": "xsd:decimal", "prior": "xsd:decimal", "status": "xsd:string"},
    {"@type": "Class", "@id": "Verdict",
     "id": "xsd:string", "case": "xsd:string", "phase": "xsd:string",
     "winner": OPT_STR,
     "ranking": {"@type": "Set", "@class": "Ranking"},
     "questions": STR_SET,
     "recommendedTest": OPT_STR,
     "trace": STR_SET,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # ── M2: case lifecycle + ingest contract ────────────────────────────────
    # Case: the registry entry on `main` (v12 has no branch-listing endpoint —
    # GET /api/branch is 405 — so cases are tracked as docs). The case itself
    # is the branch `case-<id>`; deleting the case deletes the branch and this
    # doc. What remains after deletion: nothing in the DB; only an M7
    # attestation hash, if one was submitted.
    {"@type": "Class", "@id": "Case",
     "id": "xsd:string", "bundle": "xsd:string", "bundleVersion": "xsd:string",
     "fingerprint": OPT_STR, "engineVersion": "xsd:string", "created": "xsd:string",
     "model": OPT_STR,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # Original: a content-addressed evidence original. id = sha256 of the bytes.
    # The untouched bytes live in the local object store (.facty/objects/<sha>);
    # the DB holds only the hash + metadata + derived nodes.
    {"@type": "Class", "@id": "Original",
     "id": "xsd:string", "path": "xsd:string", "name": "xsd:string",
     "sha256": "xsd:string", "size": "xsd:integer", "mediaType": "xsd:string",
     "source": "xsd:string",
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # CustodyEvent: who/when/what-source touched an original.
    {"@type": "Class", "@id": "CustodyEvent",
     "id": "xsd:string", "original": "xsd:string", "actor": "xsd:string",
     "source": "xsd:string", "action": "xsd:string", "at": "xsd:string",
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # ExtractedText: derived node — parser output for an original (primary vs
    # derived is explicit: Original = sacred bytes, ExtractedText = derived).
    {"@type": "Class", "@id": "ExtractedText",
     "id": "xsd:string", "original": "xsd:string", "parser": "xsd:string",
     "text": "xsd:string", "textSha256": "xsd:string",
     "@key": {"@type": "Hash", "@fields": ["id"]},
     "@metadata": {"embedding": {
         "query": "query($id: ID){ ExtractedText(id: $id) { _id text parser } }",
         "template": "{{parser}}: {{text}} ID: {{_id}}."}}},
    # Quarantine: unknown file types are listed, never dropped, never guessed.
    {"@type": "Class", "@id": "Quarantine",
     "id": "xsd:string", "original": "xsd:string", "path": "xsd:string",
     "reason": "xsd:string",
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # EvidenceChunk: a chunk of an ExtractedText + its embedding (stored
    # content-addressed in the object store, referenced by embeddingSha256).
    # Sensing-side RAG only — never read by the verdict path.
    {"@type": "Class", "@id": "EvidenceChunk",
     "id": "xsd:string", "original": "xsd:string", "extracted": "xsd:string",
     "idx": "xsd:integer", "text": "xsd:string", "textSha256": "xsd:string",
     "embeddingSha256": "xsd:string", "embeddingModel": "xsd:string",
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # ── assembly family (USE-CASE-DOC-ASSEMBLY.md; the "document" is any data asset) ──
    # Slot: one required input of a Goal. `producesSubject`/`producesPredicate`
    # name the Fact (subject, predicate) a filled slot writes; `fillers` lists the
    # permitted fillers (human | llm | pipeline) — the pack gates non-human fillers;
    # confirm=true opens a ranked confirmation Question for the human.
    {"@type": "Class", "@id": "Slot", "@subdocument": [],
     "@key": {"@type": "Random"},
     "name": "xsd:string", "type": "xsd:string",          # string | bool | num | date
     "producesSubject": "xsd:string", "producesPredicate": "xsd:string",
     "fillers": STR_SET, "confirm": {"@type": "Optional", "@class": "xsd:boolean"}},
    # Goal: what the pack assembles. intentPhrases drive deterministic-first
    # intent recognition (unknown utterances → LLM typed candidates, ranked mode).
    {"@type": "Class", "@id": "Goal",
     "id": "xsd:string", "pack": "xsd:string", "name": "xsd:string",
     "statement": "xsd:string", "intentPhrases": STR_SET,
     "requiredSlots": {"@type": "Set", "@class": "Slot"},
     "output": OPT_STR,                                     # output asset description
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # Snippet: a template fragment of the output asset, included iff its `when`
    # conditions are all proven (deterministic assembly selects these).
    {"@type": "Class", "@id": "Snippet",
     "id": "xsd:string", "pack": "xsd:string", "title": "xsd:string",
     "body": "xsd:string", "order": "xsd:integer",
     "when": {"@type": "Set", "@class": "Condition"},
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # AssembledDocument: the committed output asset — rendered from the proven
    # snippets, with the verdict id and a content hash (deterministic assembly).
    {"@type": "Class", "@id": "AssembledDocument",
     "id": "xsd:string", "case": "xsd:string", "goal": "xsd:string",
     "format": "xsd:string", "content": "xsd:string", "snippets": STR_SET,
     "verdict": OPT_STR, "sha256": "xsd:string",
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # ── turn dispatcher (ADR-0010 §3: per-turn determinism modes) ────────────
    # Step: one step of a signed pipeline config (lives in the bundle's
    # bundle.json → arrives signature-covered on the case branch).
    #   op:    ingest | load-facts | sense | run | prove | assemble | answer
    #   mode:  deterministic | ranked | free   (STEP_MODES in turn.py enforces
    #          which op may carry which mode — verdict-path ops are always
    #          deterministic, ADR-0003)
    #   params: optional JSON-object string (op arguments: phase, path, dir, …)
    {"@type": "Class", "@id": "Step", "@subdocument": [],
     "@key": {"@type": "Random"},
     "id": "xsd:string", "name": OPT_STR, "op": "xsd:string",
     "mode": "xsd:string", "surface": OPT_STR, "order": "xsd:integer",
     "params": OPT_STR},
    # Pipeline: signed per-case step config, a top-level doc on the case branch.
    {"@type": "Class", "@id": "Pipeline",
     "id": "xsd:string", "case": OPT_STR, "pack": "xsd:string", "version": "xsd:string",
     "name": OPT_STR,
     "steps": {"@type": "Set", "@class": "Step"},
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # Turn: the per-turn audit record — {mode, inputCommit, options?, choice?,
    # outputCommit} plus surface + actor. Replay = branch + FACTY_SENSE=cache.
    {"@type": "Class", "@id": "Turn",
     "id": "xsd:string", "case": "xsd:string", "pipeline": "xsd:string", "step": "xsd:string",
     "op": "xsd:string", "mode": "xsd:string", "surface": OPT_STR, "actor": OPT_STR,
     "inputCommit": OPT_STR, "outputCommit": OPT_STR,
     "options": STR_SET, "choice": OPT_STR,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
    # Feedback: a user comment anchored to a screen/case, committed as a doc
    # (the audit-friendly feedback channel — `facty feedback list` reads them).
    # Not part of the verdict path; `at` is client-supplied input, not an engine clock.
    {"@type": "Class", "@id": "Feedback",
     "id": "xsd:string", "scope": "xsd:string",      # case id, or "app"
     "author": "xsd:string", "text": "xsd:string", "screen": OPT_STR, "at": OPT_STR,
     "@key": {"@type": "Hash", "@fields": ["id"]}},
]
