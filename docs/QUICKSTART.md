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
`cargo build --release` produces the same binary
at `target/release/facty`.

## 1a. In this repository, the ontology is a signed pack

Facty dogfoods itself: the ontology this repository is judged by is committed as
a signed bundle rather than as a loose JSON file. After a fresh clone, load it —
seeding verifies the signature first, so a checkout cannot end up judging with an
ontology nobody signed:

```bash
./facty bundle verify bundles/ontology-facty-dev
./facty bundle seed   bundles/ontology-facty-dev --to .facty/ontology.json
```

Regenerating it is the same three steps whenever the repository's shape changes:
`./facty ontology induce --repo . --out .facty/ontology.json`, rebuild
`bundle.json`, then `./facty bundle sign bundles/ontology-facty-dev`. The README in
that directory carries the detail.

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
  trees live, as a **proposed layer**.
- `.facty/calibration.json` — the sample and the verdicts, machine-readable.
- `.facty/adopt-report.md` — the same in prose, with the next commands.

Merging stays off. Turning it on is a policy artifact rather than a flag, because a merge
is the one action that cannot be taken back:

```bash
echo '{"enabled": true, "by": "your-name"}' > .facty/auto-merge.json
```

No file means no licence — a repository that never opted in is never merged, which is the
opposite of what the old on/off switch did.

Leave `--remote` off when you have no network or no token. Adopt still induces
the ontology and writes the report; it just cannot calibrate.

### Ratify what it read

The layer arrives `proposed`, and a proposed layer is reported and never used:
a reading is not a convention. Until you accept it, the gate cannot tell your
`src/` from a stray directory, and a change reads as a file outside every tree.

```bash
facty ontology ratify --ontology .facty/ontology.json \
  --layer <name from the file> --by your-name
```

That is a one-line edit to a committed file, which is the point: the acceptance
is in git, it names who did it, and `git log` on `.facty/ontology.json` is the
history of what this repository has agreed to. `facty adopt --ratify your-name`
does both steps when you are the person adopting.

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

## 4. Merging is on by default

A repository that adopts the gate gets the gate's verdict: `ready` merges,
`blocked` and `unproven` go to a person. Opt out with:

```bash
echo '{"enabled": false}' > .facty/auto-merge.json
```

Two things still stop a merge regardless of the verdict. The repository's own
checks must be green — a failing or still-running CI means no merge, because
facty is a layer on top of what the repository already enforces, not a
replacement for it. And the gate's own check must be excluded from that test,
since it is running while it decides:

```bash
facty gate-pr … --merge --ignore-check "Review the pull request"
```

Use `--ignore-ci` only where facty is the only check there is.

## 5. Stop merging

```bash
echo '{"enabled": false}' > .facty/auto-merge.json
```

The next `gate-pr --merge` refuses. Note that deleting the file does the
opposite: merging is on by default. Invalid JSON also disables it, because a
switch that cannot be read is not a switch.

## Run it on a schedule

The gate does not need a person at the keyboard. Copy the review workflow and
change its trigger from `pull_request` to a `schedule` cron slot: GitHub starts
the run, records it against the bot, and a pull request whose event was missed
still gets a verdict. Keep `workflow_dispatch` for debugging.

That is the shape of an unattended factory: the automation is the actor, and
nobody has to be present for a review to happen.

## What a verdict looks like

```
Blocked: A code file sits outside every tree the repository has.

### What the review checked

- [x] **Changeset parses** — every added bracket and quote closes; all 3 file(s) parse
- [x] **Genuine code changes (not just config)** — 3 file(s), not config-only
- [ ] **Every changed file belongs to a known tree** — src/ajax.js

### Why

- **A code file sits outside every tree the repository has** — Move it under a
  known tree, or say in the description what it is.

<details><summary>Full reasoning trace</summary>

- R5 fires (unexplained file): 1 source(s): src/ajax.js

</details>

<sub>Every verdict is a document: the decision is the run artifact, the ontology
it was judged against is committed at `.facty/ontology.json`, and
`facty explain decision.json` replays it without a model.</sub>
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

- It will not merge a pull request that is not `ready`, or one whose repository
  has a failing or still-running check.
- It will not call a model at merge time. A claim that is not pinned makes the
  verdict `unproven`, which goes to a person.
- It will not decide anything by reading its own prose. The verdict comes from
  rules over the diff, the description and the pinned claims.
