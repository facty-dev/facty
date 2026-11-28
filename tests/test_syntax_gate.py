"""R9 syntax-delta tests (ADR-0016): the mechanical well-formedness rule.

Run: uv run pytest tests/test_syntax_gate.py
"""

from __future__ import annotations

from facty.syntax import file_deltas, orphans

# The artifact signature: an assertion's opener line was stripped, its
# closers left behind as added lines (the first-generation M1 mutation bug).
ORPHAN_DIFF = """diff --git a/test/unit/css.js b/test/unit/css.js
--- a/test/unit/css.js
+++ b/test/unit/css.js
@@ -10,6 +10,6 @@
+\tQUnit.test("css", function( assert ) {
+\t\t// (assertion removed by mutation)
+\t\t\tactual,
+\t\t\texpected
+\t\t);
+\t});
"""

# The rebase signature: an opener was deleted, its closer re-added.
REBASE_DIFF = """diff --git a/src/ajax.js b/src/ajax.js
--- a/src/ajax.js
+++ b/src/ajax.js
@@ -10,3 +10,3 @@
-\tif ( pending ) {
+\t}
 \treturn;
"""


def test_orphaned_closers_fire_r9_signature():
    o = orphans(ORPHAN_DIFF)
    assert len(o) == 1
    assert o[0].path == "test/unit/css.js"
    assert o[0].orphan is True


def test_rebase_orphan_fires_r9_signature():
    o = orphans(REBASE_DIFF)
    assert len(o) == 1
    assert o[0].added < 0 and o[0].orphan is True


def test_legit_opener_in_context_does_not_fire():
    # an added line may open a block whose closer is context: legal.
    legit = """diff --git a/src/ajax.js b/src/ajax.js
--- a/src/ajax.js
+++ b/src/ajax.js
@@ -10,3 +10,4 @@
 \tif ( something ) {
+\t\tjQuery.fx.step( prop, tween );
 \t}
 """
    assert orphans(legit) == []


def test_closer_swap_does_not_fire():
    # deleting an opener and adding one elsewhere: added == deleted, legal.
    swap = """diff --git a/src/css.js b/src/css.js
--- a/src/css.js
+++ b/src/css.js
@@ -1,3 +1,3 @@
-foo(function() {
+bar(function() {
 \treturn;
 """
    assert orphans(swap) == []


def test_non_code_files_ignored():
    docs = """diff --git a/README.md b/README.md
--- a/README.md
+++ b/README.md
@@ -1 +1 @@
-{ old
+new ( with unbalanced
"""
    assert file_deltas(docs) == []


def test_python_deltas():
    py = """diff --git a/app/views.py b/app/views.py
--- a/app/views.py
+++ b/app/views.py
@@ -1,3 +1,2 @@
 def view(request):
-    if request.user.is_active:
-        return render(request, "ok.html")
+    return render(request, "ok.html")
"""
    deltas = file_deltas(py)
    assert len(deltas) == 1
    assert deltas[0].orphan is False


# ── gate coverage mechanics (v19 port) ─────────────────────────────────────

class _FakeTests:
    assertion_tokens = ("assert", "equal(", "expect(")

    def touches(self, paths):
        return any(p.startswith("test/") for p in paths)


class _FakeOnto:
    tests = _FakeTests()


HOLLOW_DIFF = """diff --git a/test/unit/css.js b/test/unit/css.js
--- a/test/unit/css.js
+++ b/test/unit/css.js
@@ -10,4 +10,4 @@
 QUnit.test("css", function( assert ) {
-\tassert.equal( 1, 1 );
+\t// (assertion removed)
\t\tassert.expect( 1 );
"""


def test_r1_counts_comment_only_additions():
    from facty.cli import _hollow_test
    check = _hollow_test(HOLLOW_DIFF, _FakeOnto())
    assert check["assertion_calls"] == 0
    assert check["added_test_lines"] == 0      # the old signal: nothing substantive
    assert check["added_test_any"] == 1        # the fixed signal: the comment counts
    assert check["test_scaffolding"] == 1


def test_behavioral_filter_excludes_whitespace_and_comments():
    from facty.cli import _behavioral_src_files
    diff = """diff --git a/src/a.js b/src/a.js
--- a/src/a.js
+++ b/src/a.js
@@ -1,2 +1,3 @@
 x
+
diff --git a/src/b.js b/src/b.js
--- a/src/b.js
+++ b/src/b.js
@@ -1,2 +1,2 @@
 x
+\t// a comment
diff --git a/src/c.js b/src/c.js
--- a/src/c.js
+++ b/src/c.js
@@ -1,2 +1,3 @@
 y
+\ttimeout: 30000,
"""
    files = ["src/a.js", "src/b.js", "src/c.js"]
    # a.js: blank line only; b.js: comment only; c.js: a code change
    assert _behavioral_src_files(diff, files) == ["src/c.js"]


def test_file_hunks_per_file_budget():
    from facty.cli import _file_hunks
    tail_file = "src/wrapper.js"
    diff = ("diff --git a/src/one.js b/src/one.js\n" + "x" * 100 + "\n"
            f"diff --git a/{tail_file} b/{tail_file}\n" + "y" * 100 + "\n")
    out = _file_hunks(diff, ["src/one.js", tail_file], per_file=50, total=50)
    assert "src/one.js" in out
    assert "wrapper.js" in out and "truncated" in out
