"""The reason registry: machine codes in the trace, human names in the verdict.

R-codes are compact trace keys (and the benchmark's label vocabulary); a
verdict that a human reads — a PR comment, a review queue, an audit
export — must show names that explain themselves. Every reason the gate
can emit lives here exactly once, with a stable slug, a plain-language
title, and what to do about it.
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Reason:
    code: str       # the trace/label key (benchmark vocabulary)
    slug: str       # the stable human-readable id emitted in verdicts
    title: str      # one line a reviewer reads
    remedy: str     # what to do about it
    condition: str = ""  # the positive phrasing: what "passing" this check means


REGISTRY: dict[str, Reason] = {
    "R9": Reason("R9", "unparseable-changeset",
                 "The changeset does not parse",
                 "Added lines orphan closers — the post-patch file cannot "
                 "be parsed. Fix the construct before review.",
                 "Changeset parses"),
    "R1": Reason("R1", "hollow-test",
                 "The PR's tests assert nothing",
                 "Test files are touched but no assertion is added — the "
                 "change ships unverified. Add real assertions or drop the "
                 "test changes.",
                 "Tests have real assertions"),
    "R5-desc": Reason("R5", "description-mismatch",
                      "The description does not match the diff",
                      "The PR says one thing; the diff does another. Align "
                      "the description with what actually changes.",
                      "Description matches the diff"),
    "R5-coverage": Reason("R5", "uncovered-source-change",
                          "A source change is not accounted for",
                          "A changed source file is exercised by no changed "
                          "test and is not part of the change the description "
                          "describes. Cover it, or take it out.",
                          "Source changes are covered"),
}


BY_SLUG: dict[str, Reason] = {r.slug: r for r in REGISTRY.values()}


def _find(key: str) -> Reason | None:
    """A reason by trace code or by slug — verdicts carry slugs, traces
    carry codes; both must resolve to the human entry."""
    return REGISTRY.get(key) or BY_SLUG.get(key)


def human(code: str) -> str:
    """The slug for a trace code — unknown codes pass through unchanged."""
    r = REGISTRY.get(code)
    return r.slug if r else code


def detail(key: str) -> str:
    """The human explanation, by code or slug."""
    r = _find(key)
    return f"{r.title}. {r.remedy}" if r else key


def summary_line(verdict: str, reasons: list[str]) -> str:
    """One human sentence for the top of any verdict output."""
    if verdict == "blocked":
        titles = [_find(r).title if _find(r) else r for r in reasons]
        return "Blocked: " + "; ".join(titles) + "."
    if verdict == "unproven":
        return "Not proven — the mechanical layer is clean but the sensed claims were not evaluated."
    return "Ready — no rule fired."


_STRUCTURAL_CONDITIONS = {
    "config-only-exemption": "Genuine code changes (not just config)",
}


def condition(slug_or_code: str) -> str:
    """The positive phrasing of a check: what passing it means."""
    r = _find(slug_or_code)
    if r and r.condition:
        return r.condition
    return _STRUCTURAL_CONDITIONS.get(slug_or_code, slug_or_code)


def checklist_line(ck: dict) -> str:
    """One checklist line for a check: the condition, checked or not,
    then the detail — unless the detail merely restates the condition
    (a tautology says nothing; the bare condition reads better)."""
    cond = condition(ck["rule"])
    mark = "x" if not ck.get("fired") else " "
    detail = (ck.get("detail") or "").strip()
    if not detail or detail.lower() == cond.lower():
        return f"- [{mark}] **{cond}**"
    return f"- [{mark}] **{cond}** — {detail}"
