"""The project ontology: a repo's brownfield structure, conventions, and priors.

Three layers, deliberately thin — the classes constrain that values exist and
are quotable from the repo's own files; the research phase (LLM, induction)
populates them; the pack (rules, deduction) reads them. No W3C, no RDF, no
OWL — plain TerminusDB-compatible JSON documents.

Layer 1: STRUCTURE   mechanically extractable from the repo tree
Layer 2: CONVENTIONS the repo's own written rules, each quoted from its source
Layer 3: PRIORS      the brownfield's measured enforcement gap, from history
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass, field, asdict
from pathlib import Path

# ontology files live in the repo's .facty/ dir (machine-local, gitignored)
ROOT = Path(__file__).resolve().parent.parent.parent


# ── Layer 1: STRUCTURE ──────────────────────────────────────────────────

@dataclass
class SourceTree:
    """Where source code lives and what language it is."""
    path_pattern: str = "src/**/*.js"     # glob-ish: "lib/**/*.js", "packages/*/src/**/*.ts"
    language: str = "javascript"

    def touches(self, paths: list[str]) -> bool:
        return any(_glob_match(self.path_pattern, p) for p in paths)


@dataclass
class TestTree:
    """Where tests live, what framework, what assertions look like."""
    path_pattern: str = "test/unit/**/*.js"
    framework: str = "qunit"               # qunit | mocha | jest | pytest | ...
    assertion_tokens: list[str] = field(default_factory=lambda: [
        "assert", "equal(", "expect(", "===", "!==", "ok(",
    ])

    def touches(self, paths: list[str]) -> bool:
        return any(_glob_match(self.path_pattern, p) for p in paths)


@dataclass
class ConfigTree:
    """What's configuration/docs/chore — not code, not tests."""
    path_patterns: list[str] = field(default_factory=lambda: [
        "*.md", "*.rst", "*.txt", "build/**", ".github/**", ".git*", "AUTHORS",
        "LICENSE", "CHANGELOG*", "HISTORY*", ".mailmap", ".editorconfig",
        ".eslintignore", ".eslintrc*", ".npmrc", ".prettierrc*", "Makefile",
        "*.lock", "*.toml", "*.yml", "*.yaml", "docs/**", "examples/**",
    ])

    def is_config_only(self, paths: list[str]) -> bool:
        return all(any(_glob_match(pat, p) for pat in self.path_patterns) for p in paths)


@dataclass
class BuildSystem:
    """How to build and run tests — for the executed checks."""
    build_command: str = ""
    test_command: str = ""


# ── Layer 2: CONVENTIONS ────────────────────────────────────────────────

@dataclass
class ConventionRule:
    """A rule from the repo's own docs, quoted so it can be verified."""
    statement: str = ""
    source: str = ""                      # file:line, e.g. "CONTRIBUTING.md:12"
    enforced: bool = True                 # measured from history, not asserted


@dataclass
class ExemptionPattern:
    """A class of change this repo accepts without the usual requirements."""
    condition: str = ""
    source: str = ""


@dataclass
class CommitConvention:
    """How commits are formatted here."""
    format: str = ""
    source: str = ""


# ── Layer 3: PRIORS ────────────────────────────────────────────────────

@dataclass
class ConventionPrior:
    """A measured enforcement rate from the repo's own merge history."""
    convention: str = ""                  # "tests-added-when-source-changed"
    observed_rate: float = 0.0            # 0.72 = 72% of qualifying merged PRs
    sample_size: int = 0
    source: str = ""                      # "merge-history:n=44"


# ── the whole thing ─────────────────────────────────────────────────────

