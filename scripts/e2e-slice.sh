#!/usr/bin/env bash
# e2e-slice.sh — a slice, end to end, with no network and no model.
#
# Purpose : prove the lifecycle the product claims. A slice is stated, its spec
#           is derived from the tree and a repository's ontology, a harness
#           works it until the repository's own tests pass, the branch is
#           committed, and the gate judges the diff that came out. The same
#           script then shows the gate refusing a hollow test that another
#           harness produced — the check that makes the first result mean
#           something.
# Usage   : scripts/e2e-slice.sh [--binary PATH]
# Env     : none required. Everything happens in a temporary checkout.
set -euo pipefail

# The loop senses when it has a key, and this script promises no network. Pin the
# setting rather than trusting the machine running it: a developer with a key in
# ~/.vibe/.env would otherwise turn the proof into a live call.
export FACTY_SENSE=cache

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

BLUE='\033[0;34m'; GREEN='\033[0;32m'; YELLOW='\033[0;33m'; RED='\033[0;31m'; NC='\033[0m'
info() { echo -e "${BLUE}==>${NC} $*"; }
ok()   { echo -e "${GREEN}ok${NC}  $*"; }
warn() { echo -e "${YELLOW}warn${NC} $*"; }
err()  { echo -e "${RED}err${NC} $*" >&2; }

BIN="$PROJECT_DIR/target/release/facty"
while [ $# -gt 0 ]; do
    case "$1" in
        --binary) BIN="$2"; shift 2 ;;
        -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) err "unknown argument: $1"; exit 1 ;;
    esac
done

if [ ! -x "$BIN" ]; then
    if [ -x "$PROJECT_DIR/target/debug/facty" ]; then
        BIN="$PROJECT_DIR/target/debug/facty"
        warn "no release build; using $BIN"
    else
        err "no binary at $BIN — run: go build -o bin/facty ./cmd/facty"
        exit 1
    fi
fi
info "binary: $BIN"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/facty-slice-XXXXXX")"
cleanup() { [ -n "${KEEP:-}" ] || rm -rf "$WORK"; }
trap cleanup EXIT
info "workdir: $WORK"

# The target repository is a real, tiny Rust crate: the loop runs a real test
# command, because a stand-in would prove nothing about the loop.
TARGET="$WORK/target"
mkdir -p "$TARGET/src" "$TARGET/tests"
cat > "$TARGET/Cargo.toml" <<'TOML'
[package]
name = "slice"
version = "0.1.0"
edition = "2021"
TOML
cat > "$TARGET/src/lib.rs" <<'RS'
pub fn greet() -> String {
    "hello".to_string()
}
RS
# A real crate ignores its build output. Without this the loop commits the
# whole of `target/` and the diff stops being about the change.
printf '/target\n' > "$TARGET/.gitignore"
git -C "$TARGET" init -q
GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com \
GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.com \
    git -C "$TARGET" add -A
GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com \
GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.com \
    git -C "$TARGET" commit -qm "the crate as it starts"
BASE="$(git -C "$TARGET" rev-parse --abbrev-ref HEAD)"

# A bare repository is what a remote is, so the push step is tested for real
# rather than mocked away.
REMOTE="$WORK/remote.git"
git init -q --bare --initial-branch="$BASE" "$REMOTE"
git -C "$TARGET" remote add origin "$REMOTE"

mkdir -p "$TARGET/.facty"
cat > "$TARGET/.facty/ontology.json" <<'JSON'
{
  "repo": "slice",
  "source": { "path_pattern": "src/**", "language": "rust" },
  "tests": {
    "path_pattern": "tests/**",
    "framework": "cargo test --offline --quiet",
    "assertion_tokens": ["assert!", "assert_eq!", "assert_ne!", "#[test]"]
  },
  "config": { "path_patterns": ["*.toml", "*.md"] },
  "other": []
}
JSON

