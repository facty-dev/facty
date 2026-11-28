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
