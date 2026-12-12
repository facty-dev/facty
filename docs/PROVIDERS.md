# Custom providers — what the code does, and the design that follows

**Status:** contemplated, redesigned for the Rust tree (2026-12-12) · **Inputs:**
PO direction (2026-10-17) · [ADR-0004](adr/0004-cli-primary-interface.md) ·
[ADR-0026](adr/0026-facty-coordinates-the-model-is-a-client.md)

**ELI5:** you should be able to point Facty at your own provider — your endpoint,
your key, a model running on your own machine — and have sensing, proposing and
the code loop use it. This page says what exists, what a provider has to be, and
what is deliberately not built.

The earlier version of this page described `engine/sensing.py`, `engine/auth.py`,
an `.mjs` OAuth driver and a terminal workbench with a key binding for a provider
picker. All of that went with the Python tree (`b4a62dc`). The intent survives;
the file names do not.

## What exists today

One endpoint, one cache, one knob.

| Piece | Where | Behaviour |
|---|---|---|
| HTTP client | `crates/facty-gate/src/sense.rs` | `POST https://api.mistral.ai/v1/chat/completions`, `temperature 0`, `reasoning_effort: max`, token budget climbing 8k → 16k → 32k → 64k over two rounds |
| Model | `FACTY_MODEL` | Default `deepseek-v4-1-flash-1017`; the id goes in the request body, so any model that endpoint serves works |
| Cache key | `sha256("<backend>|text|<prompt>")` | `FACTY_SENSE_BACKEND` (default `pydantic`, a name that only namespaces existing keys) and the prompt. **The model id is not in the key** |
| Live or replay | `FACTY_SENSE=live` | A miss without it is `unproven`, never a guess |
| JSON mode | `SenseCache::json()` | `response_format: {"type": "json_object"}` on the `propose` path only. The harness has no equivalent (`vibe --help` constrains nothing), which is why this call is ours |
| Harness | `scripts/vibe-harness.sh` | `VIBE_ACTIVE_MODEL`, set from `active_model` in `.vibe/config.toml` |

So "switch provider" today means: edit Rust, add the host to the egress
allow-list, set a key. What the client already gives you that the harness does
not is a **typed reply**: JSON mode on the proposing path, a key validator, and a
pinned answer that replays. That is a code change, which contradicts the policy in
AGENTS.md rule 11 (open weights first, BYO and local serving first-class, US
closed models not a support target).

**The cache key names what answered** (since 2026-12-12): backend, provider host,
model, then the prompt. It used to cover the backend and the prompt only, which
meant pointing the tree at a different model replayed the old model's answer under
the same key — replay that does not mean what it claims. An entry written under the
older key is still *read*, so the pinned corpora keep replaying without being paid
for twice; only new answers land under the fuller key.

## What a provider has to be

1. **A base URL, a model id, and a key from the environment.** Nothing reads a key
   out of a config file, and nothing writes one there.
2. **In the cache key.** `backend|provider|model|text|prompt`, so a verdict
   replayed under one provider cannot be attributed to another.
3. **On the egress allow-list**, per deployment. The VM's list is in AGENTS.md
   rule 2; a local server on `localhost` needs no list at all, which is why local
   serving is the maximum-sovereignty option.
4. **Optional, never required.** A repository with no provider config keeps using
   the default endpoint, and the CLI never asks a question it can answer.

## The config, when it lands

`~/.facty/providers.json` — machine-local, gitignored, no secrets in it:

```json
{
  "active": "local",
  "providers": [
    { "id": "local", "name": "llama.cpp on this machine",
      "baseUrl": "http://127.0.0.1:8080/v1", "model": "qwen3-coder-30b" },
    { "id": "my-endpoint", "name": "My endpoint", "type": "api_key",
      "baseUrl": "https://llm.example.com/v1", "model": "my-model",
      "keyEnv": "MY_ENDPOINT_KEY" }
  ]
}
```

`FACTY_PROVIDER=<id>` overrides `active` for one command, which is how a script
asks the same question of two providers.

## The experiment that decides the shape

ADR-0026 names it: two providers behind one small trait of facty's own, the pinned
corpus replayed through both, and the verdicts compared. Three outcomes are
possible and all of them are useful — the verdicts agree (the shim is enough), they
disagree (the model is part of the artifact and the cache key must say so), or the
replay cannot be made to work for one provider (that provider is out).

`rig` (0.48.0-rc.1, 20+ providers behind one interface) is the crate to weigh
against writing that trait: it is the only surveyed candidate with a release this
month, and it is pre-1.0 with breaking releases. The criteria are in ADR-0026;
download counts are not one of them.

## Deliberately not done

- the providers config file and loader
- a provider-picker UI, in the dashboard or anywhere else
- an OAuth flow of our own: an API key from the environment covers local serving
  and every OpenAI-compatible endpoint, which is the whole target

## See also

- [ADR-0026](adr/0026-facty-coordinates-the-model-is-a-client.md) — why facty
  coordinates and the model is a client, with the adoption criteria
- [ADR-0003](adr/0003-detective-dss-neurosymbolic-core.md) — the neurosymbolic
  core and the isolation posture
- [docs/research/deps-log.md](research/deps-log.md) — the framework survey, with
  versions and dates