# ── 1. the intent: an outcome, a problem, a bet, a slice ────────────────────
info "stating the tree"
"$BIN" strategy --repo-dir "$TARGET" goal-create \
    "a person is greeted by name" >/dev/null
"$BIN" strategy --repo-dir "$TARGET" opportunity-create \
    "the greeting is the same for everybody" >/dev/null
"$BIN" strategy --repo-dir "$TARGET" solution-create OPP-1 \
    "take the name as an argument" --bet "a caller can pass who it is" >/dev/null
"$BIN" strategy --repo-dir "$TARGET" experiment-create SOL-1 \
    "greeting a named person says their name" \
    --threshold "at least 1" \
    --measure "callers that get their own name back" \
    --source "json:report.json#/named" \
    --journey "a person calls greet and reads their own name" >/dev/null
ok "tree stated"

# ── 2. the spec, derived from the slice and the ontology ────────────────────
info "deriving the spec"
SPEC="$("$BIN" strategy --repo-dir "$TARGET" spec EXP-1 | head -1)"
[ -f "$TARGET/$SPEC" ] || { err "no spec at $TARGET/$SPEC"; exit 1; }
grep -q "cargo test" "$TARGET/$SPEC" \
    || { err "the spec does not carry the repository's test runner"; exit 1; }
ok "spec at $SPEC"

# ── 3. the loop: a harness works it until the crate's own tests pass ────────
HARNESS="$WORK/harness.sh"
cat > "$HARNESS" <<'SH'
#!/usr/bin/env bash
# Stands in for a model: reads the brief, writes the change and its test.
cat > /dev/null
# Git does not track an empty directory, so a fresh worktree has no tests/.
mkdir -p tests
cat > src/lib.rs <<'RS'
pub fn greet(name: &str) -> String {
    format!("hello, {name}")
}
RS
cat > tests/greet.rs <<'RS'
#[test]
fn a_named_person_is_greeted_by_name() {
    assert_eq!(slice::greet("ada"), "hello, ada");
}
RS
SH
chmod +x "$HARNESS"

info "working the slice"
OUT="$("$BIN" run EXP-1 --repo-dir "$TARGET" \
    --ontology "$TARGET/.facty/ontology.json" \
    --proposer "$HARNESS" \
    --test "cargo test --offline --quiet" \
    --push --remote origin \
    --max-attempts 3)"
printf '%s\n' "$OUT" | sed 's/^/    /'
# Read through a file: `grep -q` closes the pipe early, which SIGPIPEs the
# writer and fails the pipeline under `pipefail`.
printf '%s\n' "$OUT" > "$WORK/run.out"
grep -q ": the tests pass after" "$WORK/run.out" || { err "the loop did not pass"; exit 1; }
git -C "$TARGET" log --oneline "facty/EXP-1" > "$WORK/branch.log"
grep -q "feat(EXP-1)" "$WORK/branch.log" || { err "no commit on the branch"; exit 1; }
ok "committed on facty/EXP-1"

info "checking the push"
git -C "$REMOTE" log --oneline "facty/EXP-1" > "$WORK/remote.log" 2>/dev/null \
    || { err "the branch did not reach the remote"; exit 1; }
grep -q "feat(EXP-1)" "$WORK/remote.log" || { err "the remote branch is not the run's"; exit 1; }
ok "facty/EXP-1 reached the remote"

# ── 4. the gate judges the diff the loop produced ───────────────────────────
judge() {
    local branch="$1" case_dir="$2"
    mkdir -p "$case_dir/evidence"
    git -C "$TARGET" diff "$BASE..$branch" > "$case_dir/evidence/diff.patch"
    printf 'The slice is worked as stated.\n' > "$case_dir/evidence/body.md"
    "$BIN" gate "$case_dir" --ontology "$TARGET/.facty/ontology.json" --mechanical-only
}

