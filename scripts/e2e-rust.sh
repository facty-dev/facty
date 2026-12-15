#!/usr/bin/env bash
# e2e-rust.sh — the Rust factory end to end, no network required.
#
# Purpose : prove the launch path works on a machine with no forge access:
#           adopt a checkout, gate a real diff, replay the decision, sign a
#           bundle, and confirm auto-merge stays off until a human turns it on.
# Usage   : scripts/e2e-rust.sh [--binary PATH]
# Env     : FACTY_KEYS_DIR (default: a temp dir), keeps real keys untouched.
set -euo pipefail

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
        -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) err "unknown argument: $1"; exit 1 ;;
    esac
done

if [ ! -x "$BIN" ]; then
    if [ -x "$PROJECT_DIR/target/debug/facty" ]; then
        BIN="$PROJECT_DIR/target/debug/facty"
        warn "no release build; using $BIN"
    else
        err "no binary at $BIN — run: cargo build --release"
        exit 1
    fi
fi
info "binary: $BIN"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/facty-e2e-XXXXXX")"
export FACTY_KEYS_DIR="$WORK/keys"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT
info "workdir: $WORK"

# ── 1. a small repository to adopt ─────────────────────────────────────────
REPO="$WORK/repo"
mkdir -p "$REPO/src" "$REPO/tests"
printf 'def add(a, b):\n    return a + b\n' > "$REPO/src/app.py"
printf 'from src.app import add\n\n\ndef test_add():\n    assert add(1, 2) == 3\n' > "$REPO/tests/test_app.py"
printf '# demo\n' > "$REPO/README.md"

info "adopt"
"$BIN" adopt "$REPO" > "$WORK/adopt.out"
grep -q "ontology induced" "$WORK/adopt.out" || { err "adopt did not report an ontology"; cat "$WORK/adopt.out"; exit 1; }
test -f "$REPO/.facty/ontology.json" || { err "no ontology written"; exit 1; }
test -f "$REPO/.facty/adopt-report.md" || { err "no report written"; exit 1; }
test ! -f "$REPO/.facty/auto-merge.json" || { err "adopt enabled merging by itself"; exit 1; }
ok "adopt wrote ontology + report, and did not opt the repo in"

# ── 2. gate a diff, keyless, from the committed corpus ─────────────────────
CASE="$PROJECT_DIR/tests/gate-corpus/03-unparseable-diff"
info "gate a broken changeset"
set +e
OUT="$("$BIN" gate "$CASE" --ontology "$PROJECT_DIR/.facty/ontologies/facty-dev-facty.corpus.json" --mechanical-only)"
CODE=$?
set -e
[ "$CODE" -eq 0 ] || { err "gate exited $CODE"; exit 1; }
echo "$OUT" | grep -q '"verdict": "blocked"' || { err "expected blocked"; echo "$OUT"; exit 1; }
ok "the mechanical rule blocked it without a model call"

# ── 3. a cache miss abstains rather than guessing ──────────────────────────
CASE="$PROJECT_DIR/tests/gate-corpus/04-claim-vs-diff"
mkdir -p "$WORK/empty-cache"
info "gate with nothing pinned"
OUT="$("$BIN" gate "$CASE" --ontology "$PROJECT_DIR/.facty/ontologies/facty-dev-facty.corpus.json" --cache "$WORK/empty-cache")"
echo "$OUT" | grep -q '"verdict": "unproven"' || { err "expected unproven"; echo "$OUT"; exit 1; }
echo "$OUT" > "$WORK/decision.json"
ok "unpinned claims abstain"

# ── 4. explain the decision ────────────────────────────────────────────────
info "explain"
# The document, not a summary: a person reads the verdict, the reasoning and the trace
# in one pass, and the sections are numbered so one can be cited by number.
"$BIN" explain "$WORK/decision.json" > "$WORK/explain.out" || { err "explain failed"; exit 1; }
grep -q "^1 Summary" "$WORK/explain.out" || { err "explain printed no summary"; cat "$WORK/explain.out"; exit 1; }
grep -q "^10 The trace" "$WORK/explain.out" || { err "explain printed no trace"; cat "$WORK/explain.out"; exit 1; }
ok "the decision reads back"

# ── 5. sign a bundle and verify it ─────────────────────────────────────────
BUNDLE="$WORK/bundle"
cp -R "$PROJECT_DIR/bundles/insurance-claim-fraud" "$BUNDLE"
info "keys + signing"
"$BIN" keys init --name e2e > "$WORK/key.out"
grep -q "new key" "$WORK/key.out" || { err "keys init failed"; cat "$WORK/key.out"; exit 1; }
"$BIN" bundle sign "$BUNDLE" > /dev/null
"$BIN" bundle verify "$BUNDLE" | grep -q "signature valid" || { err "bundle did not verify"; exit 1; }
ok "signed with a fresh key and verified"

# ── 6. the acceptance gate ─────────────────────────────────────────────────
info "selftest"
"$BIN" selftest | tail -1
ok "every signed bundle replays"

echo
echo -e "${GREEN}e2e-rust: PASS${NC} — adopt, gate, abstain, explain, sign, verify, selftest"
