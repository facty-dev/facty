// The case graph queries — built with the native query AST (the same
// shapes facty's own woql.py helpers emit) and executed through the
// gateway's read-only /api/query. The browser never talks to the
// store directly and never sees credentials (ADR-0010 parity).
//
// The AST shapes (evaluated by the server's woql_eval.py, accelerated
// by the Ladybug view): Derivation docs link facts to rules via
// `fact`, `rule`, `via`. Every operator is an object with @type.

const val = (v) => (v && typeof v === "object" && "@value" in v ? v["@value"] : v);

// ── AST builders (mirrors woql.py, client-side) ─────────────────────

const triple = (subject, predicate, obj) => ({
  "@type": "Triple",
  subject: { "@type": "NodeValue", variable: subject },
  predicate: { "@type": "NodeValue", node: predicate },
  object:
    typeof obj === "object" && "@type" in obj
      ? obj
      : { "@type": "Value", data: { "@type": "xsd:string", "@value": obj } },
});

const and = (...patterns) => ({
  "@type": "And",
  and: patterns,
});

const select = (variables, query) => ({
  "@type": "Select",
  variables: variables.map((v) => ({ "@type": "Value", variable: v })),
  query,
});

// ── the queries ─────────────────────────────────────────────────────

/** Every Derivation edge on the case: [{fact, rule, via: [fact ids]}]. */
export async function allDerivations(caseId) {
  const { query } = await import("./api.js");
  const q = select(
    ["D", "F", "R", "V"],
    and(
      triple("D", "fact", { "@type": "Value", variable: "F" }),
      triple("D", "rule", { "@type": "Value", variable: "R" }),
      triple("D", "via", { "@type": "Value", variable: "V" }),
    ),
  );
  const r = await query(caseId, q);
  const out = new Map();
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
  const { query } = await import("./api.js");
  const q = select(
    ["D", "R", "V"],
    and(
      triple("D", "fact", factId),
      triple("D", "rule", { "@type": "Value", variable: "R" }),
      triple("D", "via", { "@type": "Value", variable: "V" }),
    ),
  );
  const r = await query(caseId, q);
  if (!(r.bindings || []).length) return null;
  const rule = val(r.bindings[0].R);
  const via = [...new Set((r.bindings || []).map((b) => val(b.V)).filter(Boolean))];
  return { fact: factId, rule, via };
}
