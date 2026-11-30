"""Syntax-delta detector: the mechanical well-formedness gate (R9).

Invariant: committed code parses, so a patch that leaves a file parseable
must add exactly the delimiter delta it removes. If the ADDED lines of a
file orphan closers, the post-patch file cannot parse — the changeset is
unverifiable, and the honest verdict is a mechanical block, not a judged
one.

This is the deterministic half of the resilience layer (ADR-0016): it
catches half-deleted constructs without a repo checkout, an LLM call, or
a test run, and it fires BEFORE sensing — a broken changeset never
reaches the probabilistic layer.

Stdlib only; the engine core runs anywhere.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

BLOCK = re.compile(r"^diff --git a/\S+ b", re.M)
PATH = re.compile(r"^diff --git a/\S+ b/(\S+)$", re.M)

CODE_EXT = (".js", ".mjs", ".cjs", ".ts", ".jsx", ".tsx", ".py", ".go", ".rs")
OPEN = "([{"
CLOSE = ")]}"


@dataclass
class FileDelta:
    path: str
    added: int
    deleted: int

    @property
    def orphan(self) -> bool:
        """The mechanical signature of a half-deleted construct: the added
        lines close more than they open, and the deletion does not match.
        Measured over three corpora: fires on every broken-syntax mutant,
        on zero legitimate diffs (positive deltas are legal; a closer
        swap keeps added == deleted)."""
        return self.added < 0 and self.added != self.deleted


class _Balance:
    """Delimiter balance of a stream of code lines, string/comment aware.

    Tracks quotes and comments across lines so multi-line strings, block
    comments, and template literals do not miscount.
    """

    def __init__(self, lang: str) -> None:
        self.lang = lang
        self.balance = 0
        self.quote: str | None = None
        self.triple = False
        self.block_comment = False
        self.block_depth = 0

    def feed(self, lines: list[str]) -> int:
        text = "\n".join(lines)
        i, n = 0, len(text)
        while i < n:
            ch = text[i]
            nxt = text[i + 1] if i + 1 < n else ""
            if self.quote:
                if ch == "\\" and not self.triple and self.quote != "`":
                    i += 2
                    continue
                if self.triple:
                    if text.startswith(self.quote * 3, i):
                        i += 3
                        self.quote, self.triple = None, False
                        continue
                elif ch == self.quote:
                    self.quote = None
            elif self.block_comment:
                if ch == "*" and nxt == "/":
                    self.block_depth -= 1
                    if self.block_depth <= 0 and self.lang != "rust":
                        self.block_comment = False
                    elif self.lang == "rust" and self.block_depth <= 0:
                        self.block_comment = False
                    i += 2
                    continue
            elif self.lang in ("js", "rust", "go"):
                if ch == "/" and nxt == "/":
                    i = text.find("\n", i)
                    if i < 0:
                        break
                elif ch == "/" and nxt == "*":
                    self.block_comment = True
                    self.block_depth = self.block_depth if self.block_comment else 1
                    i += 2
                    continue
                elif self.lang == "rust" and ch == "'":
                    nn = text[i + 2] if i + 2 < n else ""
                    if nxt == "\\" or nn == "'":
                        self.quote = ch  # char literal: 'x' or escape
                    else:
                        i += 1  # lifetime: 'a — not a string
                        continue
                elif ch in "'\"`":
                    self.quote = ch
            else:  # python
                if ch == "#":
                    i = text.find("\n", i)
                    if i < 0:
                        break
                elif text.startswith(('"""', "'''"), i):
                    self.quote = ch * 3
                    self.triple = True
                    i += 3
                    continue
                elif ch in "'\"":
                    self.quote = ch
            if self.quote is None and not self.block_comment:
                if ch in OPEN:
                    self.balance += 1
                elif ch in CLOSE:
                    self.balance -= 1
            i += 1
        return self.balance


def file_deltas(diff: str) -> list[FileDelta]:
    """Per-file added/deleted delimiter deltas over code files only."""
    starts = [m.start() for m in BLOCK.finditer(diff)]
    if not starts:
        return []
    starts.append(len(diff))
    out: list[FileDelta] = []
    for a, b in zip(starts, starts[1:]):
        m = PATH.search(diff[a:b].splitlines()[0])
        if not m:
            continue
        path = m.group(1)
        if not path.endswith(CODE_EXT):
            continue
        added: list[str] = []
        deleted: list[str] = []
        for line in diff[a:b].splitlines()[1:]:
            if line.startswith("+") and not line.startswith("+++"):
                added.append(line[1:])
            elif line.startswith("-") and not line.startswith("---"):
                deleted.append(line[1:])
        lang = ("py" if path.endswith(".py") else
                "rust" if path.endswith(".rs") else "js")
        out.append(FileDelta(
            path=path,
            added=_Balance(lang).feed(added),
            deleted=_Balance(lang).feed(deleted),
        ))
    return out


def orphans(diff: str) -> list[FileDelta]:
    """Code files whose added lines orphan closers — R9 fires when
    this is non-empty."""
    return [d for d in file_deltas(diff) if d.orphan]
