# Quickstart — run facty on your repository

Facty reviews pull requests. It reads the description and the diff, decides
`ready`, `blocked` or `unproven` with a rule engine, and shows what it checked.
The model only reads evidence; the rules decide.

## What you need

- Rust 1.85 or newer (edition 2024): install with
  `cargo install --git https://github.com/facty-dev/facty facty-cli --locked`.
  A prebuilt Linux x86_64 binary is on the releases page for machines without a
  toolchain. macOS and Windows use the `cargo install` command.
- A GitHub token with `repo` scope if you want comments, labels or merging.
  `gh auth token` prints one; set it as `GITHUB_TOKEN`. Reading a public
  repository's pull requests works without a token but is rate limited to 60
  requests an hour, which is about 15 pull requests of calibration.
- On Windows, use WSL. The released binaries are Linux and macOS only.

No database, no server, no Python.

## 1. Install it

```bash
cargo install --git https://github.com/facty-dev/facty facty-cli --locked
```

One binary. No database, no server, no Python. From a clone of this repository,
`cargo build --release --manifest-path rust/Cargo.toml` produces the same binary
at `rust/target/release/facty`.

## 2. Adopt your repository

Point it at a checkout:

```bash
cd /path/to/your/repo
facty adopt . --remote your-org/your-repo
```

`--remote` measures the gate against your own merged pull requests: every one
of those shipped, so any `blocked` verdict on them is a false rejection. The
command writes three files:

- `.facty/ontology.json` — what facty found: where the source, tests and side
  trees live.
- `.facty/calibration.json` — the sample and the verdicts, machine-readable.
- `.facty/adopt-report.md` — the same in prose, with the next commands.

Leave `--remote` off when you have no network or no token. Adopt still induces
the ontology and writes the report; it just cannot calibrate.

Reading structured claims is the only thing that costs model calls, and those
are cached on disk. A replay costs nothing.

## 3. Watch it without letting it merge

```bash
facty gate-pr your-org/your-repo 123 \
  --ontology .facty/ontology.json \
  --cache .facty/claims \
  --comment
```

This fetches the pull request, gates it, prints the checklist, and posts the
same thing as a comment. `--live` fetches missing claims from the model; leave
it off in CI and let a nightly run warm the cache instead.

The token is what lets facty post the comment, set the `facty:<verdict>` label,
and merge. `gate-pr` checks it before writing: with no token you get a clear
"no token" error rather than a silent failure.

Exit codes: `0` ready, `2` blocked or unproven, `1` something went wrong. CI
treats a non-zero exit as a failed check, which is what you want while you are
still watching.

## 4. Enable merging

After enough comments that you trust the verdicts:

```bash
echo '{"enabled": true}' > .facty/auto-merge.json
```

Merging needs two independent things to agree: this file says yes, and the
verdict is `ready`. `blocked` and `unproven` always go to a person.

## Run it as a bot

Two ways, depending on the name you want on the comment.

**The Actions bot (nothing to create).** Add
[review-gate.yml](../.github/workflows/review-gate.yml) to your repository, set
the `MISTRAL_API_KEY` secret, and commit the ontology `adopt` wrote
(`.facty/ontology.json`). Every pull request gets a comment from
`github-actions[bot]`.

**A named bot (`facty[bot]`).** Create a GitHub App once, install it, and the
same workflow comments under its name:

1. GitHub → Settings → Developer settings → GitHub Apps → New GitHub App.
   Turn the webhook off.
2. Repository permissions: **Contents: read**, **Pull requests: write**,
   **Metadata: read**. Nothing else is needed.
3. Install the app on the repository.
4. Generate a private key, then set two secrets:
   `FACTY_APP_ID` and `FACTY_APP_PRIVATE_KEY`.
5. Leave them unset and the workflow falls back to the Actions token, so the
   same file works either way.

Two things that bite:

- `.facty/ontology.json` must be committed. A repository that ignores all of
  `.facty/` will fail every run with "no such file".
- A **fork** will not run a workflow added after forking until the fork owner
  opens the Actions tab and accepts the banner. Comments on a fork therefore
  need that one click (or a workflow that already existed there).

## 5. Stop merging

```bash
rm .facty/auto-merge.json
```

The next `gate-pr --merge` refuses. Setting `enabled` to false does the same,
and so does leaving invalid JSON — the switch fails closed.

## Run it on a schedule

The gate does not need a person at the keyboard. Add
[nightly.yml](../.github/workflows/nightly.yml) and every open pull request
gets a fresh verdict at 03:17 local-nothing — the cron slot is yours to pick —
started by GitHub and recorded against the bot, not against a person.

That matters for two reasons: a pull request opened while the gate was down
still gets reviewed, and every action on the repository is attributed to the
automation. Keep `workflow_dispatch` for debugging; the schedule is the path
that runs unattended.

## What a verdict looks like

```
Blocked: A code file sits outside every tree the repository has.

### What the review checked

- [x] **Changeset parses** — every added bracket and quote closes; all 3 file(s) parse
- [x] **Genuine code changes (not just config)** — 3 file(s), not config-only
- [ ] **Every changed file belongs to a known tree** — src/ajax.js
```

`--workdir` keeps the evidence and the decision it produced:

```bash
facty gate-pr your-org/your-repo 123 \
  --ontology .facty/ontology.json --cache .facty/claims \
  --workdir .facty/decisions/123
facty explain .facty/decisions/123/decision.json
```

## Signing packs

Bundles are signed with Ed25519. Keys live outside the repository, in
`~/.facty/keys` (or `$FACTY_KEYS_DIR`):

```bash
facty keys init --name laptop
facty bundle sign bundles/my-pack
facty bundle verify bundles/my-pack
```

The private key is written mode 0600 and never leaves that directory.

## What it will not do

- It will not merge without `.facty/auto-merge.json`.
- It will not call a model at merge time. A claim that is not pinned makes the
  verdict `unproven`, which goes to a person.
- It will not decide anything by reading its own prose. The verdict comes from
  rules over the diff, the description and the pinned claims.
