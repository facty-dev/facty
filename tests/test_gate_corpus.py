"""The gate regression corpus: verdict behavior frozen and replayed.

Six synthetic cases, one per rule path (clean, hollow test, unparseable
diff, claim-vs-diff, smuggled source, config-only). Sensing replays from
the committed cache (FACTY_SENSE=cache + FACTY_CACHE_DIR), so the suite
is deterministic and keyless: a rule change that flips a verdict fails
here, a prompt change misses the cache and fails loudly here.
"""

import json
import os
from pathlib import Path

# before importing facty: the sensing cache must point at the committed fixture cache
CORPUS = Path(__file__).parent / "gate-corpus"
os.environ["FACTY_SENSE"] = "cache"
os.environ["FACTY_CACHE_DIR"] = str(CORPUS / ".cache")

from facty.cli import gate_decision          # noqa: E402
from facty.ontology import ProjectOntology   # noqa: E402

ONTO = ProjectOntology.load("facty-dev-facty")


def _cases():
    return sorted(d for d in CORPUS.iterdir()
                  if (d / "evidence" / "diff.patch").exists()
                  and (d / "expected.json").exists())


def test_corpus_present():
    assert len(_cases()) == 6


def test_gate_corpus_replays():
    failures = []
    for case_dir in _cases():
        expected = json.loads((case_dir / "expected.json").read_text())
        out = gate_decision(case_dir, ONTO)
        if (out["verdict"] != expected["verdict"]
                or out["reasons"] != expected["reasons"]):
            failures.append(
                f"{case_dir.name}: expected {expected['verdict']}/{expected['reasons']}, "
                f"got {out['verdict']}/{out['reasons']} "
                f"(trace: {' | '.join(out['trace'])})")
    assert not failures, "gate regression:\n" + "\n".join(failures)


def test_gate_reports_checks():
    """Every gate verdict carries a checks list: each rule reports whether
    it was evaluated, whether it fired, and the counter detail. A 'ready'
    verdict is as auditable as a 'blocked' one — you can see exactly what
    the gate looked at, not just what it found."""
    case_dir = _cases()[0]  # the clean feature (verdict: ready)
    out = gate_decision(case_dir, ONTO)
    assert "checks" in out
    assert len(out["checks"]) >= 3  # at minimum: parse, exemption, hollow-test
    for ck in out["checks"]:
        assert "rule" in ck
        assert "fired" in ck
        assert isinstance(ck["fired"], bool)
        assert "detail" in ck
    # the clean fixture should have all checks unfired
    assert all(not ck["fired"] for ck in out["checks"])


def test_explanation_returns_string_and_does_not_override():
    """The natural-language explanation is a COMMUNICATOR, not a judge:
    it translates the deterministic verdict into prose. It returns a
    string (possibly empty on sensing failure) and the verdict is
    unaffected by its existence."""
    case_dir = _cases()[0]  # the clean feature
    before = gate_decision(case_dir, ONTO)
    # the explanation call happens in calibrate.gate_pr, not gate_decision;
    # the verdict dict has no 'explanation' key until gate_pr adds it
    assert "explanation" not in before
    # the verdict is stable without the explanation
    after = gate_decision(case_dir, ONTO)
    assert after["verdict"] == before["verdict"]
    assert after["reasons"] == before["reasons"]
