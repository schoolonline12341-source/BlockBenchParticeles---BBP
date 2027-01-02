# Architecture

## Language decision

The specification prefers **Rust** for the core. The Rust toolchain was
obtained and the core is now **implemented in both languages**:

- **`bedrock-particles/`** — the Node.js reference implementation (stdlib-only,
  zero runtime dependencies). Source of truth for the CLI/JSON contract.
- **`bedrock-particles-rust/`** — the Rust port (zero dependencies, edition
  2021). Built with `cargo build`; the two implementations are held to the
  same contract by a differential test (`bedrock-particles-rust/diff_test.sh`).

Both implementations share the same **canonical, language-independent model**
below, so the external interface (CLI commands, `--json` envelopes, exit
codes, schemas) is identical regardless of which core is used.

## Repository layout

```
bedrock-particles/           Node.js reference implementation (88/88 tests)
├── package.json             # binary: bedrock-particles, zero dependencies
├── src/                     # main.js, jsonio.js, util.js, model.js, components.js,
│                            # molang.js, validation.js, blueprint.js, pack.js, docs.js
├── test/                    # node:test suites (unit, integration, end-to-end CLI)
└── ARCHITECTURE.md          # Node-side architecture notes

bedrock-particles-rust/      Rust port (zero dependencies)
├── Cargo.toml               # bin: bedrock-particles, edition 2021
├── src/                     # json.rs, util.rs, model.rs, components.rs, molang.rs,
│                            # validation.rs, blueprint.rs, pack.rs, docs.rs, main.rs
├── fixtures/                # Snowstorm 1.10.0 contract fixtures (4 particle files)
├── diff_test.sh             # differential contract test: Node CLI vs Rust binary
└── ARCHITECTURE.md          # (this file is the canonical cross-language spec)

bedrock-forge-agent-prompt.md  # binding implementation specification
```

## Canonical model

The internal representation is a versioned JSON document, independent of any
implementation language and of Bedrock's wire format. Bedrock particle JSON is
converted from and to it by codecs; it is never the only internal
representation, and no editing operation touches raw Bedrock text.

**Particle effect document:**

```json
{
  "format_version": "1.10.0",
  "particle_effect": {
    "description": {
      "identifier": "ns:name",
      "basic_render_parameters": { "material": "...", "texture": "..." }
    },
    "components": { "minecraft:emitter_rate_steady": { "spawn_rate": 10 }, ... },
    "events": { "expire": { "randomize": [...] } }
  }
}
```

Unknown keys at every level (top level, `particle_effect`, `description`,
components, events) are carried through untouched.

**Project directory:**

```
<project>/
├── project.json      # canonical metadata: schema_version + pack {name, description, format_version}
├── particles/        # one Bedrock particle JSON per effect; path mirrors the identifier (ns/name.json)
└── textures/         # optional user-supplied textures, copied verbatim on export
```

Particle files are discovered from disk, so files the editor did not create
are never lost or overwritten.

## CLI contract

Both cores implement the same deterministic CLI with `--json` envelopes and
stable exit codes.

- **Envelopes:** success `{"ok":true,"data":...}`; error
  `{"ok":false,"error":{"code","message","details"}}`.
- **Exit codes:** `0` success, `1` usage/IO/internal error, `2` validation
  error.
- **Commands:** `pack init|show|validate|export`, `particle
  new|show|remove|set-render|validate`, `component add|remove|set|show`,
  `emitter set-rate|set-lifetime|set-shape|show`, `appearance
  set-size|set-billboard|set-uv|set-color|show`, `molang validate`, `build`,
  `import particle`, `export particle`, `capabilities`, `schema
  components|blueprint|envelope|cli`.
- **Discovery:** `capabilities --json` and `schema <topic> --json` expose the
  component registry, blueprint schema, envelope contract, and command list.

## Module boundaries (both languages)

| Module | Node.js | Rust | Responsibility |
| --- | --- | --- | --- |
| JSON | `jsonio.js` | `json.rs` | Parse/serialize JSON with precise paths, duplicate-key detection, key-order preservation. |
| Model | `model.js` | `model.rs` | Canonical model, Bedrock codecs, project metadata, identifier/path mapping. |
| Components | `components.js` | `components.rs` | Component registry (schemas, conflict groups) and typed editing operations. |
| Molang | `molang.js` | `molang.rs` | Molang tokenizer + recursive-descent validator. Never executes expressions. |
| Validation | `validation.js` | `validation.rs` | All validation rules and machine-readable findings (errors vs warnings). |
| Blueprint | `blueprint.js` | `blueprint.rs` | Deterministic blueprint → complete effect construction. |
| Pack | `pack.js` | `pack.rs` | Project lifecycle, validation orchestration, resource-pack/manifest export, ZIP. |
| Docs | `docs.js` | `docs.rs` | Component/blueprint/envelope schema + capabilities payloads. |
| CLI | `main.js` | `main.rs` | CLI routing, `--json` envelope, human output, exit codes, locking around mutations. |

## Key invariants

- **Validation before mutation:** every mutating command applies the change
  in memory, validates the result, and only then writes. A failed validation
  leaves the file untouched (atomic write: temp file + rename).
- **Transactional edits:** mutating commands hold an exclusive project lock
  (`.bedrock-particles.lock`, pid-tracked, stale-lock reclaim) for their whole
  run.
- **Resource limits:** input files are capped at 2 MiB; packs are capped at
  10,000 files; malformed input produces controlled errors, never crashes.
- **Preservation:** unknown components/fields are never discarded; generic
  `component add/set` covers anything outside the typed registry.
- **Determinism:** blueprint building, export, and JSON serialization are
  order- and value-stable; no randomness, timestamps, or network access in
  the core.

## Differential contract testing

`bedrock-particles-rust/diff_test.sh` runs the Node CLI and the Rust binary
on identical vectors (`--json`) and compares exit codes and normalized
envelopes. It covers molang validation, capabilities/schema payloads, project
lifecycle, component/emitter/appearance typed operations, import/export,
pack export, blueprint build, and all four contract fixtures. **34/34 cases
pass**, which is the gate for removing the Node fallback.

Rust unit tests (`cargo test`) mirror the Node suites: 75/75 pass.

## Extension points

- **New typed components:** add a registry entry (`components.js` /
  `components.rs`) with field schemas; validation, capabilities, and
  `schema components` pick it up automatically in both cores.
- **New format versions:** extend `SUPPORTED_FORMAT_VERSIONS` in both model
  modules and the corresponding codec tests.
- **Product MCP server:** the CLI handlers are pure functions over the core;
  an MCP adapter should call the same core functions rather than reimplementing
  them.
