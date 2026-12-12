# Facty adoption report

Repository: `.`

## What facty found

- source: `{.agents/**,crates/**}`
- language: rust
- tests: `crates/**/tests/**`

## How the gate did on this repo's merged pull requests

No calibration was run. Pass `--remote owner/repo` to measure the gate against the repository's merged history; that number is what makes enabling merging defensible.

## What to do next

1. Watch it without letting it merge:

   ```
   facty gate-pr <owner/repo> <number> --ontology ./.facty/ontology.json --cache ./.facty/claims --comment
   ```

2. Leave it in that mode long enough to see the comments on real work. The gate writes `decision.json` beside the evidence it read, so any verdict can be replayed with `facty explain`.

3. When you trust it, opt in:

   ```
   echo '{"enabled": true}' > ./.facty/auto-merge.json
   ```

4. To stop merging at any time, delete that file or set `enabled` to false. Nothing else needs to change.
