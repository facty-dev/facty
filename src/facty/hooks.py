"""Facty as a hook handler: harness-invoked verification (ADR-0018).

An MCP server is AGENT-invoked — the LLM chooses to ask, and an agent
under pressure will not always choose to. A hook is HARNESS-invoked —
the gate runs whether the agent wants it or not. This module implements
the vibe hooks wire protocol (stdin JSON → exit code + stdout JSON) so
the deterministic layer sits between the agent loop's steps:

    pre_tool (edit)   → R9 on the old/new string pair — the precise
                         diff invariant, zero false positives measured
                         over three corpora; a broken edit is DENIED
                         before it touches the file
    pre_tool (write)  → whole-file balance check — a report, not a
                         deny (the whole-file signal is noisier than
                         the pair invariant)
    post_agent        → the mechanical layer over the turn's cumulative
                         git diff; a deny comes back as a retry message,
                         closing the loop: the agent must address the
                         named rule or stop
    session_start     → the repo's own conventions (from the project
                         ontology) as additional_context for the AGENT —
                         sensing prompts stay clean (measured: ontology
                         in a sensing prompt costs 13% recall)

Wire protocol (vibe hooks): JSON in on stdin, exit 0 + structured JSON
on stdout. stderr is diagnostics only. Failure is the caller's default
(fail-open) unless the hook is configured strict — facty never blocks on
its own crash.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

from .syntax import _Balance, file_deltas

EDIT_TOOLS = ("file_system.edit", "edit")
WRITE_TOOLS = ("file_system.write_file", "write_file")
CODE_EXT = (".js", ".mjs", ".cjs", ".ts", ".jsx", ".tsx", ".py")
HOOK_DOC = "https://docs.mistral.ai/vibe/code/overview"


def _balance(text: str, lang: str) -> int:
    return _Balance(lang).feed(text.splitlines())


def _lang_for(path: str) -> str:
    return "py" if path.endswith(".py") else "js"


def _pair_delta(old: str, new: str, lang: str) -> tuple[int, int]:
    """The R9 invariant at statement scale: the new string must open
    exactly what the old string opened — committed code parses, so a
    mismatch means the post-edit file cannot parse."""
    return _balance(new, lang), _balance(old, lang)


def handle_pre_tool_edit(payload: dict) -> dict:
    ti = payload.get("tool_input") or {}
    path = str(ti.get("file_path") or ti.get("path") or "")
    if not path.endswith(CODE_EXT):
        return {"decision": "allow"}
    old = str(ti.get("old_string") or "")
    new = str(ti.get("new_string") or "")
    if not old or not new or old == new:
        return {"decision": "allow"}
    added, deleted = _pair_delta(old, new, _lang_for(path))
    if added < 0 and added != deleted:
        return {"decision": "deny",
                "reason": f"unparseable-changeset: the edit orphans closers in {path}: delimiter "
                          f"delta {added} vs {deleted} — the post-edit file "
                          f"cannot parse. Fix the construct before writing it."}
    return {"decision": "allow"}


def handle_pre_tool_write(payload: dict) -> dict:
    ti = payload.get("tool_input") or {}
    path = str(ti.get("file_path") or ti.get("path") or "")
    if not path.endswith(CODE_EXT):
        return {"decision": "allow"}
    content = str(ti.get("content") or "")
    bal = _balance(content, _lang_for(path))
    if bal != 0:
        return {"decision": "allow",
                "system_message": f"facty: {path} has a delimiter imbalance "
                                  f"of {bal} — this content probably does not "
                                  f"parse."}
    return {"decision": "allow"}


def _git_diff(cwd: str) -> str:
    r = subprocess.run(["git", "diff", "HEAD"], cwd=cwd, capture_output=True,
                       text=True, check=False)
    return r.stdout if r.returncode == 0 else ""


def handle_post_agent(payload: dict) -> dict:
    """The mechanical layer over this turn's cumulative diff. A deny is
    returned to the agent as a retry message — it must address the named
    rule or stop. With FACTY_HOOK_GATE=1 the full gate runs too (sensing
    included; slower — used in CI-like settings, not interactively)."""
    cwd = payload.get("cwd") or "."
    diff = _git_diff(cwd)
    if not diff.strip():
        return {"decision": "allow"}

    deltas = [d for d in file_deltas(diff) if d.orphan]
    if deltas:
        detail = "; ".join(f"{d.path}: added {d.added} vs deleted {d.deleted}"
                          for d in deltas)
        return {"decision": "deny",
                "reason": f"the changeset orphans closers and cannot parse "
                          f"({detail}). Fix these files before finishing the "
                          f"turn."}

    import os
    if os.environ.get("FACTY_HOOK_GATE") == "1":
        return _full_gate(payload, cwd, diff)
    return {"decision": "allow"}


def _full_gate(payload: dict, cwd: str, diff: str) -> dict:
    """Run the complete v19 gate over the turn's changeset."""
    from .cli import gate_decision
    from .ontology import ProjectOntology

    repo = _detect_repo(cwd)
    onto = ProjectOntology.load(repo.replace("/", "-")) if repo else None
    if not onto:
        return {"decision": "allow"}

    case_dir = Path(cwd) / ".facty" / "hook-case"
    ev = case_dir / "evidence"
    ev.mkdir(parents=True, exist_ok=True)
    (ev / "diff.patch").write_text(diff)
    (ev / "title.txt").write_text((payload.get("response_text") or "turn")[:200] + "\n")
    (ev / "body.md").write_text(payload.get("response_text") or "")
    out = gate_decision(case_dir, onto)
    if out["verdict"] == "blocked":
        return {"decision": "deny",
                "reason": "review gate: " + " | ".join(out["trace"][:2])}
    return {"decision": "allow"}


