---
# Architecture Decision Record (ADR)
---

# ADR-{{NNN}}: {{TITLE}}

**Date:** {{DATE}}
**Status:** {{STATUS}} <!-- proposed | accepted | deprecated | superseded -->
**Deciders:** {{DECIDERS}}
**Technical Story:** {{LINKED_PRD_OR_TICKET}}

---

## Context

{{CONTEXT}}

**What problem are we solving?**

{{PROBLEM}}

**What constraints do we have?**

- {{CONSTRAINT_1}}
- {{CONSTRAINT_2}}
- {{CONSTRAINT_3}}

---

## Decision Drivers

- {{DRIVER_1}} <!-- e.g., "Performance requirements" -->
- {{DRIVER_2}} <!-- e.g., "Team expertise" -->
- {{DRIVER_3}} <!-- e.g., "Time to market" -->
- {{DRIVER_4}} <!-- e.g., "Cost" -->

---

## Considered Options

### Option 1: {{OPTION_1_TITLE}}

{{OPTION_1_DESCRIPTION}}

**Pros:**
- ✅ {{PRO_1}}
- ✅ {{PRO_2}}

**Cons:**
- ❌ {{CON_1}}
- ❌ {{CON_2}}

**Effort:** {{EFFORT}} <!-- S | M | L | XL -->
**Risk:** {{RISK}} <!-- low | medium | high -->

---

### Option 2: {{OPTION_2_TITLE}}

{{OPTION_2_DESCRIPTION}}

**Pros:**
- ✅ {{PRO_1}}
- ✅ {{PRO_2}}

**Cons:**
- ❌ {{CON_1}}
- ❌ {{CON_2}}

**Effort:** {{EFFORT}}
**Risk:** {{RISK}}

---

### Option 3: {{OPTION_3_TITLE}}

{{OPTION_3_DESCRIPTION}}

**Pros:**
- ✅ {{PRO_1}}

**Cons:**
- ❌ {{CON_1}}
- ❌ {{CON_2}}

**Effort:** {{EFFORT}}
**Risk:** {{RISK}}

---

## Decision

**Chosen option:** **Option {{N}}: {{TITLE}}**

{{DECISION_RATIONALE}}

### What Worked
- ✅ {{WHAT_WORKED_1}}
- ✅ {{WHAT_WORKED_2}}

### What Didn't Work
- ❌ {{WHAT_DIDNT_WORK_1}}
- ❌ {{WHAT_DIDNT_WORK_2}}

### Tradeoffs Accepted
- {{TRADEOFF_1}}
- {{TRADEOFF_2}}

---

## Consequences

### Positive
- ➕ {{POSITIVE_1}}
- ➕ {{POSITIVE_2}}

### Negative
- ➖ {{NEGATIVE_1}}
- ➖ {{NEGATIVE_2}}

### Neutral
- ➖ {{NEUTRAL_1}}

---

## Validation

How will we know if this decision was correct?

| Metric | Target | Measurement | Review Date |
|--------|--------|-------------|-------------|
| {{METRIC}} | {{TARGET}} | {{METHOD}} | {{DATE}} |

---

## Related Decisions

- ADR-{{NNN}}: {{TITLE}} — {{RELATIONSHIP}}
- ADR-{{NNN}}: {{TITLE}} — {{RELATIONSHIP}}

## References

- {{REFERENCE_1}}
- {{REFERENCE_2}}

---

## Revision History

| Version | Date | Author | Changes |
|---------|------|--------|---------|
| 0.1 | {{DATE}} | {{AUTHOR}} | Initial proposal |
| 1.0 | {{DATE}} | {{AUTHOR}} | Accepted |

---

## When this decision changes

Keep the Decision text as written — it records what was believed when — and add a
dated block at the end:

```md
## Update (YYYY-MM-DD): <what changed>

What moved, what stands instead, and where to read it. Two or three paragraphs.
```

Then set the `Status` line to `superseded by [ADR-NNNN](NNNN-….md)`, `deprecated`,
or `proposed (never built) — see the update`, keeping the original date beside it,
and bump the header date (MADR defines it as "when the decision was last
updated"). The Revision History table above records *that* the record changed; the
update block records *what* changed and why.

The full policy, including the thematic consolidation pass that will replace this
accretion once the stack settles, is in [docs/adr/README.md](../../docs/adr/README.md).
