"""The git+Ladybug store (ADR-0019): interface parity and semantics.

Every test runs the store directly (no TerminusDB, no network). The
WOQL-subset equivalence tests use the rule compiler's own output —
the exact queries the engine issues — so parity is proven on the
real workload, not a synthetic one.

Run: FACTY_SUBSTRATE=gitladybug uv run pytest tests/test_store.py -v
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path

import pytest

os.environ.setdefault("FACTY_SUBSTRATE", "gitladybug")

from facty.client import Client, TerminusError  # noqa: E402
from facty.schema import SCHEMA  # noqa: E402
from facty import rules  # noqa: E402


@pytest.fixture()
def store(tmp_path, monkeypatch):
    monkeypatch.setenv("FACTY_STORE_DIR", str(tmp_path / "store"))
    c = Client(db="test")
    c.create_db()
    c.install_schema(SCHEMA)
    yield c
    shutil.rmtree(tmp_path / "store", ignore_errors=True)


FACTS = [
    {"@type": "Fact", "id": "f01", "type": "evidence", "subject": "policy",
     "predicate": "insuringClause", "valueString": "EPLI", "confidence": 1.0,
     "source": "evidence/policy.txt:1"},
    {"@type": "Fact", "id": "f02", "type": "evidence", "subject": "policy",
     "predicate": "exclusionMatchesDenial", "valueBool": False, "confidence": 1.0,
     "source": "evidence/policy.txt:2"},
    {"@type": "Fact", "id": "f03", "type": "evidence", "subject": "claim",
     "predicate": "amount", "valueNum": 42000.0, "confidence": 0.9,
     "source": "evidence/claim.txt:3"},
    {"@type": "Hypothesis", "id": "h1", "statement": "claim is covered",
     "status": "open", "prior": 0.5},
]


def test_round_trip_and_id_synthesis(store):
    store.insert_docs(FACTS, message="seed")
    docs = {d["id"]: d for d in store.get_all_docs()}
    assert set(docs) == {"f01", "f02", "f03", "h1"}
    assert docs["f01"]["@id"] == "Fact/f01"
    assert docs["f01"]["valueString"] == "EPLI"
    assert docs["f02"]["valueBool"] is False
    assert docs["f03"]["valueNum"] == 42000.0


def test_get_doc_by_plain_id_and_by_type_id(store):
    store.insert_docs(FACTS, message="seed")
    assert store.get_doc("f01")["valueString"] == "EPLI"
    assert store.get_doc("Fact/f01")["valueString"] == "EPLI"
    with pytest.raises(TerminusError):
        store.get_doc("missing")


def test_upsert_replaces(store):
    store.insert_docs([FACTS[0]], message="first")
    doc = dict(FACTS[0], valueString="GLI")
    store.insert_docs([doc], message="second")
    assert store.get_doc("f01")["valueString"] == "GLI"
    assert len(store.get_all_docs()) == 1


def test_delete_doc(store):
    store.insert_docs(FACTS, message="seed")
    store.delete_doc("Fact/f02", message="remove f02")
    ids = {d["id"] for d in store.get_all_docs()}
    assert "f02" not in ids


def test_branch_isolation(store):
    store.branch("case-x", origin="main")
    store.ref = "case-x"
    store.insert_docs(FACTS, message="case docs")
    # invisible on main
    store.ref = "main"
    assert store.get_all_docs() == []
    # visible on the case branch
    store.ref = "case-x"
    assert len(store.get_all_docs()) == 4
    # a second case branch is independent
    store.ref = "main"
    store.branch("case-y", origin="main")
    store.ref = "case-y"
    assert store.get_all_docs() == []


def test_branch_exists_error(store):
    store.branch("case-x")
    with pytest.raises(TerminusError):
        store.branch("case-x")


def test_commit_log_is_the_audit_trail(store):
    store.insert_docs([FACTS[0]], message="first commit")
    store.insert_docs([FACTS[1]], message="second commit")
    log = store.commit_log()
    msgs = [e["message"] for e in log]
    assert msgs[:2] == ["second commit", "first commit"]
    assert all("identifier" in e and len(e["identifier"]) == 40 for e in log)


def test_time_travel_read(store):
    store.insert_docs([FACTS[0]], message="v1")
    sha1 = store.commit_log()[0]["identifier"]
    store.insert_docs([dict(FACTS[0], valueString="GLI")], message="v2")
    store.ref = f"commit:{sha1}"
    assert store.get_doc("f01")["valueString"] == "EPLI"
    with pytest.raises(TerminusError):
        store.insert_docs([FACTS[1]], message="no writes in the past")


def _typed(v):
    return v


def test_premise_query_matches(store):
    """compile_when — the engine's actual forward-chain query."""
    store.insert_docs(FACTS, message="seed")
    conds = [
        {"subject": "policy", "predicate": "insuringClause", "valueString": "EPLI"},
        {"subject": "policy", "predicate": "exclusionMatchesDenial", "valueBool": False},
    ]
    q, id_vars = rules.compile_when(conds)
    rows = store.query_docs(q)["bindings"]
    assert rows == [{"F0id": {"@type": "xsd:string", "@value": "f01"},
                     "F1id": {"@type": "xsd:string", "@value": "f02"}}]


