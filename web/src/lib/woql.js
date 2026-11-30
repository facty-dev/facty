// Typed WOQL queries for the case graph — built with the official
// @terminusdb/terminusdb-client builder and executed through the gateway's
// read-only /api/query. The browser never talks to TerminusDB directly and
// never sees credentials (ADR-0010 parity).
//
// The emitted @type JSON-LD shapes are verified live against
// terminusdb-server v12.0.9 (they match facty's own woql.py helpers exactly):
// the Derivation docs link facts to rules via `fact`, `rule`, `via`.
import { WOQL } from "@terminusdb/terminusdb-client";
import { query } from "./api.js";

// a binding value comes back typed: {"@type": "xsd:string", "@value": "d3"}
const val = (v) => (v && typeof v === "object" && "@value" in v ? v["@value"] : v);

/** Every Derivation edge on the case: [{fact, rule, via: [fact ids]}]. */
export async function allDerivations(caseId) {
  const q = WOQL.select(
    "D", "F", "R", "V",
    WOQL.and(
      WOQL.triple("v:D", "fact", "v:F"),
      WOQL.triple("v:D", "rule", "v:R"),
      WOQL.triple("v:D", "via", "v:V"),
    ),
  );
  const r = await query(caseId, q.json ? q.json() : q);
  const out = new Map(); // derivation id → {fact, rule, via[]}
  for (const b of r.bindings || []) {
    const d = b.D;
    const row = out.get(d) || { fact: val(b.F), rule: val(b.R), via: [] };
    const v = val(b.V);
    if (v && !row.via.includes(v)) row.via.push(v);
    out.set(d, row);
  }
  return [...out.values()];
}

/** The connected edges for one fact — its derivation chain, queried scoped. */
export async function derivationsFor(caseId, factId) {
  // NB: a bare string in the object position becomes a NODE reference;
  // WOQL.string() emits the xsd:string literal (verified live).
  const q = WOQL.select(
    "D", "R", "V",
    WOQL.and(
      WOQL.triple("v:D", "fact", WOQL.string(factId)),
      WOQL.triple("v:D", "rule", "v:R"),
      WOQL.triple("v:D", "via", "v:V"),
    ),
  );
  const r = await query(caseId, q.json ? q.json() : q);
  if (!(r.bindings || []).length) return null;
  const rule = val(r.bindings[0].R);
  const via = [...new Set((r.bindings || []).map((b) => val(b.V)).filter(Boolean))];
  return { fact: factId, rule, via };
}
