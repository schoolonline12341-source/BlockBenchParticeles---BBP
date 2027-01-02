# Bedrock Particles

A **headless, entirely AI-oriented editor for Minecraft: Bedrock Edition particle effects**. It creates, inspects, modifies, validates, and exports custom Bedrock particle effects for mods and resource packs — designed to be driven by an external AI agent through a deterministic CLI/JSON interface. No GUI, no display server, no GPU, no Minecraft client, no AI API key required.

## Features

- **Project & resource-pack management** — init, inspect, validate, export folders and `.mcpack` ZIPs.
- **Particle creation & editing** — typed operations for emitter rate, emitter lifetime, emitter shape, particle lifetime, initial speed, dynamic motion, billboard appearance, size, facing, and UV data; generic add/remove/set for every other component.
- **Molang support** — conservative syntax validation (never executed), unknown functions/variables reported as warnings.
- **Blueprint generation from zero** — a documented JSON blueprint builds a complete, deterministic particle effect.
- **Validation** — JSON syntax, format versions, identifiers, namespaces, component rules, numeric ranges, Molang syntax, texture safety, duplicates, and manifest/layout checks with stable machine-readable error codes.
- **Data preservation** — unknown components and fields survive import → edit → export round trips byte-for-byte.
- **Machine-readable interface** — `--json` envelopes, stable schemas, predictable exit codes, and a `capabilities`/`schema` command for discovery.

## Requirements

- Node.js >= 20 (developed and tested on Node 22). **Zero runtime dependencies.**

## Installation

```bash
cd bedrock-particles
npm link          # optional: exposes the `bedrock-particles` binary globally
```

Or run it directly without linking:

```bash
node src/main.js --help
```

## Quick start

```bash
# 1. Create a project
bedrock-particles pack init my_pack --name "My Particles"

# 2. Create a complete, valid particle effect
bedrock-particles particle new my_mod:magic_spark \
  --material particles_alpha \
  --texture textures/particle/magic_spark \
  --project my_pack

# 3. Edit it with typed operations
bedrock-particles emitter set-rate my_mod:magic_spark --mode steady \
  --spawn-rate 50 --max-particles 200 --project my_pack
bedrock-particles emitter set-lifetime my_mod:magic_spark --mode looping \
  --active-time 2 --project my_pack
bedrock-particles emitter set-shape my_mod:magic_spark --shape sphere \
  --radius 1.5 --offset "0,2,0" --project my_pack
bedrock-particles appearance set-size my_mod:magic_spark --size "0.2,0.2" \
  --project my_pack

# 4. Validate and export
bedrock-particles pack validate --project my_pack
bedrock-particles pack export --project my_pack --output dist/my_pack
```

## Building from a blueprint

Write a blueprint JSON file (schema: `bedrock-particles schema blueprint --json`):

```json
{
  "identifier": "my_mod:built_spark",
  "material": "particles_add",
  "texture": "textures/particle/built_spark",
  "emitter": {
    "rate": { "mode": "instant", "num_particles": 5 },
    "lifetime": { "mode": "once", "active_time": 1 },
    "shape": { "shape": "point", "offset": [0, 5, 0] }
  },
  "particle": {
    "lifetime": { "mode": "expression", "max_lifetime": "math.random(3, 4)" },
    "speed": 1,
    "motion": { "linear_acceleration": [0, -10, 0] }
  },
  "appearance": {
    "size": [0.1, 0.1],
    "facing_camera_mode": "rotate_xyz",
    "uv": { "texture_width": 128, "texture_height": 128, "uv": [8, 112], "uv_size": [64, 16] },
    "color": [0.8, 0.4, 1, 1]
  }
}
```

```bash
bedrock-particles build --blueprint spark.json --project my_pack
# or, without a project:
bedrock-particles build --blueprint spark.json --output spark.json
```

The same blueprint always produces byte-identical output.

## JSON interface

All commands accept `--json`. In JSON mode, stdout contains **only** a valid JSON envelope:

```json
{"ok":true,"data":{...}}
{"ok":false,"error":{"code":"VALIDATION_ERROR","message":"...","details":{}}}
```

Exit codes: `0` success (warnings do not change the exit code), `1` usage/IO/internal error, `2` validation error. See [docs/AI_TOOLS.md](docs/AI_TOOLS.md) for the complete agent contract and [docs/PARTICLE_SCHEMA.md](docs/PARTICLE_SCHEMA.md) for the particle format documentation.

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — module boundaries and language decisions
- [docs/AI_TOOLS.md](docs/AI_TOOLS.md) — the full CLI/JSON/MCP contract for agents
- [docs/PARTICLE_SCHEMA.md](docs/PARTICLE_SCHEMA.md) — supported Bedrock formats, components, units, Molang limitations, and pack layout
- [docs/TESTING.md](docs/TESTING.md) — exact test commands and results
- [skills/bedrock-forge/SKILL.md](skills/bedrock-forge/SKILL.md) — ready-to-use external-agent skill manifest

## License

MIT. Snowstorm is used only as a schema reference; no code or assets from it are bundled.