def test_premise_query_no_match(store):
    store.insert_docs(FACTS, message="seed")
    conds = [{"subject": "policy", "predicate": "insuringClause", "valueString": "GLI"}]
    q, _ = rules.compile_when(conds)
    assert store.query_docs(q)["bindings"] == []


def test_comparison_condition(store):
    store.insert_docs(FACTS, message="seed")
    conds = [{"subject": "claim", "predicate": "amount", "valueNum": 10000, "cmp": "gt"}]
    q, id_vars = rules.compile_when(conds)
    rows = store.query_docs(q)["bindings"]
    assert rows and rows[0]["F0id"]["@value"] == "f03"
    conds = [{"subject": "claim", "predicate": "amount", "valueNum": 100000, "cmp": "gt"}]
    q, _ = rules.compile_when(conds)
    assert store.query_docs(q)["bindings"] == []


def test_constraint_existence(store):
    """compile_constraint_when — the prune/support predicate."""
    store.insert_docs(FACTS, message="seed")
    q = rules.compile_constraint_when([
        {"subject": "policy", "predicate": "exclusionMatchesDenial", "valueBool": False}])
    assert store.query_docs(q)["bindings"]  # exists → prune eligible


def test_ladybug_differential(store):
    """When Ladybug is importable: the view must agree with the evaluator
    byte-for-byte on the emitted subset."""
    try:
        import ladybug  # noqa: F401
    except ImportError:
        pytest.skip("ladybug not installed")
    from facty import woql_eval
    store.insert_docs(FACTS * 3, message="seed")  # some volume
    queries = [
        rules.compile_when([
            {"subject": "policy", "predicate": "insuringClause", "valueString": "EPLI"},
            {"subject": "policy", "predicate": "exclusionMatchesDenial", "valueBool": False},
        ])[0],
        rules.compile_when([
            {"subject": "claim", "predicate": "amount", "valueNum": 10000, "cmp": "gt"},
        ])[0],
        rules.compile_claim({"subject": "policy", "predicate": "insuringClause",
                             "valueString": "EPLI"}),
        rules.compile_constraint_when([
            {"subject": "policy", "predicate": "exclusionMatchesDenial", "valueBool": False}]),
    ]
    docs = store.get_all_docs()
    schema = woql_eval.Schema(SCHEMA)
    for q in queries:
        oracle = woql_eval.evaluate(schema, docs, q)
        fast = store._view_query(q)
        assert fast is not None, f"ladybug path declined: {json.dumps(q)[:120]}"
        assert fast == oracle, (
            f"view/evaluator disagree on {q.get('@type')}\n"
            f"evaluator: {oracle}\nview: {fast}")


def test_delete_branch(store):
    store.branch("case-x")
    store.ref = "case-x"
    store.insert_docs([FACTS[0]], message="doc")
    assert len(store.get_all_docs()) == 1
    store.ref = "main"
    store.delete_branch("case-x")
    with pytest.raises(Exception):
        store.ref = "case-x"
        store.get_all_docs()
    # main never saw the case's docs
    store.ref = "main"
    assert store.get_all_docs() == []
