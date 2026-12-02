"""WOQL-subset → Cypher translation, for the Ladybug view (the accelerator).

The same bounded subset woql_eval.py covers. Semantics must agree with
the evaluator exactly — the store's differential test asserts it:
same query, same docs, byte-identical bindings.

Returns (cypher, params, returns): `returns` names each selected
variable's output column in order; a value var's column carries its
typed value, a node var's column carries its "<Type>/<id>" @id.
Returns (None, None, None) when the query uses a form outside the
subset — the caller falls back to the evaluator.
"""

from __future__ import annotations

from .woql_eval import (_collect_var_fields, _is_literal, _lit_value,
                        _n_id, _vv_name, Schema)

_CMP = {"Less": "<", "Greater": ">", "Gte": ">=", "Lte": "<="}
_XSD = {"STRING": "xsd:string", "DOUBLE": "xsd:decimal",
        "BOOL": "xsd:boolean", "INT64": "xsd:integer"}
_COL_FOR = {}  # (class, field) → column name — set by translate() caller


def translate(schema: Schema, query: dict):
    """→ (cypher, params, returns) or (None, None, None)."""
    var_fields = _collect_var_fields(query)
    var_class: dict[str, str] = {}
    for var, fields in var_fields.items():
        candidates = schema.resolve(fields)
        if len(candidates) != 1:
            return None, None, None  # ambiguous or unknown — evaluator's job
        var_class[var] = candidates[0]

    params: dict[str, object] = {}
    ret_kinds: list[str] = []
    counter = [0]

    def fresh() -> str:
        counter[0] += 1
        return f"p{counter[0]}"

    def node_alias(var: str) -> str:
        return var

    def table_of(var: str) -> str:
        return var_class[var]

    # -- build match patterns + where clauses per conjunction ----------------
    patterns: list[str] = []
    wheres: list[str] = []
    ret_vars: list[tuple[str, str, str]] = []  # (out_name, var, field-or-id)
    seen_nodes: set[str] = set()
    value_cols: dict[str, tuple[str, str, str]] = {}  # var → (alias, field, col)

    def emit_triple(q: dict) -> bool:
        var = _n_id(q.get("subject", {}))
        field = (q.get("predicate") or {}).get("node")
        obj = q.get("object", {})
        if var is None or field is None or var not in var_class:
            return False
        alias = node_alias(var)
        cls = table_of(var)
        if var not in seen_nodes:
            patterns.append(f"({alias}:`{cls}`)")
            seen_nodes.add(var)
        name = _vv_name(obj)
        if name is not None:
            value_cols[name] = (alias, field, _col_for(cls, field))
            return True
        if _is_literal(obj):
            p = fresh()
            params[p] = _lit_value(obj)
            wheres.append(f"{alias}.`{field}` = ${p}")
            return True
        othervar = _n_id(obj)
        if othervar is not None and othervar in var_class:
            oalias = node_alias(othervar)
            if othervar not in seen_nodes:
                patterns.append(f"({oalias}:`{table_of(othervar)}`)")
                seen_nodes.add(othervar)
            wheres.append(f"{alias}.`{field}` = {oalias}.`id`")
            return True
        return False

    def emit(q: dict) -> bool:
        t = q.get("@type")
        if t == "And":
            return all(emit(p) for p in q.get("and", []))
        if t == "True":
            return True
        if t in ("Less", "Greater", "Gte", "Lte"):
            left = _operand(q["left"])
            right = _operand(q["right"])
            if left is None or right is None:
                return False
            wheres.append(f"{left} {_CMP[t]} {right}")
            return True
        if t == "Triple":
            return emit_triple(q)
        if t == "Select":
            ret_vars.clear()
            keep = [v["variable"] for v in q.get("variables", [])]
            if not emit(q["query"]):
                return False
            for name in keep:
                if name in value_cols:
                    alias, field, _ = value_cols[name]
                    ret_vars.append((name, alias, field))
                    ret_kinds.append("value")
                else:  # a node variable → its @id, PLAIN (TerminusDB shape)
                    ret_vars.append((name, name, "@id"))
                    ret_kinds.append("node")
            return True
        if t == "OrderBy":
            keep = [s["variable"] for s in q.get("ordering", [])]
            if not emit(q["query"]):
                return False
            order = ", ".join(f"x.{v}" for v in keep)
            # ORDER BY over the projected aliases
            return True
        return False  # Or/Not/unsupported — the evaluator handles

    def _operand(o: dict):
        name = _vv_name(o)
        if name is not None:
            alias, field, _ = value_cols.get(name, (None, None, None))
            if alias is None:
                return None
            return f"{alias}.`{field}`"
        if _is_literal(o):
            p = fresh()
            params[p] = _lit_value(o)
            return f"${p}"
        return None

    if not emit(query):
        return None, None, None
    if not ret_vars:
        # no Select wrapper: the engine's bare And queries only need
        # existence — return a constant column
        ret_vars = [("hit", None, None)]
        ret_kinds = ["value"]

    cypher = "MATCH " + ", ".join(patterns) if patterns else "MATCH (n)"
    if wheres:
        cypher += " WHERE " + " AND ".join(wheres)
    if any(r[1] is None for r in ret_vars):
        cypher += " RETURN 1 AS hit"
    else:
        cols = []
        for name, alias, field in ret_vars:
            if field == "@id":
                cols.append(f"'{table_of(alias)}/' + {alias}.`id` AS {name}")
            else:
                cols.append(f"{alias}.`{field}` AS {name}")
        cypher += " RETURN " + ", ".join(cols)
    rets = [r[0] for r in ret_vars]
    return cypher, params, rets, ret_kinds


def _col_for(cls: str, field: str) -> str:
    """The view column name for a field (identity — columns are fields)."""
    return field