def _detect_repo(cwd: str) -> str:
    r = subprocess.run(["git", "remote", "get-url", "origin"], cwd=cwd,
                       capture_output=True, text=True, check=False)
    if r.returncode != 0:
        return ""
    m = re.search(r"[:/]([^/:]+/[^/]+?)(?:\.git)?$", r.stdout.strip())
    return m.group(1) if m else ""


def handle_session_start(payload: dict) -> dict:
    """The repo's own conventions as context for the AGENT. The sensing
    prompts inside the gate stay clean — this is a different layer: the
    coding agent reads conventions; the gate's sensing never sees them."""
    cwd = payload.get("cwd") or "."
    from .ontology import ProjectOntology
    repo = _detect_repo(cwd)
    onto = ProjectOntology.load(repo.replace("/", "-")) if repo else None
    if not onto:
        return {}
    conv = getattr(onto, "conventions", None) or getattr(onto, "rules", None) or []
    rules = [getattr(c, "rule", None) or (c.get("rule") if isinstance(c, dict) else str(c))
             for c in conv][:8]
    ctx = (f"Project conventions (measured, from the facty ontology for "
           f"{repo}):\n"
           f"- source tree: {onto.source.path_pattern}; "
           f"tests: {onto.tests.path_pattern} ({onto.tests.framework})\n")
    if rules:
        ctx += "- conventions:\n" + "\n".join(f"  * {r}" for r in rules) + "\n"
    ctx += ("Behaviour changes need covering test changes; the review gate "
            "blocks a changeset whose source changes are not accounted for "
            "by tests or by the described change.\n")
    return {"hook_specific_output": {"additional_context": ctx}}


def run(stdin_text: str) -> tuple[int, dict]:
    """Entry: stdin JSON in, (exit_code, response) out."""
    try:
        payload = json.loads(stdin_text or "{}")
    except json.JSONDecodeError:
        return 0, {}  # not ours to judge; the harness fail-opens
    event = payload.get("hook_event_name", "")

    if event == "pre_tool":
        tool = str(payload.get("tool_name") or "")
        if any(t in tool for t in EDIT_TOOLS):
            return 0, handle_pre_tool_edit(payload)
        if any(t in tool for t in WRITE_TOOLS):
            return 0, handle_pre_tool_write(payload)
        return 0, {}
    if event == "post_agent":
        return 0, handle_post_agent(payload)
    if event == "session_start":
        return 0, handle_session_start(payload)
    return 0, {}


def main() -> int:
    code, resp = run(sys.stdin.read())
    if resp:
        print(json.dumps(resp))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
