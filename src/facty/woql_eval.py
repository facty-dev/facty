"""The WOQL-subset evaluator — the reference query engine for the git store.

Stdlib-only: the store's fallback and correctness oracle. The emitted
subset (rules.py/woql.py — every query the engine and the passthrough
surface realistically issue) is:

  Triple   (subject=NodeValue var, predicate=field, object=literal|Value var)
  And / Or / Not / True
  Select   (variables=[Value vars], query)
  Less / Greater / Gte / Lte  (left/right: Value var | literal)
  OrderBy

Node variables bind to documents; class resolution is by field
signature (the non-subdocument class that has all the var's fields —
the same implicit-class trick woql.py documents). Value variables
bind typed literals, TerminusDB-shaped: {"@type": "xsd:*", "@value": v}.

The Ladybug view (store.py, when importable) executes the same subset
as Cypher; the differential test asserts both agree.
"""

from __future__ import annotations


def _nv(name: str) -> dict:
    return {"@type": "NodeValue", "variable": name}


def _n_id(node: dict) -> str | None:
    """A NodeValue's variable name, or None if it's a fixed node."""
    if node.get("@type") != "NodeValue":
        return None
    if "variable" in node:
        return node["variable"]
    return None


def _vv_name(val: dict) -> str | None:
    if val.get("@type") == "Value" and "variable" in val:
        return val["variable"]
    return None


def _lit_value(val: dict):
    if val.get("@type") == "Value" and isinstance(val.get("data"), dict):
        return val["data"].get("@value")
    return None


def _is_literal(val: dict) -> bool:
    return val.get("@type") == "Value" and "data" in val


class Schema:
    """Non-subdocument classes and their field sets, from the SCHEMA array."""

    def __init__(self, schema: list[dict]):
        self.classes: dict[str, set[str]] = {}
        for d in schema:
            if d.get("@type") == "Class":
                if "@subdocument" in d:
                    continue  # embedded, not a top-level doc class
                self.classes[d["@id"]] = {
                    k for k in d if not k.startswith("@") and k != "@key"}

    def resolve(self, fields: set[str]) -> list[str]:
        """Classes that carry every field (>=1 field required)."""
        if not fields:
            return list(self.classes)
        return [c for c, fs in self.classes.items() if fields <= fs]


