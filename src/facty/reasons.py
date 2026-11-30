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
    code: str      # the trace/label key (benchmark vocabulary)
    slug: str      # the stable human-readable id emitted in verdicts
    title: str     # one line a reviewer reads
    remedy: str    # what to do about it


REGISTRY: dict[str, Reason] = {
    "R9": Reason("R9", "unparseable-changeset",
                 "The changeset does not parse",
                 "Added lines orphan closers — the post-patch file cannot "
                 "be parsed. Fix the construct before review."),
    "R1": Reason("R1", "hollow-test",
                 "The PR's tests assert nothing",
                 "Test files are touched but no assertion is added — the "
                 "change ships unverified. Add real assertions or drop the "
                 "test changes."),
    "R5-desc": Reason("R5", "description-mismatch",
                      "The description does not match the diff",
                      "The PR says one thing; the diff does another. Align "
                      "the description with what actually changes."),
    "R5-coverage": Reason("R5", "uncovered-source-change",
                          "A source change is not accounted for",
                          "A changed source file is exercised by no changed "
                          "test and is not part of the change the description "
                          "describes. Cover it, or take it out."),
}


def human(code: str) -> str:
    """The slug for a trace code — unknown codes pass through unchanged."""
    r = REGISTRY.get(code)
    return r.slug if r else code


def detail(code: str) -> str:
    """The human explanation for a trace code."""
    r = REGISTRY.get(code)
    return f"{r.title}. {r.remedy}" if r else code
