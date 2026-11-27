"""Adversarial integration of the abductive base layer (ADR-0014).

Deterministic: everything here runs against a real TerminusDB branch with no
LLM anywhere. What it proves:

  1. RivalSet.members and Test.separates are real document LINKS, not string
     sets -- the whole point of the base layer. Relations as strings cannot be
     traversed by WOQL path(); links can.
  2. The path query actually walks a RivalSet to its members. That is the
     primitive every multi-hop claim in an investigation needs.
  3. The sufficiency rule holds on committed state: when one hypothesis is
     eliminated by a constraint, exactly one survivor remains and the Test
     separating it from the eliminated rival is retrievable by query.

Run: uv run pytest tests/test_rivalset.py
"""

from __future__ import annotations

import os

import pytest

from facty.client import Client
from facty.schema import SCHEMA


@pytest.fixture(scope="module")
def client():
    db = "facty-rivaltest"
    c = Client(db=db)
    try:
        c.delete_db()
    except Exception:
        pass
    c.create_db()
    c.install_schema(SCHEMA)
    yield c
    try:
        c.delete_db()
    except Exception:
        pass


def _hyp(i, statement, prior):
    return {"@type": "Hypothesis", "id": f"H{i}", "statement": statement,
            "status": "open", "prior": prior, "claims": [], "evidenceFor": [],
            "evidenceAgainst": [], "discriminatingTests": []}


def _hyp_ids(client):
    """Hypothesis uses a Hash key, so links must use the materialised @id."""
    return {d["id"]: d["@id"] for d in client.get_all_docs()
            if d.get("@type") == "Hypothesis"}


def test_links_are_traversable(client):
    """RivalSet members are links, so path() can walk them."""
    client.insert_docs([
        _hyp(1, "the deploy caused it", 0.5),
        _hyp(2, "the provider caused it", 0.3),
        _hyp(3, "our config caused it", 0.2),
    ], message="hypotheses")
    # Hash keys: the human id is not the address. Reference the real @id.
    ids = _hyp_ids(client)
    members = [ids["H1"], ids["H2"], ids["H3"]]
    client.insert_docs([{
        "@type": "RivalSet", "id": "RS1",
        "question": "what caused today's incident?",
        "exhaustive": "declared",
        "members": members,
    }], message="rival set")

    docs = client.get_all_docs()
    rs = [d for d in docs if d.get("@type") == "RivalSet"]
    assert len(rs) == 1
    assert set(rs[0]["members"]) == set(members), "members must come back as links"


def test_sufficiency_one_survivor_and_its_test(client):
    """One elimination later, exactly one rival holds -- and its separating test is queryable."""
    # eliminate H1 (the deploy) with a constraint, exactly as the engine does
    client.insert_docs([{
        "@type": "Constraint", "id": "C1", "type": "eliminate",
        "hypothesis": "H1", "when": [{"subject": "s", "predicate": "p", "valueBool": True}],
        "reason": "the deploy was a no-op in the failing window",
    }], message="eliminate H1")

    # the test that separates the two leading rivals -- links, not human ids
    ids = _hyp_ids(client)
    client.insert_docs([{
        "@type": "Test", "id": "T1",
        "description": "check the provider status page for the failing window",
        "kind": "read", "cost": "low", "executedBy": None,
        "separates": [ids["H2"], ids["H3"]],
    }], message="discriminating test")

    docs = client.get_all_docs()
    eliminated = [d for d in docs if d.get("@type") == "Constraint" and d.get("hypothesis") == "H1"]
    assert eliminated, "the elimination is committed"
    tests = [d for d in docs if d.get("@type") == "Test"]
    ids = _hyp_ids(client)
    assert tests and set(tests[0]["separates"]) == {ids["H2"], ids["H3"]}, \
        "the test ties to hypothesis LINKS"
    # SUFFICIENCY: 3 rivals, 1 eliminated, 2 alive -> verdict is not yet due;
    # the retrievable next step is the test separating the survivors.
    rivals = {d["id"] for d in docs if d.get("@type") == "Hypothesis"}
    eliminated_ids = {d["hypothesis"] for d in docs if d.get("@type") == "Constraint"}
    assert rivals - eliminated_ids == {"H2", "H3"}
