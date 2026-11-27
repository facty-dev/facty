"""The research phase: read a repository into a typed project ontology.

One induction call per repository (not per case, not per PR): the LLM observes
the repo's directory tree, CONTRIBUTING docs, package manifest, and a sample
of merged PR changed-file lists, then drafts the three-layer ontology that a
review gate's rules read for path scoping and convention enforcement.

The ontology is cached in .facty/ontologies/<repo>.json and versioned with the
pack that consumes it. This is the missing brownfield layer: the repo already
contains everything needed — this module reads it into typed form.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
from pathlib import Path

from .ontology import (
    ProjectOntology, SourceTree, TestTree, ConfigTree, BuildSystem,
    ConventionRule, ExemptionPattern, CommitConvention, ConventionPrior,
)

ROOT = Path(__file__).resolve().parent.parent

RESEARCH_PROMPT = """You are researching a software repository to build its ontology —
the structural facts and conventions a code-review gate needs to judge
changes against THIS repo's own rules, not generic ones.

Repository: {repo}

## Directory listing
{tree}

## CONTRIBUTING / PR template
{contributing}

## Package manifest
{manifest}

## Recent merged PR titles
{recent}

## Changed-file lists from recent merged PRs
{changed_files}

Draft the ontology as JSON:
{{"source": {{"path_pattern": "...", "language": "..."}},
  "tests": {{"path_pattern": "...", "framework": "...", "assertion_tokens": [...]}},
  "config": {{"path_patterns": [...]}},
  "rules": [{{"statement": "...", "source": "file:line"}}],
  "exemptions": [{{"condition": "...", "source": "..."}}],
  "priors": [{{"convention": "...", "observed_rate": 0.0, "sample_size": 0}}]}}

Requirements: quote from the repo's own files; do not invent; path_pattern is
a glob prefix like "src/**" or "lib/**".
"""

SYSTEM = "You are a repository analyst. You answer with JSON only."


def _sh(cmd: list[str]) -> str:
    try:
        cp = subprocess.run(cmd, capture_output=True, text=True, timeout=30, check=False)
        return (cp.stdout or "")
    except Exception:
        return ""


def _directory_tree(repo: str) -> str:
    out = _sh(["gh", "api", f"repos/{repo}/contents/",
               "--jq", '[.[] | .name + (if .type == "dir" then "/" else "" end)] | join("\n")'])
    return out[:3000] or "(unavailable)"


def _contributing(repo: str) -> str:
    import base64
    for path in ("CONTRIBUTING.md", "CONTRIBUTING.rst", ".github/CONTRIBUTING.md",
                 ".github/PULL_REQUEST_TEMPLATE.md"):
        out = _sh(["gh", "api", f"repos/{repo}/contents/{path}", "--jq", ".content"])
        if out.strip() and "Not Found" not in out:
            try:
                return base64.b64decode(out.strip()).decode()[:4000]
            except Exception:
                pass
    return "(not found)"


def _manifest(repo: str) -> str:
    import base64
    for path in ("package.json", "pyproject.toml", "Cargo.toml"):
        out = _sh(["gh", "api", f"repos/{repo}/contents/{path}", "--jq", ".content"])
        if out.strip() and "Not Found" not in out:
            try:
                return base64.b64decode(out.strip()).decode()[:2500]
            except Exception:
                pass
    return "(not found)"


def _recent_prs(repo: str) -> tuple[str, str]:
    titles = _sh(["gh", "api", "-X", "GET", "search/issues",
                  "-f", f"q=repo:{repo} is:pr is:merged",
                  "-f", "per_page=15", "--jq", '[.items[] | .title] | join("\n")'])[:2000]
    numbers = _sh(["gh", "api", "-X", "GET", "search/issues",
                   "-f", f"q=repo:{repo} is:pr is:merged",
                   "-f", "per_page=5", "--jq", "[.items[] | .number] | join(\" \")"]).split()
    samples = []
    for n in numbers[:5]:
        files = _sh(["gh", "api", f"repos/{repo}/pulls/{n}/files",
                     "--jq", '[.[] | .filename] | join(", ")'])
        if files.strip() and "Not Found" not in files:
            samples.append(f"PR #{n}: {files[:300]}")
    return titles or "(unavailable)", "\n".join(samples)[:3000] or "(unavailable)"


def research(repo: str, force: bool = False) -> ProjectOntology:
    """One research call per repo. The ontology is the pack's input."""
    slug = repo.replace("/", "-")
    existing = ProjectOntology.load(slug)
    if existing and not force:
        return existing

    titles, changed = _recent_prs(repo)
    prompt = RESEARCH_PROMPT.format(
        repo=repo, tree=_directory_tree(repo), contributing=_contributing(repo),
        manifest=_manifest(repo), recent=titles, changed_files=changed)

    from . import sensing
    text = sensing.sense_text(prompt)

    # parse the JSON
    start = text.find("{")
    depth = 0
    d = None
    for i, ch in enumerate(text[start:], start):
        if ch == "{": depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                try:
                    d = json.loads(text[start:i+1])
                    break
                except json.JSONDecodeError:
                    pass
    if d is None:
        raise ValueError(f"research output unparseable: {text[:200]}")

    o = ProjectOntology(repo=repo)
    o.source = SourceTree(**{k: v for k, v in d.get("source", {}).items()
                             if k in ("path_pattern", "language")})
    o.tests = TestTree(**{k: v for k, v in d.get("tests", {}).items()
                         if k in ("path_pattern", "framework", "assertion_tokens")})
    o.config = ConfigTree(path_patterns=d.get("config", {}).get("path_patterns", []))
    o.rules = [ConventionRule(**{k: v for k, v in r.items()
                                 if k in ("statement", "source")})
               for r in d.get("rules", [])]
    o.exemptions = [ExemptionPattern(**{k: v for k, v in e.items()
                                       if k in ("condition", "source")})
                    for e in d.get("exemptions", [])]
    o.priors = [ConventionPrior(**{k: v for k, v in p.items()
                                   if k in ("convention", "observed_rate", "sample_size")})
                for p in d.get("priors", [])]

    o.save(slug)
    return o
