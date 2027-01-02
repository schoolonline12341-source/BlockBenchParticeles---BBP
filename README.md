# Bedrock Particle Forge

A **headless, entirely AI-oriented editor for Minecraft: Bedrock Edition
particle effects**. It creates, inspects, modifies, validates, and exports
custom Bedrock particle effects for mods and resource packs — designed to be
driven by an external AI agent through a deterministic CLI/JSON interface.

No GUI, no display server, no GPU, no Minecraft client, no AI API key at
runtime.

The repository contains **two implementations of the same core**, held to the
same contract:

| Implementation | Path | Role |
| --- | --- | --- |
| **Node.js** (reference) | [`bedrock-particles/`](bedrock-particles/) | Reference implementation and source of truth for the CLI/JSON contract. Stdlib-only, zero runtime dependencies. |
| **Rust** (port) | [`bedrock-particles-rust/`](bedrock-particles-rust/) | Zero-dependency Rust port (edition 2021). Contract-verified against the Node CLI. |

## Features

- **Project & resource-pack management** — init, inspect, validate, and export
  resource-pack folders or `.mcpack` ZIP archives.
- **Particle creation & editing** — typed operations for emitter rate, emitter
  lifetime, emitter shape, particle lifetime, initial speed, dynamic motion,
  billboard appearance, size, facing, and UV data; generic add/remove/set for
  every other component.
- **Molang support** — conservative syntax validation (never executed);
  unknown functions/variables reported as warnings.
- **Blueprint generation from zero** — a documented JSON blueprint builds a
  complete, deterministic particle effect.
- **Validation** — JSON syntax, format versions, identifiers, namespaces,
  component rules, numeric ranges, Molang syntax, texture safety, duplicate
  keys, and manifest/layout checks with stable machine-readable error codes.
- **Data preservation** — unknown components and fields survive import →
  edit → export round trips.
- **Machine-readable interface** — `--json` envelopes, stable schemas,
  predictable exit codes, and `capabilities`/`schema` commands for discovery.

## Repository layout

```
bedrock-particles/          Node.js reference implementation
├── src/                    main.js, jsonio.js, util.js, model.js, components.js,
│                           molang.js, validation.js, blueprint.js, pack.js, docs.js
├── test/                   node:test suites (unit, integration, end-to-end CLI)
├── docs/                   AI_TOOLS.md, PARTICLE_SCHEMA.md, TESTING.md
├── skills/bedrock-forge/   external-agent skill manifest
├── ARCHITECTURE.md         Node-side architecture notes
└── README.md               project README

bedrock-particles-rust/     Rust port (zero dependencies)
├── src/                    json.rs, util.rs, model.rs, components.rs, molang.rs,
│                           validation.rs, blueprint.rs, pack.rs, docs.rs, main.rs
├── fixtures/               Snowstorm 1.10.0 contract fixtures (4 particle files)
├── diff_test.sh            differential contract test: Node CLI vs Rust binary
└── ARCHITECTURE.md         (see root ARCHITECTURE.md for the canonical spec)

ARCHITECTURE.md            canonical, language-independent architecture and CLI contract
.github/workflows/ci.yml    CI: lint + tests on Node 20/22
```

## Requirements

- **Node.js >= 20** for the reference implementation (developed and tested on
  Node 22). Zero runtime dependencies.
- **Rust edition 2021** for the port. Zero dependencies; build with `cargo
  build` in `bedrock-particles-rust/`.

## Quick start (Node reference)

```bash
cd bedrock-particles

# 1. Create a project
node src/main.js pack init my_pack --name "My Particles" --json

# 2. Create a complete, valid particle effect
node src/main.js particle new my_mod:magic_spark \
  --material particles_alpha \
  --texture textures/particle/magic_spark \
  --project my_pack --json

# 3. Edit it with typed operations
node src/main.js emitter set-rate my_mod:magic_spark --mode steady \
  --spawn-rate 50 --max-particles 200 --project my_pack --json
node src/main.js emitter set-lifetime my_mod:magic_spark --mode looping \
  --active-time 2 --project my_pack --json
node src/main.js emitter set-shape my_mod:magic_spark --shape sphere \
  --radius 1.5 --offset "0,2,0" --project my_pack --json

# 4. Validate and export the resource pack
node src/main.js pack validate --project my_pack --json
node src/main.js pack export --project my_pack --output dist/my_pack --json
```

The Rust port accepts the same commands:

```bash
cd bedrock-particles-rust
cargo run -- pack init my_pack --name "My Particles" --json
cargo run -- particle new my_mod:magic_spark \
  --material particles_alpha \
  --texture textures/particle/magic_spark \
  --project my_pack --json
```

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

## Testing

| Suite | Command | Result |
| --- | --- | --- |
| Node reference | `cd bedrock-particles && npm test` | **88/88** |
| Rust unit tests | `cd bedrock-particles-rust && cargo test` | **75/75** |
| Differential contract (Node vs Rust) | `cd bedrock-particles-rust && bash diff_test.sh` | **34/34** |

`diff_test.sh` runs both CLIs on identical vectors with `--json` and compares
exit codes and normalized envelopes — it is the gate for contract parity
between the two cores.

The Rust toolchain in this environment needs
`RUSTFLAGS="-C link-self-contained=off -C link-arg=-fuse-ld=bfd"` on every
`cargo` invocation (a normal installed toolchain does not).

## Documentation

- [`ARCHITECTURE.md`](ARCHITECTURE.md) — canonical, language-independent
  model, CLI contract, module boundaries, invariants, and differential-testing
  gate (shared by both cores).
- [`bedrock-particles/README.md`](bedrock-particles/README.md) — feature
  overview, full command reference, and examples.
- [`bedrock-particles/docs/AI_TOOLS.md`](bedrock-particles/docs/AI_TOOLS.md) —
  per-tool contract for AI agents (arguments, output schema, error codes, exit
  behavior).
- [`bedrock-particles/docs/PARTICLE_SCHEMA.md`](bedrock-particles/docs/PARTICLE_SCHEMA.md) —
  supported Bedrock format versions, components, fields, units, and Molang
  limitations.
- [`bedrock-particles/docs/TESTING.md`](bedrock-particles/docs/TESTING.md) —
  test strategy and evidence.

## License

MIT — see [`LICENSE`](LICENSE). Copyright 2027 ace.
