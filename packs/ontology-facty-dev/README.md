# ontology-facty-dev

This repository, as a target: where its source, tests and config live, and what a
well-formed change to it looks like. It is the ontology `facty adopt` induced,
packaged and signed so that a contributor loads the same conventions the gate
judges with.

A bundle is a pack, a case pack and a demo in one form (ADR-0006). This one has a
single role: a **starting pack for a checkout**. It carries no evidence and no
facts fixture, so it is not a replay case — `facty selftest` skips it because it
is not in the acceptance table.

## Load it

```bash
./facty bundle verify bundles/ontology-facty-dev     # signature, hashes, fingerprint
./facty bundle seed  bundles/ontology-facty-dev --to .facty/ontology.json
```

Seeding re-verifies the bundle first and refuses an unsigned one, so a checkout
cannot end up judging with an ontology nobody signed.

## Regenerate it

The ontology changes when the repository's shape does:

```bash
./facty ontology induce --repo . --out .facty/ontology.json
# repackage the same way it was built, then sign again
./facty bundle sign bundles/ontology-facty-dev
```

The manifest records a content hash per file, so a repackage that is not re-signed
fails `bundle verify` rather than passing quietly.