class Eval:
    """Backtracking evaluator over a doc list. bindings: list[dict[var, value]]."""

    def __init__(self, schema: Schema, docs: list[dict]):
        self.schema = schema
        self.docs = docs

    def run(self, q: dict) -> list[dict]:
        return self._eval(q, [{}])

    # -- conjunction plumbing ------------------------------------------------
    def _eval(self, q: dict, envs: list[dict]) -> list[dict]:
        t = q.get("@type")
        if t == "And":
            for part in q.get("and", []):
                envs = self._eval(part, envs)
                if not envs:
                    return []
            return envs
        if t == "Or":
            out: list[dict] = []
            for part in q.get("or", []):
                out.extend(self._eval(part, [dict(e) for e in envs]))
            return out
        if t == "Not":
            hit = self._eval(q["not"], [dict(e) for e in envs])
            keep = []
            for e in envs:
                # an env survives if the subquery finds no extension of it
                if not any(all(h.get(k) == v for k, v in e.items()) for h in hit):
                    keep.append(e)
            return keep
        if t == "True":
            return envs
        if t == "Select":
            rows = self._eval(q["query"], envs)
            keep = [v["variable"] for v in q.get("variables", [])
                    if _vv_name(v) or v.get("@type") == "Value"]
            keep = [k for k in keep if k]
            out = []
            for r in rows:
                out.append({k: r[k] for k in keep if k in r})
            return out
        if t == "OrderBy":
            rows = self._eval(q["query"], envs)
            for spec in reversed(q.get("ordering", [])):
                var = spec.get("variable")
                rows = sorted(
                    rows,
                    key=lambda r: _sort_key(r.get(var)),
                    reverse=spec.get("order") == "desc")
            return rows
        if t in ("Less", "Greater", "Gte", "Lte"):
            return self._compare(t, q, envs)
        if t == "Triple":
            return self._triple(q, envs)
        raise ValueError(f"woql_eval: unsupported query type {t!r}")

    # -- triples -------------------------------------------------------------
    def _triple(self, q: dict, envs: list[dict]) -> list[dict]:
        subj = q["subject"]
        pred = q["predicate"]
        field = pred.get("node")
        obj = q["object"]
        var = _n_id(subj)
        if var is None:
            raise ValueError("woql_eval: fixed-node subjects unsupported")
        out = []
        for e in envs:
            bound = e.get(var)  # join: an already-bound var means same doc
            classes = self._classes_for(var, field, e)
            for doc in self.docs:
                if doc.get("@type") not in classes:
                    continue
                if bound is not None and doc.get("@id") != bound:
                    continue
                fv = doc.get(field)
                values = fv if isinstance(fv, list) else [fv]
                for v in values:
                    ne = dict(e)
                    if self._match_object(obj, v, ne):
                        ne[var] = doc.get("@id", doc.get("id", ""))
                        out.append(ne)
        return out

    def _classes_for(self, var: str, field: str, env: dict) -> list[str]:
        # known class from a previous binding of this var?
        bound = env.get(var)
        if isinstance(bound, str) and "/" in bound:
            cls = bound.split("/", 1)[0]
            if cls in self.schema.classes:
                return [cls]
        # resolve by field signature: this var's fields across the query are
        # accumulated by the caller-side _var_fields (built per query)
        fields = self._var_fields.get(var, {field})
        return self.schema.resolve(fields) or list(self.schema.classes)

    def _match_object(self, obj: dict, value, env: dict) -> bool:
        """Literal: equality. Value var: bind (typed). NodeValue var: doc-id match."""
        name = _vv_name(obj)
        if name is not None:
            env[name] = _typed(value)
            return True
        if _is_literal(obj):
            return _lit_value(obj) == value
        node_var = _n_id(obj)
        if node_var is not None:
            # object-position node var: same-doc join (equality on @id)
            env[node_var] = value
            return True
        return False

    # -- comparisons -----------------------------------------------------------
    def _compare(self, op: str, q: dict, envs: list[dict]) -> list[dict]:
        out = []
        for e in envs:
            a = self._operand(q["left"], e)
            b = self._operand(q["right"], e)
            if a is None or b is None:
                continue  # unbound — like TerminusDB, no row
            try:
                ok = {"Less": a < b, "Greater": a > b,
                      "Gte": a >= b, "Lte": a <= b}[op]
            except TypeError:
                continue  # incomparable types
            if ok:
                out.append(e)
        return out

    def _operand(self, o: dict, env: dict):
        name = _vv_name(o)
        if name is not None:
            v = env.get(name)
            return v.get("@value") if isinstance(v, dict) else v
        return _lit_value(o)

    # -- per-query var-field map (class resolution input) ----------------------
    _var_fields: dict[str, set[str]] = {}


def _typed(v) -> dict:
    t = ("xsd:boolean" if isinstance(v, bool)
         else "xsd:decimal" if isinstance(v, (int, float))
         else "xsd:string")
    return {"@type": t, "@value": v}


def _sort_key(v):
    if isinstance(v, dict):
        v = v.get("@value")
    return (0, v) if isinstance(v, (int, float)) and not isinstance(v, bool) \
        else (1, str(v))


def _collect_var_fields(q: dict, out: dict | None = None) -> dict[str, set[str]]:
    """Field signatures per node variable, for class resolution."""
    out = out if out is not None else {}
    t = q.get("@type")
    if t == "Triple":
        var = _n_id(q.get("subject", {}))
        field = (q.get("predicate") or {}).get("node")
        if var and field:
            out.setdefault(var, set()).add(field)
    elif t == "And":
        for p in q.get("and", []):
            _collect_var_fields(p, out)
    elif t == "Or":
        for p in q.get("or", []):
            _collect_var_fields(p, out)
    elif t in ("Select", "OrderBy", "Not"):
        _collect_var_fields(q.get("query", {}), out)
    return out


def evaluate(schema: Schema, docs: list[dict], query: dict) -> dict:
    """Run a WOQL-subset query over a doc list → TerminusDB-shaped result:
    {"bindings": [{var: typed-value | @id-string}, ...]}"""
    ev = Eval(schema, docs)
    ev._var_fields = _collect_var_fields(query)
    return {"bindings": ev.run(query)}
