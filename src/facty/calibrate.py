"""Gate calibration: measure a gate against a repo's own merged PRs.

The transfer protocol for ANY repository (ADR-0017):

    research → ontology → calibrate → (iterate) → gate

Merged PRs are presumptively ready: a maintainer accepted them. So a
sample of merged PRs measures false positive changeset rejections —
good changes the review wrongly turned away — mechanically and without
labels, before the review is trusted on a live PR. Every wrongly
rejected merged PR prints its trace; each one is either defensible
(the review is right, the merge was sloppy) or an ontology/rules
misfire to fix. Iterate until the rejections stop or every remaining
one is defensible on inspection.

Offline mode: --cases points at a directory of case dirs (evidence/
title.txt, body.md, diff.patch) — used by tests and by the bench corpus.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def _sh(cmd: list[str]) -> str:
    r = subprocess.run(cmd, capture_output=True, text=True, check=False)
    return r.stdout if r.returncode == 0 else ""


def sample_merged_prs(repo: str, limit: int, workdir: Path) -> list[Path]:
    """Materialise recent merged PRs as case dirs (evidence only, offline)."""
    workdir.mkdir(parents=True, exist_ok=True)
    pulls = json.loads(_sh(["gh", "api",
                            f"repos/{repo}/pulls?state=closed&sort=updated"
                            f"&direction=desc&per_page=100",
                            "--jq", f"[.[] | select(.merged_at != null)][0:{limit}]"]
                           ) or "[]")
    out: list[Path] = []
    for p in pulls:
        n = p["number"]
        case = workdir / f"pr-{n}"
        ev = case / "evidence"
        ev.mkdir(parents=True, exist_ok=True)
        (ev / "title.txt").write_text(p.get("title", "") + "\n")
        (ev / "body.md").write_text(p.get("body") or "")
        diff = _sh(["gh", "api", "-H", "Accept: application/vnd.github.diff",
                    f"repos/{repo}/pulls/{n}"])
        if not diff.strip():
            continue  # empty diff: nothing to gate
        (ev / "diff.patch").write_text(diff)
        out.append(case)
    return out


def calibrate(repo: str, onto, cases: list[Path]) -> dict:
    """Run the gate over the sample; aggregate the false-positive report."""
    from .cli import gate_decision

    rows = []
    for case_dir in cases:
        d = gate_decision(case_dir, onto)
        d["case"] = case_dir.name
        rows.append(d)

    blocked = [r for r in rows if r["verdict"] == "blocked"]
    by_reason: dict[str, int] = {}
    for r in blocked:
        for reason in r["reasons"]:
            by_reason[reason] = by_reason.get(reason, 0) + 1

    # ontology pattern hit-counts across the sample: zero hits on a
    # pattern means the research phase mis-induced it for this repo
    hit = {"source": 0, "test": 0}
    for case_dir in cases:
        diff_p = case_dir / "evidence" / "diff.patch"
        if not diff_p.exists():
            continue
        paths = [l.split(" b/")[-1] for l in diff_p.read_text().splitlines()
                 if l.startswith("diff --git")]
        if onto.source.touches(paths):
            hit["source"] += 1
        if onto.tests.touches(paths):
            hit["test"] += 1

    n = len(rows)
    return {
        "repo": repo,
        "sampled": n,
        "ready": n - len(blocked),
        "blocked": len(blocked),
        "false_block_rate": round(len(blocked) / max(1, n), 3),
        "by_reason": by_reason,
        "ontology_hits": hit,
        "blocked_cases": [{"case": r["case"], "reasons": r["reasons"],
                           "trace": r["trace"]} for r in blocked],
        "verdict": ("calibrated — no merged PR was wrongly rejected"
                    if not blocked else
                    "inspect the wrongly rejected merged PRs: a defensible "
                    "rejection stays; a misfire means the ontology or rules "
                    "need iteration"),
    }


def run(repo: str, limit: int = 10, cases_dir: str | None = None) -> dict:
    from .ontology import ProjectOntology

    onto = ProjectOntology.load(repo.replace("/", "-"))
    if not onto:
        raise RuntimeError(f"no ontology for {repo}; run ./facty research {repo} first")

    if cases_dir:
        base = Path(cases_dir)
        cases = [d for d in sorted(base.iterdir())
                 if (d / "evidence" / "diff.patch").exists()]
    else:
        cases = sample_merged_prs(repo, limit, ROOT / ".cache" / "calibrate" / repo.replace("/", "-"))
    if not cases:
        raise RuntimeError("no cases sampled (offline dir empty, or gh returned nothing)")
    return calibrate(repo, onto, cases)


def materialize_pr(repo: str, number: int, workdir: Path) -> Path:
    """One PR's evidence as a case dir (gh): title, body, diff."""
    import json as _json

    workdir.mkdir(parents=True, exist_ok=True)
    case = workdir / f"pr-{number}"
    ev = case / "evidence"
    ev.mkdir(parents=True, exist_ok=True)
    pr = _json.loads(_sh(["gh", "api", f"repos/{repo}/pulls/{number}"]) or "{}")
    (ev / "title.txt").write_text(pr.get("title", "") + "\n")
    (ev / "body.md").write_text(pr.get("body") or "")
    diff = _sh(["gh", "api", "-H", "Accept: application/vnd.github.diff",
                f"repos/{repo}/pulls/{number}"])
    if not diff.strip():
        raise RuntimeError(f"PR {number} has an empty diff — nothing to gate")
    (ev / "diff.patch").write_text(diff)
    return case