@dataclass
class ProjectOntology:
    """The brownfield's structure, conventions, and priors. One per repo."""
    repo: str = ""
    source: SourceTree = field(default_factory=SourceTree)
    tests: TestTree = field(default_factory=TestTree)
    config: ConfigTree = field(default_factory=ConfigTree)
    build: BuildSystem = field(default_factory=BuildSystem)
    rules: list[ConventionRule] = field(default_factory=list)
    exemptions: list[ExemptionPattern] = field(default_factory=list)
    commit: CommitConvention = field(default_factory=CommitConvention)
    priors: list[ConventionPrior] = field(default_factory=list)

    def to_json(self) -> str:
        return json.dumps(asdict(self), indent=1)

    @classmethod
    def from_json(cls, text: str) -> "ProjectOntology":
        d = json.loads(text)
        o = cls(repo=d.get("repo", ""))
        o.source = SourceTree(**d.get("source", {}))
        o.tests = TestTree(**d.get("tests", {}))
        o.config = ConfigTree(**d.get("config", {}))
        o.build = BuildSystem(**d.get("build", {}))
        o.rules = [ConventionRule(**r) for r in d.get("rules", [])]
        o.exemptions = [ExemptionPattern(**e) for e in d.get("exemptions", [])]
        o.commit = CommitConvention(**d.get("commit", {}))
        o.priors = [ConventionPrior(**p) for p in d.get("priors", [])]
        return o

    def save(self, repo_slug: str, base: Path | None = None) -> Path:
        out_dir = (base or ROOT) / ".facty" / "ontologies"
        out_dir.mkdir(parents=True, exist_ok=True)
        out = out_dir / f"{repo_slug}.json"
        out.write_text(self.to_json())
        return out

    @classmethod
    def load(cls, repo_slug: str, base: Path | None = None) -> "ProjectOntology | None":
        p = (base or ROOT) / ".facty" / "ontologies" / f"{repo_slug}.json"
        if not p.exists():
            # A fork (facty-dev-express) serves the same project as its
            # upstream (expressjs-express): fall back to the committed
            # ontology whose repo carries the same project name. An exact
            # file for this slug always wins, so a fork that needs its own
            # ontology simply commits one under its own slug.
            name = repo_slug.rsplit("-", 1)[-1]
            for cand in sorted(p.parent.glob(f"*-{name}.json")):
                try:
                    o = cls.from_json(cand.read_text())
                except Exception:
                    continue
                if o.repo.rsplit("/", 1)[-1] == name:
                    return o
            return None
        return cls.from_json(p.read_text())


def _expand_braces(pattern: str) -> list[str]:
    """One level of {a,b,c} brace expansion — the research phase emits
    brace globs for multi-root repos ({cmd,pkg,plugin}/...)."""
    import re as _re
    m = _re.search(r"\{([^{}]+)\}", pattern)
    if not m:
        return [pattern]
    head, tail = pattern[:m.start()], pattern[m.end():]
    return [head + alt + tail for alt in m.group(1).split(",")]


def _glob_match(pattern: str, path: str) -> bool:
    for pat in _expand_braces(pattern):
        if _glob_match_one(pat, path):
            return True
    return False


def _glob_match_one(pattern: str, path: str) -> bool:
    """Enough glob for path prefixes: 'src/**' matches 'src/a/b.js', and
    'lib/**/*.js' matches 'lib/router/layer.js'. Handles the research
    phase's verbose descriptions by extracting the first path-like token."""
    # extract the first path-shaped prefix from a verbose description
    import re as _re
    m = _re.search(r'([\w./@*~-]+(?:/\*\*|/)?)', pattern)
    if not m:
        return False
    pat = m.group(1)
    # strip trailing qualifiers
    for junk in ("(plus", "(unit", "(acceptance", "(with", "(when", "(but", "(and", "(or", "(if"):
        pat = pat.split(junk)[0].rstrip()
    if not pat or pat.endswith("("):
        return False
    if pat.startswith("**"):
        # leading **: '*/X' with fnmatch (its * crosses separators), so
        # '**/OWNERS' matches OWNERS at any depth and '**/*_test.go' any
        # depth — never 'everything' (the empty-prefix bug: startswith("")
        # is always true, so a leading-** pattern used to match all paths)
        import fnmatch as _fn
        return _fn.fnmatch(path, pat.replace("**", "*"))
    if "**" in pat:
        prefix = pat.split("**")[0]
        return path.startswith(prefix)
    # also match directory prefixes: "lib/" matches "lib/router.js"
    return path.startswith(pat) or path == pat.rstrip("/")
