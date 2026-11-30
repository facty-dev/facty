"""CLI smoke tests (Typer CliRunner): command surface, bundle gate exit codes.

Run: uv run pytest tests/test_cli.py
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from typer.testing import CliRunner

from facty.cli import app

REPO = Path(__file__).resolve().parents[1]
runner = CliRunner()


def test_help_lists_all_commands():
    r = runner.invoke(app, ["--help"])
    assert r.exit_code == 0
    for cmd in ("init-db", "keys", "bundle", "load-facts", "sense", "run",
                "compile-rules", "log", "verdict", "metrics", "cases", "selftest"):
        assert cmd in r.output


def test_bundle_verify_signed_demo_bundle():
    r = runner.invoke(app, ["bundle", "verify", str(REPO / "bundles" / "insurance-claim-fraud")])
    assert r.exit_code == 0
    assert "signature valid" in r.output


def test_bundle_verify_unsigned_exits_1(tmp_path):
    d = tmp_path / "b"
    d.mkdir()
    (d / "bundle.json").write_text(json.dumps([{"@type": "Rule", "id": "r1"}]))
    (d / "manifest.json").write_text(json.dumps({"id": "b", "version": "2.0.0"}))
    r = runner.invoke(app, ["bundle", "verify", str(d)])
    assert r.exit_code == 1
    assert "unsigned" in r.output


def test_keys_list_empty(tmp_path, monkeypatch):
    monkeypatch.setenv("FACTY_KEYS_DIR", str(tmp_path / "nope"))
    from facty import keys
    monkeypatch.setattr(keys, "KEYS_DIR", tmp_path / "nope")
    r = runner.invoke(app, ["keys", "list"])
    assert r.exit_code == 0
    assert "no keys" in r.output


def test_cases_lists_signed_bundles():
    r = runner.invoke(app, ["cases"])
    assert r.exit_code == 0
    assert "bundle\tinsurance-claim-fraud" in r.output
    assert "signed" in r.output


def test_render_review_turns_a_verdict_into_the_checklist(tmp_path):
    """The workflow summary surface: same verdict JSON, readable checklist."""
    verdict = {
        "verdict": "ready",
        "summary": "verdict: ready — 5 checks, 0 fired",
        "checks": [
            {"rule": "R1", "fired": False, "detail": "3 test edits, 6 asserts"},
            {"rule": "R5-desc", "fired": True, "detail": "no test changes claimed"},
        ],
    }
    p = tmp_path / "review-verdict.json"
    p.write_text(json.dumps(verdict))

    r = runner.invoke(app, ["render-review", str(p)])
    assert r.exit_code == 0
    # the headline survives
    assert "verdict: ready" in r.output
    # the machine codes never appear as the primary name (AGENTS.md rule 10) —
    # the plain-language condition does
    assert "Tests have real assertions" in r.output
    assert "Description matches the diff" in r.output
    # passing checks are checked, failing ones are not
    assert "- [x]" in r.output
    assert "- [ ]" in r.output


def test_render_review_suppresses_tautological_details(tmp_path):
    """A detail that restates the condition says nothing — it must not render."""
    verdict = {
        "verdict": "ready",
        "summary": "verdict: ready",
        "checks": [
            # the detail repeats the condition verbatim (lowercase)
            {"rule": "R5-desc", "fired": False, "detail": "description matches the diff"},
            # a detail with substance renders
            {"rule": "R1", "fired": False, "detail": "2 test file(s), 12 assertion call(s)"},
            # no detail at all renders clean
            {"rule": "R9", "fired": False, "detail": ""},
        ],
    }
    p = tmp_path / "review-verdict.json"
    p.write_text(json.dumps(verdict))

    r = runner.invoke(app, ["render-review", str(p)])
    assert r.exit_code == 0
    # the tautology renders as the bare condition, no "— description matches the diff"
    assert "**Description matches the diff**\n" in r.output
    # the substantive detail survives
    assert "12 assertion call(s)" in r.output


def test_render_review_missing_file_exits_2(tmp_path):
    r = runner.invoke(app, ["render-review", str(tmp_path / "nope.json")])
    assert r.exit_code == 2
    assert "could not read" in r.output


def test_ontology_fork_falls_back_to_upstream():
    """A fork (facty-dev/express) serves the same project as its upstream:
    without its own ontology file, the upstream ontology applies."""
    from facty.ontology import ProjectOntology

    o = ProjectOntology.load("facty-dev-express")
    assert o is not None
    assert o.repo == "expressjs/express"

    # an exact file for the slug always wins over the fallback
    own = ProjectOntology.load("facty-dev-facty")
    assert own is not None
    assert own.repo == "facty-dev/facty"

    # a project with no ontology anywhere still abstains
    assert ProjectOntology.load("nobody-ever-heard-of-this") is None
