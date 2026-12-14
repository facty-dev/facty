# The Go spike

Throwaway probes for [the comparison](../docs/research/go-spike-2026-12-14.md).
Four packages, 623 lines including tests, no third-party dependencies. Nothing
here is a port and nothing here is meant to grow into one.

Each package tests one claim from
[the Rust factory evaluation](../docs/research/rust-factory-evaluation-2026.md):

| Package | Claim under test | What happened |
|---|---|---|
| `bundle/` | signatures written by facty-rust verify in Go | 9 of 9 bundles verified with `crypto/ed25519` alone |
| `artifact/` | "a field that is absent is a field nobody stated" survives Go zero values | only with pointer fields; the shape people write first collapses both cases |
| `engine/` | a verdict is byte-identical across runs | not when it is rendered from a map: 6 distinct outputs in 200 runs |
| `engine/` | a missing condition branch is caught at compile time | no, at run time; a source-scanning test recovers most of it |
| `mcp/` | a tool server costs a dependency | no; `initialize` and `tools/list` in about 70 lines |

Run it:

```sh
cd go && go test ./... -v
```

The measurements are the `t.Logf` lines. `go/` sits outside the Cargo workspace
and outside the ontology's source tree, so no `cargo` command reads it.
