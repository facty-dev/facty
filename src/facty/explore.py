"""The exploration turn: extend the project ontology with domain layers.

The BASE ontology (research.py) captures structure — where source lives, what
the test framework is. But a repo's domain has specific concerns the base
layer cannot know: auth flows, API contracts, migration scripts, plugin
systems, CSS theming, whatever matters to THIS codebase.

The exploration turn is the LLM's *designated* turn to discover those layers
before any judging happens. It reads a changeset (or the repo more broadly)
and asks: what domain-specific concerns does THIS change touch that the base
ontology has no layer for? The output is DomainLayer documents — repo-specific,
committed to the case branch, readable by the pack's rules.

This is the turn the user asked for: the loop needs at least one step that
explores the domain-specific structure before the deterministic rules fire,
because without it the rules judge against a generic ontology that misses
what this repo actually cares about.
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

EXPLORE_PROMPT = """You are exploring a repository's DOMAIN — the specific
concerns this codebase has that generic review rules cannot cover.

The base ontology already knows the structure:
  source lives in: {source_pattern}
  tests live in: {test_pattern} (framework: {test_framework})
  conventions: {conventions}

Now look at this changeset and the repo's recent history. What DOMAIN-SPECIFIC
layers does this codebase care about that the base ontology has no layer for?

A domain layer is a named concern with:
- a question it answers about a changeset (yes/no, answerable from the diff)
- the file paths it concerns
- the specific rules/conventions that apply, quoted from the repo

Think about:
- API contracts and surface changes (public methods, exports, route handlers)
- migration/schema concerns (if the repo has a database layer)
- build/deployment specifics (custom scripts, CI conventions beyond the base)
- security-sensitive areas (auth, permissions, input validation)
- performance conventions (this repo's specific hot paths)
- framework-specific patterns (middleware chains, lifecycle hooks, event handlers)

Here is the changeset to explore against:

{diff}

And the repo's recent merged PR titles for context:
{recent}

Answer with exactly this JSON array (empty if no domain layers apply):
[{{"id": "kebab-case-slug",
  "name": "Human Readable Name",
  "question": "yes/no question answerable from the diff about this domain concern",
  "paths": ["specific/file/patterns"],
  "rules": ["convention or rule, quoted from the repo where possible"],
  "source": "where you found this: file:line or PR#123"}}]

Do NOT invent layers the repo doesn't actually have. If the change is
well-covered by the base ontology's structure and conventions, return [].
"""

SYSTEM = "You are a domain analyst. You answer with JSON only."


def explore(case_dir: Path, onto) -> list[dict]:
    """The exploration turn. Returns DomainLayer documents.

    Takes the project ontology (from research.py) and a changeset; returns
    domain-specific layers the base ontology missed. These become DomainLayer
    docs in the case branch, readable by the pack's rules.
    """
    import subprocess

    ev = case_dir / "evidence"
    diff = (ev / "diff.patch").read_text()[:6000] if (ev / "diff.patch").exists() else ""
    recent = _recent_titles(onto.repo) if onto.repo else ""

    conventions = "\n".join(f"  - {r.statement} ({r.source})" for r in onto.rules[:5])
    if not conventions:
        conventions = "  (none found)"

    from . import sensing
    prompt = EXPLORE_PROMPT.format(
        source_pattern=onto.source.path_pattern,
        test_pattern=onto.tests.path_pattern,
        test_framework=onto.tests.framework,
        conventions=conventions,
        diff=diff,
        recent=recent,
    )
    text = sensing.sense_text(prompt)

    # parse the JSON array
    start = text.find("[")
    end = text.rfind("]")
    if start < 0 or end < 0:
        return []
    try:
        layers = json.loads(text[start:end + 1])
    except json.JSONDecodeError:
        return []

    # validate: every layer has the required fields
    valid = []
    for layer in layers:
        if not isinstance(layer, dict):
            continue
        if not layer.get("id") or not layer.get("question"):
            continue
        if not layer.get("paths"):
            continue
        valid.append({
            "@type": "DomainLayer",
            "id": layer["id"],
            "name": layer.get("name", layer["id"]),
            "question": layer["question"],
            "paths": layer.get("paths", []),
            "rules": layer.get("rules", []),
            "source": layer.get("source", ""),
        })
    return valid


def _recent_titles(repo: str) -> str:
    """Recent merged PR titles for domain context."""
    try:
        cp = subprocess.run(
            ["gh", "api", "-X", "GET", "search/issues",
             "-f", f"q=repo:{repo} is:pr is:merged",
             "-f", "per_page=10", "--jq", '[.items[] | .title] | join("\\n")'],
            capture_output=True, text=True, timeout=30, check=False)
        return (cp.stdout or "")[:1500]
    except Exception:
        return ""


if __name__ == "__main__":
    import sys
    from .ontology import ProjectOntology
    repo = sys.argv[1] if len(sys.argv) > 1 else "jquery/jquery"
    onto = ProjectOntology.load(repo.replace("/", "-"))
    if onto:
        layers = explore(Path(sys.argv[2]) if len(sys.argv) > 2 else Path("."), onto)
        print(json.dumps(layers, indent=1))
    else:
        print(f"no ontology for {repo}; run ./facty research {repo} first")
