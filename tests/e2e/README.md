# Dashboard end-to-end tests (Playwright)

The happy paths of the dashboard, driven through a real browser. Two servers
are expected, both seeded throwaway checkouts — the suite creates records and
answers interview questions, so it must never point at a checkout you care
about.

| Server | Port | What it is |
|---|---|---|
| `E2E_BASE` | 8091 | ordinary checkout: tree and ontology complete |
| `E2E_BASE_OPEN` | 8092 | ontology with `tests.framework` and `tests.assertion_tokens` left out, so the interview has a slot to answer |

## Running it

```bash
go build -o bin/ ./cmd/...
tests/e2e/provision.sh                 # two checkouts, two databases, one user

# in two shells
APP_ENV=local FACTY_ROOT=/tmp/facty-e2e      FACTY_SERVE_ADDR=127.0.0.1:8091 ./bin/facty-serve
APP_ENV=local FACTY_ROOT=/tmp/facty-e2e-open FACTY_SERVE_ADDR=127.0.0.1:8092 ./bin/facty-serve

cd tests/e2e && npm install && npx playwright test
```

Re-run `provision.sh` before a second run: the interview spec answers the slot
it is asked and writes the document.

`E2E_EMAIL` / `E2E_PASSWORD` (default `e2e@example.com` / `e2e-password-123`)
are the panel account `provision.sh` makes.

## What is covered

| Spec | Happy paths |
|---|---|
| `specs/screens.spec.ts` | the review queue and one review card; the inbox; the ontology; the policy; the packs; the tree interview on a stated tree; every door in the rail answers 200 |
| `specs/admin.spec.ts` | anonymous visit → login → the panel; a resource list; create an opportunity through the form; restate a node and the row keeps its id; attach evidence to a node; add a bet to a problem and a slice to the bet |
| `specs/interview.spec.ts` | an open slot is asked, answered, the next question follows, and the document reads the answers back |

## Why two servers

The interview's happy path needs a slot that is *open*: answering is the thing
being tested. The ordinary fixture has every slot answered, so it checks the
other side of that screen — the sentence that says so. `provision.sh` strips two
fields from the second checkout's ontology to make the question.
