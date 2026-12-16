# Facty adoption report

Repository: `.`

## What facty found

- source: `{.agents/**,cmd/**,internal/**,serve/**}`
- language: go
- tests: `**/*_test.go`
- what a test that can fail says: `t.Errorf`, `t.Fatalf`, `t.Fatal`, `.Error(`, `expect(`, `toBe(`, `toEqual(`, `toContain(`, `===`, `!==`
- runner: go test
- other trees it knows: `scripts/**`

## What this reading does not know

Nothing is missing from the document and nothing in it contradicts itself. That is soundness, not omniscience: habits and exemptions come from merge history, and this reading has not looked at any.

## What to do next

1. Read `.facty/ontology.json` and edit anything the reading got wrong. It is a reading until a person accepts it, and the file is where accepting it happens. `.facty/` is ignored by git, so the file has to be added by hand:

   ```
   git add -f .facty/ontology.json
   ```

2. Judge a changeset against it, before any pull request is opened:

   ```
   facty gate <case-dir> --ontology .facty/ontology.json
   ```

3. Merging stays off. Turning it on is a file, written by the person who decides:

   ```
   echo '{"enabled": true, "by": "<you>"}' > .facty/auto-merge.json
   ```

   No file means no licence. Turning it off again is deleting that file.
