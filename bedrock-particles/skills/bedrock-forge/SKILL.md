---
name: bedrock-forge
description: Create, inspect, edit, validate, and export Minecraft: Bedrock Edition particle effects headlessly with the `bedrock-particles` CLI. Use when an agent needs to build or modify Bedrock particle JSON, generate effects from blueprints, validate particle documents/Molang, or export resource packs.
license: MIT
---

# Bedrock Forge — particle effect editing skill

Drive the `bedrock-particles` CLI (zero dependencies, Node >= 20). All commands are non-interactive. Prefer `--json` for programmatic use.

## Workflow

1. **Create a project:** `bedrock-particles pack init <dir> --name "<Name>" --json`
2. **Create an effect:** `bedrock-particles particle new <ns:name> --material <M> --texture <textures/...> --project <dir> --json`
   - Creates a complete valid effect with default emitter/particle settings.
3. **Edit with typed ops** (each validates before writing; nothing is saved on validation failure):
   - `emitter set-rate <id> --mode steady --spawn-rate 50 --max-particles 200 --project <dir>`
   - `emitter set-lifetime <id> --mode looping --active-time 2 --project <dir>`
   - `emitter set-shape <id> --shape sphere --radius 1.5 --offset 0,2,0 --project <dir>`
   - `appearance set-size <id> --size 0.2,0.2 --project <dir>`
   - `appearance set-billboard <id> --facing rotate_xyz --project <dir>`
   - `appearance set-uv <id> --uv 8,112 --uv-size 64,16 --tex-width 128 --tex-height 128 --project <dir>`
   - `appearance set-color <id> --color '[0.8,0.4,1,1]' --project <dir>`
   - Any other component: `component add <id> <component-id> --set '<json>' --project <dir>`
4. **Build from a blueprint** (deterministic): `bedrock-particles build --blueprint <file> --project <dir> --json` — see `bedrock-particles schema blueprint --json`.
5. **Validate:** `bedrock-particles pack validate --project <dir> --json` (exit `2` = errors; nothing invalid is ever written).
6. **Export:** `bedrock-particles pack export --project <dir> --output <out-dir> --json`, or add `--mcpack` for a `.mcpack` ZIP.

## Contract

- **Envelope:** stdout is `{"ok":true,"data":...}` or `{"ok":false,"error":{"code","message","details"}}` in `--json` mode.
- **Exit codes:** `0` success (warnings OK), `1` usage/IO/internal error, `2` validation error.
- **Discovery:** `bedrock-particles capabilities --json`, `schema components|blueprint|envelope|cli --json`.
- **Molang:** `bedrock-particles molang validate "<expression>" --json`. Expressions are validated, never executed; unknown functions/variables are warnings.
- **Preservation:** unknown components and fields always survive round trips — never discard data.
- **Identifiers:** namespaced `ns:path`, lowercase; `minecraft:` is reserved for vanilla (warning if used). Texture paths are pack-relative, `textures/`-prefixed, no `.png` suffix.

## Error handling

- On `VALIDATION_ERROR` / exit `2`: read `error.details.findings` / `error.details.errors`, fix the indicated JSON paths, retry. Mutating commands leave files untouched on failure.
- `DUPLICATE_IDENTIFIER`: remove or rename the existing effect first.
- Full error-code table: `docs/AI_TOOLS.md` in the repository.
