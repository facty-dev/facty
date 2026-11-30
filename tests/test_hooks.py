"""Hook handler tests (ADR-0018): the harness-invoked verification layer.

Run: uv run pytest tests/test_hooks.py
Covers the vibe hooks wire protocol paths with fixture payloads; no LLM
(any full-gate path is opt-in via FACTY_HOOK_GATE and not exercised here).
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

from facty import hooks


def test_pre_tool_edit_orphan_is_denied():
    payload = {"hook_event_name": "pre_tool", "tool_name": "file_system.edit",
               "tool_input": {"file_path": "src/a.js",
                              "old_string": "foo(function() {",
                              "new_string": "}"}}
    code, resp = hooks.run(json.dumps(payload))
    assert code == 0 and resp["decision"] == "deny"
    assert "orphan" in resp["reason"] and "src/a.js" in resp["reason"]


def test_pre_tool_edit_balanced_swap_allowed():
    payload = {"hook_event_name": "pre_tool", "tool_name": "file_system.edit",
               "tool_input": {"file_path": "src/a.js",
                              "old_string": "if (a) {",
                              "new_string": "if (b) {"}}
    code, resp = hooks.run(json.dumps(payload))
    assert code == 0 and resp["decision"] == "allow"


def test_pre_tool_edit_non_code_allowed():
    payload = {"hook_event_name": "pre_tool", "tool_name": "file_system.edit",
               "tool_input": {"file_path": "README.md",
                              "old_string": "a", "new_string": "}{"}}
    code, resp = hooks.run(json.dumps(payload))
    assert code == 0 and resp["decision"] == "allow"


def test_pre_tool_write_imbalance_reports_not_denies():
    payload = {"hook_event_name": "pre_tool",
               "tool_name": "file_system.write_file",
               "tool_input": {"file_path": "src/a.js", "content": "});"}}
    code, resp = hooks.run(json.dumps(payload))
    assert code == 0 and resp["decision"] == "allow"
    assert "imbalance" in resp.get("system_message", "")


def test_post_agent_orphaning_diff_denied(tmp_path):
    repo = tmp_path / "r"
    repo.mkdir()
    (repo / "a.js").write_text("x = 1;\n")
    _git(repo, "init")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-m", "init")
    (repo / "a.js").write_text("x = 1;\n});\n")  # orphaned closer in the diff
    payload = {"hook_event_name": "post_agent", "cwd": str(repo)}
    code, resp = hooks.run(json.dumps(payload))
    assert code == 0 and resp["decision"] == "deny"
    assert "a.js" in resp["reason"]


def test_post_agent_clean_diff_allowed(tmp_path):
    repo = tmp_path / "r"
    repo.mkdir()
    (repo / "a.js").write_text("x = 1;\n")
    _git(repo, "init")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-m", "init")
    (repo / "a.js").write_text("x = 2;\n")
    payload = {"hook_event_name": "post_agent", "cwd": str(repo)}
    code, resp = hooks.run(json.dumps(payload))
    assert code == 0 and resp["decision"] == "allow"


def test_unknown_event_passes_through():
    code, resp = hooks.run(json.dumps({"hook_event_name": "notification"}))
    assert code == 0 and resp == {}


def test_garbage_stdin_fail_opens():
    code, resp = hooks.run("not json at all")
    assert code == 0 and resp == {}


def _git(cwd: Path, *args: str) -> None:
    subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *args],
                   cwd=str(cwd), capture_output=True, check=True)
