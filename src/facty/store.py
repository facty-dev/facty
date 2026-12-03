"""The git+Ladybug store — ADR-0019's substrate behind the Client interface.

Git is the system of record: every doc is a JSON file
(docs/<Type>/<id>.json) on a case branch; every mutation is a commit
(audit = git log, replay = checkout, time travel = any sha). Writes
are pure plumbing — hash-object → mktree → commit-tree → update-ref —
so there is no working tree to manage and branches are inherently
isolated (an unborn `main` and concurrent case branches just work).
`git worktree add` remains available for humans inspecting a branch.

Reads come straight from git (the source of truth). Queries run on the
disposable session view: the pure-Python WOQL evaluator (woql_eval.py,
stdlib-only — the correctness oracle and the no-dependency fallback)
with the Ladybug embedded view as the optional accelerator — the
differential test asserts both agree byte-for-byte.

Layout (FACTY_STORE_DIR, default <repo>/.facty/store):
  <db>/            one git repo per "database" (cases are branches)

Env: FACTY_STORE_DIR relocates the store (default <repo>/.facty/store).
FACTY_DB / FACTY_REF select the store name and branch (legacy
TERMINUSDB_DB / TERMINUSDB_REF still work).
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path

class StoreError(RuntimeError):
    """The store's error currency — same shape the TerminusDB client used
    (op, status, body) so every existing `except TerminusError` holds."""
    def __init__(self, op: str, status: int, body: str):
        super().__init__(f"store {op} failed: HTTP {status}: {body[:500]}")
        self.op, self.status, self.body = op, status, body


# compat alias: every importer says `TerminusError` — one name change, not fifty
TerminusError = StoreError
from .schema import SCHEMA
from . import woql_eval

REPO = Path(__file__).resolve().parents[2]
_STORE_ROOT: Path | None = None

EMPTY_TREE = "4b825dc642cb6eb9a060e54bf8d69288fbee4904"  # git's canonical empty tree


def store_root() -> Path:
    """Per-call env read — no module cache (tests relocate the store)."""
    return Path(os.environ.get("FACTY_STORE_DIR", str(REPO / ".facty" / "store")))


def _git(db_dir: Path, *args: str, stdin: str | None = None, check: bool = True) -> str:
    r = subprocess.run(
        ["git", "-c", "user.name=facty", "-c", "user.email=facty@local", *args],
        cwd=db_dir, capture_output=True, text=True, input=stdin)
    if check and r.returncode != 0:
        raise StoreError("git " + args[0], 1, r.stderr.strip()[:300])
    return r.stdout


class GitLadybugClient:
    """The Client interface over git + the disposable query view."""

    def __init__(self, url=None, org=None, db=None, user=None, password=None):
        self.db = db or os.environ.get("FACTY_DB") or os.environ.get("TERMINUSDB_DB", "facty")
        self.ref = os.environ.get("FACTY_REF") or os.environ.get("TERMINUSDB_REF", "main")
        self.org, self.url, self.user, self.password = org, url, user, password
        self._schema = woql_eval.Schema(SCHEMA)
        self._docs_cache: dict[str, tuple[str, list[dict]]] = {}  # ref → (sha, docs)
        self._view = None          # the Ladybug session view (lazy)
        self._view_sha: str | None = None

    # ── paths ──────────────────────────────────────────────────────────────
    def _dir(self) -> Path:
        return store_root() / self.db

    def _ref_arg(self) -> str:
        """The git-ish for self.ref (branch name, or a sha for commit: refs)."""
        if self.ref.startswith("commit:"):
            return self.ref[len("commit:"):]
        return self.ref

    def _readonly(self) -> bool:
        return self.ref.startswith("commit:")

    # ── db lifecycle ───────────────────────────────────────────────────────
    def create_db(self, label: str = "facty", comment: str = "") -> dict:
        d = self._dir()
        if d.exists():
            raise StoreError("create_db", 400, f"store {d} already exists")
        d.mkdir(parents=True)
        _git(d, "init", "-b", "main", ".")
        return {"label": label, "comment": comment, "store": str(d)}

    def delete_db(self) -> dict:
        d = self._dir()
        if d.exists():
            shutil.rmtree(d)
        return {"deleted": self.db}

    def db_exists(self) -> bool:
        d = self._dir()
        return d.is_dir() and (d / ".git").exists()

    def install_schema(self, schema, author: str = "facty",
                       message: str = "install schema") -> dict:
        self._commit({"schema.json": json.dumps(schema, indent=1) + "\n"},
                     message or "install schema")
        return {"schema": "installed"}

    # ── plumbing: tree surgery (no working tree anywhere) ──────────────────
    def _branch_sha(self, branch: str) -> str:
        r = subprocess.run(["git", "rev-parse", "--verify", branch],
                           cwd=self._dir(), capture_output=True, text=True)
        return r.stdout.strip() if r.returncode == 0 else ""

    def _tree_of(self, commitish: str) -> str:
        sha = self._branch_sha(f"{commitish}^{{tree}}")
        return sha or EMPTY_TREE

    def _blob(self, content: str) -> str:
        return _git(self._dir(), "hash-object", "-w", "--stdin",
                    stdin=content).strip()

    def _ls_entry(self, tree: str, name: str) -> tuple[str, str] | None:
        """(mode, sha) for one top-level entry of a tree, if present."""
        out = _git(self._dir(), "ls-tree", tree, name, check=False).strip()
        if not out:
            return None
        parts = out.split("\t", 1)
        meta = parts[0].split()
        return (meta[0], meta[2])  # mode, sha

    def _mktree(self, entries: list[tuple[str, str, str, str]]) -> str:
        """entries: (mode, type, sha, name). Empty → the canonical empty tree."""
        if not entries:
            return EMPTY_TREE
        stdin = "\n".join(f"{m} {t} {s}\t{n}" for m, t, s, n in entries)
        return _git(self._dir(), "mktree", stdin=stdin).strip()

    def _upsert_path(self, tree: str, path: str, blob: str) -> str:
        """A new tree with path → blob (creating intermediate trees)."""
        parts = Path(path).parts
        name, rest = parts[0], list(parts[1:])
        existing = self._ls_entry(tree, name)
        if not rest:
            entry_sha = blob
            mode, typ = "100644", "blob"
        else:
            sub = existing[1] if existing and existing[0] == "040000" else EMPTY_TREE
            entry_sha = self._upsert_path(sub, "/".join(rest), blob)
            mode, typ = "040000", "tree"
        return self._rebuild(tree, name, mode, typ, entry_sha)

    def _remove_path(self, tree: str, path: str) -> str:
        parts = Path(path).parts
        name, rest = parts[0], list(parts[1:])
        existing = self._ls_entry(tree, name)
        if existing is None:
            return tree
        if rest:
            if existing[0] != "040000":
                return tree
            new_sub = self._remove_path(existing[1], "/".join(rest))
            if new_sub == EMPTY_TREE:
                return self._rebuild(tree, name, None, None, None)
            return self._rebuild(tree, name, "040000", "tree", new_sub)
        return self._rebuild(tree, name, None, None, None)

    def _rebuild(self, tree: str, name: str, mode: str | None,
                 typ: str | None, sha: str | None) -> str:
        """New tree = old tree's other entries + (name → entry) — or without it."""
        out = _git(self._dir(), "ls-tree", tree).strip()
        entries: list[tuple[str, str, str, str]] = []
        for line in out.splitlines():
            if not line:
                continue
            meta, n = line.split("\t", 1)
            m, t, s = meta.split()
            if n == name:
                continue
            entries.append((m, t, s, n))
        if mode is not None:
            entries.append((mode, typ, sha, name))
        return self._mktree(entries)

    def _commit(self, files: dict[str, str], message: str,
                remove: list[str] | None = None) -> str:
        """Build the new tree from the branch's current tree; commit; move ref."""
        if self._readonly():
            raise StoreError("commit", 400, "read-only ref")
        if not self.db_exists():
            raise StoreError("commit", 404, f"store {self.db} not initialized")
        branch = self.ref
        tree = self._tree_of(branch) if self._branch_sha(branch) else EMPTY_TREE
        for rel, content in files.items():
            tree = self._upsert_path(tree, rel, self._blob(content))
        for rel in remove or []:
            tree = self._remove_path(tree, rel)
        parents = []
        head = self._branch_sha(branch)
        if head:
            parents = ["-p", head]
        new = _git(self._dir(), "commit-tree", tree, *parents,
                   stdin=message or "facty commit").strip()
        _git(self._dir(), "update-ref", f"refs/heads/{branch}", new)
        return new

    # ── the doc set (git reads; the source of truth) ────────────────────────
    def _head_sha(self, ref: str) -> str:
        return self._branch_sha(ref)

    def _invalidate(self) -> None:
        self._docs_cache.pop(self.ref, None)
        self._view = None

    def _all_docs(self) -> list[dict]:
        """All docs on self.ref, @id-synthesized, cached per head sha."""
        ref = self.ref
        sha = self._head_sha(self._ref_arg())
        cached = self._docs_cache.get(ref)
        if cached and cached[0] == sha:
            return cached[1]
        if not sha:
            # Unborn main (fresh store, pre-schema) reads as empty; anything
            # else (a missing branch or bad commit ref) is a 404, like TerminusDB.
            if ref == "main" and not self._readonly():
                docs: list[dict] = []
                self._docs_cache[ref] = (sha, docs)
                return docs
            raise StoreError("get_docs", 404,
                                f"ref {ref!r} does not exist in store {self.db}")
        docs = []
        out = _git(self._dir(), "ls-tree", "-r", "--name-only", self._ref_arg())
        for name in out.splitlines():
            if not (name.startswith("docs/") and name.endswith(".json")):
                continue
            blob = _git(self._dir(), "cat-file", "-p",
                         f"{self._ref_arg()}:{name}")
            d = json.loads(blob)
            d.setdefault("@id", f"{d.get('@type', 'Doc')}/{d.get('id', '')}")
            docs.append(d)
        docs.sort(key=lambda d: (d.get("@type", ""), d.get("id", "")))
        self._docs_cache[ref] = (sha, docs)
        return docs

    def get_all_docs(self) -> list[dict]:
        return self._all_docs()

    def get_doc(self, doc_id: str) -> dict:
        for d in self._all_docs():
            if d.get("@id") == doc_id or d.get("id") == doc_id \
                    or d.get("@id", "").split("/", 1)[-1] == doc_id:
                return d
        raise StoreError("get_doc", 404, f"no document {doc_id} on {self.ref}")

    def delete_doc(self, doc_id: str, author: str = "facty",
                   message: str = "delete") -> dict:
        d = self.get_doc(doc_id)
        rel = f"docs/{d['@type']}/{d['id']}.json"
        self._commit({}, message or f"delete {doc_id}", remove=[rel])
        return {"deleted": d["@id"]}

    # ── writes: docs → files → one commit (the audit trail IS the git log) ──
    def insert_docs(self, docs, author: str = "facty", message: str = "insert",
                    graph_type: str = "instance") -> dict:
        if self._readonly():
            raise StoreError("insert_docs", 400, "read-only ref")
        if not self._branch_sha(self.ref) and self.ref != "main":
            raise StoreError("insert_docs", 404,
                                f"branch {self.ref} does not exist")
        body = docs if isinstance(docs, list) else [docs]
        files: dict[str, str] = {}
        for d in body:
            d = {k: v for k, v in d.items() if k != "@id"}
            t = d.get("@type")
            if t not in self._schema.classes:
                raise StoreError("insert_docs", 400, f"unknown @type {t!r}")
            if not d.get("id"):
                raise StoreError("insert_docs", 400, "doc missing id")
            files[f"docs/{t}/{d['id']}.json"] = json.dumps(d, indent=1) + "\n"
        self._commit(files, message or "insert")
        self._invalidate()
        return [{"@id": f"{d.get('@type')}/{d.get('id')}"} for d in body]

    # ── queries: the disposable view ───────────────────────────────────────
    def query_docs(self, query: dict) -> dict:
        """Read-only. The pure-Python evaluator is the oracle; the Ladybug
        view accelerates when importable. Both must agree."""
        docs = self._all_docs()
        result = woql_eval.evaluate(self._schema, docs, query)
        try:
            import ladybug  # noqa: F401 — optional accelerator
            fast = self._view_query(query)
            if fast is not None:
                return fast
        except ImportError:
            pass
        return result

    def _view_query(self, query: dict) -> dict | None:
        """The Ladybug path: build/refresh the view for this head, translate,
        execute. Returns None (fall back to the evaluator) on any surprise —
        the store never fails because the accelerator did."""
        try:
            import ladybug
            from .woql2cypher import translate
            sha = self._head_sha(self._ref_arg())
            if self._view is None or self._view_sha != sha:
                self._view = self._build_view()
                self._view_sha = sha
            cypher, params, rets, kinds = translate(self._schema, query)
            if cypher is None:
                return None
            res = self._view.execute(cypher, params)
            bindings = []
            while res.has_next():
                row = res.get_next()
                bindings.append({
                    name: (row[i] if kind == "node" else woql_eval._typed(row[i]))
                    for i, (name, kind) in enumerate(zip(rets, kinds))})
            return {"bindings": bindings}
        except Exception:
            if os.environ.get("FACTY_STORE_DEBUG"):
                import traceback
                traceback.print_exc()
            return None

    def _build_view(self):
        """The disposable session view: schema-driven node tables, bulk load."""
        import ladybug
        db = ladybug.Database(":memory:")
        conn = ladybug.Connection(db)
        fields = {c: sorted(f for f in fs
                            if f != "id" and _col_type(SCHEMA, c, f))
                  for c, fs in self._schema.classes.items()}
        for cls, fs in fields.items():
            cols = ", ".join(f"`{f}` {_col_type(SCHEMA, cls, f)}" for f in fs)
            conn.execute(f"CREATE NODE TABLE `{cls}`(`id` STRING, {cols}, "
                         f"PRIMARY KEY (`id`))")  # backticks: some fields are reserved words
        for cls, fs in fields.items():
            rows = []
            for d in self._all_docs():
                if d.get("@type") != cls:
                    continue
                rows.append(tuple([d.get("id", "")]
                                  + [d.get(f) for f in fs]))
            for i in range(0, len(rows), 100):
                chunk = rows[i:i + 100]
                stmt = "CREATE " + ", ".join(
                    f"(r{j}:`{cls}` {{`id`: $id{j}, "
                    + ", ".join(f"`{f}`: $v{j}{k}" for k, f in enumerate(fs))
                    + "})" for j in range(len(chunk)))
                params = {}
                for j, row in enumerate(chunk):
                    params[f"id{j}"] = row[0]
                    for k, f in enumerate(fs):
                        params[f"v{j}{k}"] = row[k + 1]
                conn.execute(stmt, params)
        return conn

    # ── version control ────────────────────────────────────────────────────
    def branch(self, name: str, origin: str = "main") -> dict:
        if self._branch_sha(name):
            raise StoreError("branch", 400, f"Branch {name} already exists")
        _git(self._dir(), "branch", name, origin)
        return {"branch": name, "origin": origin}

    def delete_branch(self, name: str) -> dict:
        if name == "main":
            raise StoreError("delete_branch", 400, "cannot delete main")
        _git(self._dir(), "branch", "-D", name)
        self._docs_cache.pop(name, None)
        return {"deleted": name}

    def commit_log(self) -> dict:
        sha = self._head_sha(self._ref_arg())
        if not sha:
            return []
        fmt = "%H%x00%aI%x00%an%x00%s"
        out = _git(self._dir(), "log", self._ref_arg(), f"--format={fmt}")
        log = []
        for line in out.strip().splitlines():
            if not line.strip():
                continue
            ident, ts, author, msg = line.split("\x00", 3)
            log.append({"identifier": ident, "timestamp": ts,
                        "author": author, "message": msg})
        return log

    def squash(self) -> dict:
        """Squash the current branch's tree into one commit on main."""
        if self._readonly():
            raise StoreError("squash", 400, "read-only ref")
        sha = self._branch_sha(self.ref)
        if not sha:
            return {"squashed": False}
        tree = _git(self._dir(), "rev-parse", f"{sha}^{{tree}}").strip()
        main = self._branch_sha("main")
        args = ["commit-tree", tree, "-m", f"squash {self.ref}"]
        if main:
            args += ["-p", main]
        new = _git(self._dir(), *args).strip()
        _git(self._dir(), "update-ref", "refs/heads/main", new)
        return {"squashed": self.ref, "main": new}

    # ── TerminusDB-specific VectorLink surface (unused by the CLI flows) ────
    def search(self, q: str, snippet: bool = True, doc_type: str | None = None):
        hits = []
        for d in self._all_docs():
            hay = json.dumps(d)
            if q.lower() in hay.lower() and (doc_type is None or d["@type"] == doc_type):
                hits.append({"@id": d["@id"], "snippet": hay[:160]})
        return hits

    def index_status(self) -> dict:
        return {"status": "n/a (git store)"}

    def embeddings_of_type(self, doc_type: str) -> list[dict]:
        return []


# ── view helpers ────────────────────────────────────────────────────────────

_XSD_COLS = {"xsd:string": "STRING", "xsd:decimal": "DOUBLE",
             "xsd:boolean": "BOOL", "xsd:integer": "INT64", "xsd:date": "STRING"}


def _field_spec(schema: list[dict], cls: str, field: str):
    for d in schema:
        if d.get("@type") == "Class" and d.get("@id") == cls:
            return d.get(field)
    return None


def _col_type(schema: list[dict], cls: str, field: str) -> str | None:
    spec = _field_spec(schema, cls, field)
    if isinstance(spec, str):
        return _XSD_COLS.get(spec, "STRING")
    if isinstance(spec, dict):
        t = spec.get("@type")
        if t == "Optional":
            return _XSD_COLS.get(spec.get("@class", ""), "STRING")
        if t == "Set":  # simple datatype sets → a LIST column
            inner = spec.get("@class", "")
            if inner.startswith("xsd:"):
                return f"{_XSD_COLS.get(inner, 'STRING')}[]"
    return None  # subdoc sets etc. — not in the view (reads come from git)
