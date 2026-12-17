#!/usr/bin/env bash
# Provision the two throwaway checkouts the e2e suite drives.
#
#   tests/e2e/provision.sh [<dir>] [<open-dir>]
#
# The first is an ordinary checkout with a complete tree and ontology; the
# second has tests.framework and tests.assertion_tokens left out of its
# ontology, so the ontology interview has a slot to ask about. Both get their
# own SQLite database, an application key and one user the specs log in with.
#
# The servers are not started here: run them as the README says, so a person can
# read what they print.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIR="${1:-/tmp/facty-e2e}"
OPEN_DIR="${2:-/tmp/facty-e2e-open}"
BIN="${FACTY_BIN:-$PROJECT_DIR/bin/facty-serve}"
EMAIL="${E2E_EMAIL:-e2e@example.com}"
PASSWORD="${E2E_PASSWORD:-e2e-password-123}"

info() { printf '\033[34m==>\033[0m %s\n' "$*"; }

[ -x "$BIN" ] || { echo "no $BIN: go build -o bin/ ./cmd/..." >&2; exit 1; }

provision() {
  local target="$1" strip="$2"
  info "provisioning $target"
  rm -rf "$target"
  mkdir -p "$target/.facty"
  cp -R "$PROJECT_DIR/strategy" "$PROJECT_DIR/tests" "$PROJECT_DIR/packs" "$target/"
  cp -R "$PROJECT_DIR/.facty/ontologies" "$target/.facty/"
  cp "$PROJECT_DIR/.facty/ontology.json" "$target/.facty/ontology.json"
  if [ "$strip" = "strip" ]; then
    python3 - "$target/.facty/ontology.json" <<'PY'
import json, sys
path = sys.argv[1]
doc = json.load(open(path))
doc["tests"].pop("framework", None)
doc["tests"].pop("assertion_tokens", None)
json.dump(doc, open(path, "w"), indent=2)
PY
  fi
  ( cd "$target"
    APP_ENV=local FACTY_ROOT="$target" "$BIN" migrate >/dev/null
    APP_ENV=local FACTY_ROOT="$target" "$BIN" key:generate >/dev/null
    APP_ENV=local FACTY_ROOT="$target" "$BIN" db:seed ProjectIntentTree >/dev/null
    APP_ENV=local FACTY_ROOT="$target" "$BIN" make:halogen-user \
      --name "E2E tester" --email "$EMAIL" --password "$PASSWORD" >/dev/null
  )
}

provision "$DIR" keep
provision "$OPEN_DIR" strip

cat <<EOF

Both checkouts are ready. Start the two servers (in two shells), then run the suite:

  ( cd $DIR      && APP_ENV=local FACTY_ROOT=$DIR      FACTY_SERVE_ADDR=127.0.0.1:8091 $BIN )
  ( cd $OPEN_DIR && APP_ENV=local FACTY_ROOT=$OPEN_DIR FACTY_SERVE_ADDR=127.0.0.1:8092 $BIN )

  ( cd $SCRIPT_DIR && npm install && npx playwright test )

Log in with $EMAIL / $PASSWORD. Re-run this script before a second run: the
interview spec consumes the open slot it answers.
EOF