# Read a decision out of the gate's JSON without believing the grep: a check
# appears in the list whether or not it fired, so the verdict is the answer.
verdict() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["verdict"])' "$1"; }
fired()   { python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(",".join(c["rule"] for c in d["checks"] if c["fired"]))' "$1"; }

info "gating what the loop produced"
CASE="$WORK/case-good"
judge "facty/EXP-1" "$CASE" > "$WORK/good.json"
VERDICT="$(verdict "$WORK/good.json")"
FIRED="$(fired "$WORK/good.json")"
[ "$VERDICT" = "unproven" ] \
    || { err "a clean change should be unproven at the mechanical layer, got: $VERDICT"; exit 1; }
[ -z "$FIRED" ] || { err "a clean change fired a rule: $FIRED"; exit 1; }
ok "clean change: $VERDICT, no rule fired"

# ── 5. the same loop, producing a test that asserts nothing ─────────────────
info "stating a second slice"
"$BIN" strategy --repo-dir "$TARGET" experiment-create SOL-1 \
    "greeting works for every name" \
    --threshold "at least 1" \
    --measure "names that round-trip" \
    --source "json:report.json#/names" \
    --journey "a person calls greet with a different name" >/dev/null

HOLLOW="$WORK/harness-hollow.sh"
cat > "$HOLLOW" <<'SH'
#!/usr/bin/env bash
cat > /dev/null
mkdir -p tests
cat > tests/greet_more.rs <<'RS'
#[test]
fn greeting_is_fine() {
    // Nothing asserted: this is the defect the gate exists to catch.
}
RS
SH
chmod +x "$HOLLOW"

info "a harness whose tests pass over a change the gate refuses"
HOLLOW_OUT="$WORK/hollow.out"
"$BIN" run EXP-2 --repo-dir "$TARGET" \
    --ontology "$TARGET/.facty/ontology.json" \
    --proposer "$HOLLOW" \
    --test "cargo test --offline --quiet" \
    --max-attempts 1 > "$HOLLOW_OUT" 2>&1 || true
grep -q "the gate does not call this ready" "$HOLLOW_OUT" \
    || { err "the run did not notice the gate's refusal"; cat "$HOLLOW_OUT"; exit 1; }
grep -q "hollow-test" "$HOLLOW_OUT" \
    || { err "the run did not say which rule fired"; cat "$HOLLOW_OUT"; exit 1; }
# The refusal sentence itself says "the tests pass, but…", so the check is for
# the loop's own success line, not for the phrase.
grep -q ": the tests pass after" "$HOLLOW_OUT" \
    && { err "the run called a refused change ready"; exit 1; }
ok "tests passed, the gate refused, and the loop kept the work uncommitted"

# The gate is run again over the same work, staged, so the script also shows
# the verdict as a document rather than as a line in the loop's output.
CASE_BAD="$WORK/case-hollow"
mkdir -p "$CASE_BAD/evidence"
git -C "$TARGET/.facty/worktrees/run-EXP-2" add -A
git -C "$TARGET/.facty/worktrees/run-EXP-2" diff --cached "$BASE" \
    > "$CASE_BAD/evidence/diff.patch"
printf 'The slice is worked as stated.\n' > "$CASE_BAD/evidence/body.md"
"$BIN" gate "$CASE_BAD" --ontology "$TARGET/.facty/ontology.json" --mechanical-only \
    > "$WORK/hollow.json"
BAD_VERDICT="$(verdict "$WORK/hollow.json")"
BAD_FIRED="$(fired "$WORK/hollow.json")"
[ "$BAD_VERDICT" = "blocked" ] \
    || { err "a hollow test should block, got: $BAD_VERDICT"; exit 1; }
case "$BAD_FIRED" in
    *hollow-test*) ;;
    *) err "the gate blocked without naming the hollow test: $BAD_FIRED"; exit 1 ;;
esac
ok "the gate's document says $BAD_VERDICT, naming $BAD_FIRED"

echo
ok "E2E SLICE PASS — stated, specified, worked, committed, judged, and refused when hollow"