def gate_pr(repo: str, number: int, comment: bool = False,
            advisory: bool = True) -> int:
    """Gate one pull request. Returns an exit code: 0 pass, 1 blocked,
    2 not gateable (no ontology / no diff). With --comment the verdict
    is posted on the PR (needs GH_TOKEN)."""
    import os

    from .cli import gate_decision
    from .ontology import ProjectOntology

    onto = ProjectOntology.load(repo.replace("/", "-"))
    if not onto:
        print(f"no ontology for {repo} — run: ./facty research {repo} "
              f"(the ontology lives in .facty/ontologies/, committed)")
        return 2

    try:
        case = materialize_pr(repo, number, ROOT / ".cache" / "gate-pr" / repo.replace("/", "-"))
    except RuntimeError as e:
        print(str(e))
        return 2

    mech = not os.environ.get("MISTRAL_API_KEY")
    out = gate_decision(case, onto, mechanical_only=mech)
    print(out.get("summary", ""))
    print(json.dumps(out, indent=1))

    # the natural-language explanation (LLM as communicator, not judge —
    # cached, replays deterministically, falls back to the template)
    if not mech and comment:
        from .cli import _sense_explanation, _sense_check_explanations
        out["explanation"] = _sense_explanation(case, out)
        diff_text = (case / "evidence" / "diff.patch").read_text()
        out["check_explanations"] = _sense_check_explanations(
            case, out.get("checks", []), diff_text)
        if not out["check_explanations"]:
            import sys as _sys
            print("[gate-pr] per-check explanations unavailable — "
                  "falling back to counter detail", file=_sys.stderr)

    if comment:
        from .reasons import (detail as reason_detail, condition as _condition,
                              checklist_line)
        checks = out.get("checks", [])
        check_expls = out.get("check_explanations", {})
        is_ready = out["verdict"] == "ready"

        # DESIGN: verbosity proportional to the need for action.
        #   ready → nothing to do → one line, scannable in 5 seconds
        #   blocked → action needed → the failing check gets a full explanation
        #   unproven → can't judge → say what's missing
        if is_ready:
            # READY: the simplest possible verdict
            icon = "✅"
            lines = [f"### {icon} facty code review: ready to merge"]
            passing = sum(1 for ck in checks if not ck.get("fired", False))
            lines.append(f"\nAll {passing} checks passed"
                        + (" — the code is well-formed, tests have real "
                           "assertions, and the description matches the diff."
                           if passing >= 3 else "."))
            # the full detail is available, just collapsed
            lines.append(f"\n<details><summary>What was checked</summary>\n")
            for ck in checks:
                expl = check_expls.get(ck["rule"], "")
                if expl:
                    lines.append(f"\n- [x] {_condition(ck['rule'])}: {expl}")
                else:
                    # no LLM explanation — the same renderer the workflow
                    # summary uses, so the two surfaces cannot drift
                    lines.append("\n" + checklist_line(ck))
            lines.append("\n\n</details>")
        elif out["verdict"] == "blocked":
            # BLOCKED: the human needs to know WHAT to fix and HOW
            icon = "❌"
            lines = [f"### {icon} facty code review: not ready"]
            # the failing checks get full explanations — these are the actionable items
            for ck in checks:
                if ck.get("fired"):
                    cond = _condition(ck["rule"])
                    remedy = reason_detail(ck["rule"])
                    expl = check_expls.get(ck["rule"], "")
                    lines.append(f"\n**{cond}** — {remedy}")
                    if expl:
                        lines.append(f"\n> {expl}")
            # passing checks are one-liners (context, not the point)
            passing = [ck for ck in checks if not ck.get("fired", False)]
            if passing:
                lines.append("\nEverything else passed:")
                for ck in passing:
                    lines.append(f"- [x] {_condition(ck['rule'])}")

            # tell the human the next step: fix, push, re-review
            lines.append("\n---\n"
                        "Fix the issue above and push — the review will re-run "
                        "automatically on your next commit. If it passes, the PR "
                        "will merge without further action.")
        else:
            # UNPROVEN: say what's missing
            lines = [f"### ⚠️ facty code review: could not fully evaluate"]
            lines.append("\n" + out.get("summary", ""))
            if mech:
                lines.append("\n*MISTRAL_API_KEY is not set — the description "
                             "match and test coverage checks were not evaluated. "
                             "The mechanical checks all passed.*")

        # trace: only if there's actual content (blocked PRs have trace entries)
        trace_lines = [t for t in out.get("trace", []) if t.strip()]
        if trace_lines and not is_ready:
            lines.append("\n<details><summary>trace</summary>\n\n```\n"
                         + "\n".join(trace_lines) + "\n```\n\n</details>")

        if advisory:
            lines.append("\n*(advisory — this review does not block the merge)*")

        body = "\n".join(lines)
        _sh(["gh", "pr", "comment", str(number), "-R", repo, "--body", body])
        # chatter goes to stderr: stdout is the machine contract
        # (summary line + verdict JSON), so `tail -n +2` yields pure JSON
        print(f"comment posted on {repo}#{number}", file=sys.stderr)

    if not advisory:
        # blocking mode: anything that is not an affirmative "ready" fails.
        # "blocked" names a rule; "unproven" means the gate could not fully
        # judge (e.g. keyless CI without MISTRAL_API_KEY) — both fail closed.
        if out["verdict"] != "ready":
            return 1
    return 0
