# Architecture

## Language decision

The implementation specification prefers **Rust** for the core. The Rust
toolchain was obtained and a complete Rust port now lives in
`bedrock-particles-rust/` (zero dependencies, edition 2021). This Node.js
implementation remains the **reference implementation and source of truth for
the CLI/JSON contract**; the two are held to the same contract by the
differential test `bedrock-particles-rust/diff_test.sh` (34/34 cases pass).

Node.js 22 remains the reference because:

- **Already present** in the environment — no downloads, no network dependency to build.
- **Zero runtime dependencies** — the tool depends only on Node's standard library, so builds are reproducible and auditable.
- **Built-in test runner** (`node:test`) and full JSON support.
- **Deterministic, synchronous core** — all editing logic is pure functions over the canonical model; filesystem effects are atomic and locked.

The canonical project model is a **versioned, language-independent JSON document** (see below), so both cores share the same model and CLI contract. The cross-language canonical spec is documented at the repository root in `ARCHITECTURE.md`.

## Repository layout

```
bedrock-particles/
├── package.json              # binary: bedrock-particles, zero dependencies
├── src/
│   ├── main.js               # CLI entry: arg parsing, routing, envelope, exit codes
│   ├── jsonio.js             # deterministic JSON parser/serializer (key-order preserving)
│   ├── util.js               # atomic writes, path safety, locking, ZIP/CRC32, resource limits
│   ├── model.js              # canonical model + Bedrock JSON codecs + project metadata
│   ├── components.js         # component registry + typed component operations
│   ├── molang.js             # Molang tokenizer/parser (syntax validation only)
│   ├── validation.js         # schema/identifier/texture/path/Molang/manifest validation
│   ├── blueprint.js          # deterministic blueprint → complete effect builder
│   └── pack.js               # project init/load/save/validate + resource-pack export
├── scripts/check-syntax.mjs  # zero-dependency lint gate
├── test/                     # node:test suites (unit, integration, end-to-end CLI)
├── docs/                     # AI_TOOLS.md, PARTICLE_SCHEMA.md, TESTING.md
└── skills/bedrock-forge/     # external-agent skill manifest
```

## Canonical model

The internal representation is a versioned JSON document, independent of Bedrock's wire format. Bedrock particle JSON is converted from and to it by the codecs in `model.js`; it is never the only internal representation, and no editing operation touches raw Bedrock text.

**Particle effect document:**

```json
{
  "format_version": "1.10.0",
  "particle_effect": {
    "description": { "identifier": "ns:name", "basic_render_parameters": { "material": "...", "texture": "..." } },
    "components": { "minecraft:emitter_rate_steady": { "spawn_rate": 10 }, ... },
    "events": { "expire": { "randomize": [...] } }
  }
}
```

Unknown keys at every level (top level, `particle_effect`, `description`, components, events) are carried through untouched.

**Project directory:**

```
<project>/
├── project.json      # canonical metadata: schema_version + pack {name, description, format_version}
├── particles/        # one Bedrock particle JSON per effect; path mirrors the identifier (ns/name.json)
└── textures/         # optional user-supplied textures, copied verbatim on export
```

Particle files are discovered from disk, so files the editor did not create are never lost or overwritten.

## Module boundaries

| Module | Responsibility |
| --- | --- |
| `jsonio.js` | Parse/serialize JSON with precise paths, duplicate-key detection, key-order preservation. |
| `model.js` | Canonical model, Bedrock codecs, project metadata, identifier/path mapping. |
| `components.js` | Component registry (schemas, conflict groups) and typed editing operations. |
| `molang.js` | Molang tokenizer + recursive-descent validator. Never executes expressions. |
| `validation.js` | All validation rules and machine-readable findings (errors vs warnings). |
| `blueprint.js` | Deterministic blueprint → complete effect construction. |
| `pack.js` | Project lifecycle, validation orchestration, resource-pack/manifest export, ZIP. |
| `main.js` | CLI routing, `--json` envelope, human output, exit codes, locking around mutations. |

## Key invariants

- **Validation before mutation:** every mutating command applies the change in memory, validates the result, and only then writes. A failed validation leaves the file untouched (atomic write: temp file + rename).
- **Transactional edits:** mutating commands hold an exclusive project lock (`.bedrock-particles.lock`, pid-tracked, stale-lock reclaim) for their whole run.
- **Resource limits:** input files are capped at 2 MiB; packs are capped at 10,000 files; malformed input produces controlled errors, never crashes.
- **Preservation:** unknown components/fields are never discarded; generic `component add/set` covers anything outside the typed registry.
- **Determinism:** blueprint building, export, and JSON serialization are order- and value-stable; no randomness, timestamps, or network access in the core.

## Extension points

- **New typed components:** add a registry entry in `components.js` with field schemas; validation, capabilities, and `schema components` pick it up automatically.
- **New format versions:** extend `SUPPORTED_FORMAT_VERSIONS` in `model.js` and the corresponding codec tests.
- **Product MCP server:** the CLI handlers are pure functions over the core; an MCP adapter should call the same `pack.js`/`model.js`/`components.js` functions rather than reimplementing them.
