# AI Tools — CLI/JSON Contract

This document is the complete contract for driving `bedrock-particles` from an external AI agent. It covers every command group: purpose, arguments, output, error codes, exit behavior, examples, and state-persistence requirements.

## Global contract

### Invocation

```
bedrock-particles <command> [args] [flags] [--json]
```

- `--json` — machine-readable mode. **stdout contains valid JSON only** (the envelope below). Warnings and diagnostics go to stderr.
- Without `--json` — human-readable text on stdout, errors on stderr.

### Envelope

Success:

```json
{"ok":true,"data":{...}}
```

Failure:

```json
{"ok":false,"error":{"code":"INVALID_COMPONENT","message":"...","details":{}}}
```

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success. Warnings do **not** change the exit code. |
| `1` | Usage error, IO error, or internal error. |
| `2` | Validation error (invalid effect, blueprint, Molang, duplicate identifier, …). |

### State persistence

- **State lives on disk**, not in the process. Every command is a one-shot, non-interactive invocation.
- A **project** is a directory: `project.json` (metadata), `particles/` (effect files), optional `textures/`.
- Mutating commands (`particle new/remove/set-render`, `component *`, `emitter *`, `appearance *`, `build` with `--project`, `import`) take an exclusive lock on the project for their whole run and write atomically. If validation fails after a mutation, **nothing is written**.
- `pack init` refuses to overwrite an existing project (`PROJECT_EXISTS`).

### Discovery

- `bedrock-particles capabilities --json` — supported format versions, component registry, enums, units, commands, envelope shape, exit codes.
- `bedrock-particles schema <components|blueprint|envelope|cli> --json` — machine-readable schemas (see below).

## Error codes

| Code | Severity | Meaning |
| --- | --- | --- |
| `INVALID_JSON` | error | Input is not valid JSON. |
| `DUPLICATE_KEY` | error | Duplicate object key in input JSON. |
| `UNSUPPORTED_FORMAT_VERSION` | error | Particle format_version not supported (supported: `1.10.0`). |
| `INVALID_EFFECT` / `MISSING_DESCRIPTION` / `MISSING_IDENTIFIER` / `INVALID_IDENTIFIER` | error | Envelope/description/identifier problems. |
| `MISSING_RENDER_PARAMETERS` | error | `basic_render_parameters` absent. |
| `UNKNOWN_MATERIAL` | warning | Material not in the known list (still valid). |
| `UNSAFE_TEXTURE_PATH` / `TEXTURE_PATH_CONVENTION` | error / warning | Texture path traversal / not under `textures/`. |
| `MISSING_TEXTURE_FILE` | error | Texture referenced but missing from `textures/`. |
| `UNKNOWN_COMPONENT` | warning | Component not in the registry; preserved as-is. |
| `INVALID_COMPONENT_ID` / `INVALID_FIELD_TYPE` / `MISSING_FIELD` / `INVALID_ENUM` / `INVALID_NUMBER_RANGE` / `INVALID_VECTOR_LENGTH` / `INVALID_COLOR` | error | Component schema violations. |
| `MISSING_COMPONENT_GROUP` | error | A conflict group (rate / emitter lifetime / particle lifetime / shape) has no member. |
| `INVALID_MOLANG` / `MOLANG_UNKNOWN_FUNCTION` / `MOLANG_UNKNOWN_VARIABLE` | error / warning / warning | Molang syntax / unknown function / unknown variable. |
| `RESERVED_NAMESPACE` | warning | `minecraft:` namespace used for a custom effect. |
| `DUPLICATE_IDENTIFIER` | error | Same identifier declared by two files (or built twice). |
| `INVALID_MANIFEST` | error | Generated/loaded manifest invalid. |
| `VALIDATION_ERROR` | error | A mutation produced an invalid effect (nothing written); or `validate` found errors. |
| `NOT_FOUND` / `PROJECT_NOT_FOUND` / `PROJECT_EXISTS` | error | Missing project/effect, or init over existing. |
| `LOCKED` | error | Another process holds the project lock. |
| `FILE_TOO_LARGE` / `TOO_MANY_FILES` | error | Resource limits exceeded. |
| `USAGE` | error | Bad arguments / unknown command. |
| `INTERNAL_ERROR` | error | Unexpected failure. |

## Command groups

### `pack` — project & resource-pack management

#### `pack init <dir> [--name N] [--description D] [--format-version V]`

- **Purpose:** Create a new project directory with `project.json` and `particles/`.
- **Output:** `{ "project": "<abs dir>", "pack": { "schema_version", "name", "description", "format_version" } }`
- **Errors:** `PROJECT_EXISTS`, `INVALID_PROJECT_DIR`, `MISSING_NAME`.
- **Example:** `bedrock-particles pack init my_pack --name "My Particles" --json`

#### `pack show [--project P]`

- **Purpose:** Inspect the project metadata and list all particle effects (identifier + file).
- **Output:** `{ "pack": {...}, "particles": [ { "file", "identifier" } ] }`
- **Errors:** `PROJECT_NOT_FOUND`, `INVALID_JSON`.

#### `pack validate [--project P]`

- **Purpose:** Validate every particle file in the project (structure, identifiers, components, Molang, textures, duplicates, manifest-readiness).
- **Output:** success: `{ "project", "ok": true, "errors": [], "warnings": [...], "effects": [ { "identifier", "file", "errors", "warnings" } ] }`. On failure: error envelope `VALIDATION_ERROR` with `details.errors` (each `{code, message, path, file}`) — exit `2`.
- **Texture checks:** when `textures/` exists, referenced texture files must exist (`MISSING_TEXTURE_FILE`).
- **Example:** `bedrock-particles pack validate --project my_pack --json`

#### `pack export --project P --output <dir> [--mcpack]`

- **Purpose:** Export a complete resource-pack folder: `manifest.json`, `particles/**`, and `textures/**` (if present). With `--mcpack`, write a `.mcpack` ZIP archive instead.
- **Output:** `{ "output": "<path>", "files": ["manifest.json", "particles/...", ...] }`
- **Errors:** `VALIDATION_ERROR` (effects invalid — export refused), `INVALID_MANIFEST`, `TOO_MANY_FILES`.
- **Example:** `bedrock-particles pack export --project my_pack --output dist/my_pack --json`

### `particle` — effect lifecycle

#### `particle new <identifier> --material M --texture T [--project P]`

- **Purpose:** Create a complete, valid effect (identifier, render parameters, default emitter rate/lifetime/shape, particle lifetime, motion, billboard + UV) and save it.
- **Output:** `{ "identifier", "file" }`
- **Errors:** `MISSING_FIELD` (material/texture), `UNSAFE_TEXTURE_PATH`, `VALIDATION_ERROR`, `PROJECT_NOT_FOUND`.
- **Example:** `bedrock-particles particle new my_mod:magic_spark --material particles_alpha --texture textures/particle/magic_spark --project my_pack --json`

#### `particle show <identifier> [--project P]`

- **Purpose:** Inspect the full effect document.
- **Output:** `{ "identifier", "effect": { "format_version", "particle_effect": {...} } }` (JSON mode); pretty JSON in human mode.

#### `particle remove <identifier> [--project P]`

- **Purpose:** Delete an effect file. No interactive confirmation (agent-driven).
- **Output:** `{ "identifier", "removed": true }`
- **Errors:** `NOT_FOUND`.

#### `particle set-render <identifier> --material M --texture T [--project P]`

- **Purpose:** Replace `description.basic_render_parameters`.
- **Output:** `{ "identifier", "file", "warnings" }`
- **Errors:** `VALIDATION_ERROR` (not written), `MISSING_FIELD`.

#### `particle validate [identifier] [--project P]`

- **Purpose:** Validate one effect, or the whole project when no identifier is given.
- **Output:** success `{ "identifier", "ok": true, "errors": [], "warnings" }`; failure envelope `VALIDATION_ERROR` — exit `2`.

### `component` — generic component operations

All work on any component id, known or unknown (unknown → `UNKNOWN_COMPONENT` warning, preserved).

#### `component add <identifier> <component-id> [--set <json>] [--project P]`

- **Purpose:** Add a component. Without `--set`, the value is `{}`.
- **Output:** `{ "identifier", "file", "warnings" }`
- **Errors:** `INVALID_JSON`, `INVALID_FIELD_TYPE`, `VALIDATION_ERROR`.

#### `component set <identifier> <component-id> --set <json> [--project P]`

- **Purpose:** Replace (or create) a component with the given JSON object value.
- **Errors:** `MISSING_FIELD` (if `--set` absent), `INVALID_JSON`.

#### `component remove <identifier> <component-id> [--project P]`

- **Errors:** `NOT_FOUND` when the component is absent.

#### `component show <identifier> <component-id> [--project P]`

- **Output:** `{ "identifier", "component", "value" }`; `NOT_FOUND` if absent.

### `emitter` — typed emitter operations

#### `emitter set-rate <identifier> --mode instant|steady|manual [--num-particles N|expr] [--spawn-rate N|expr] [--max-particles N] [--spawn-rate-expression expr] [--project P]`

- **Purpose:** Set the emitter rate component. `instant` → `minecraft:emitter_rate_instant {num_particles}`; `steady` → `minecraft:emitter_rate_steady {spawn_rate, max_particles?}`; `manual` → `minecraft:emitter_rate_manual {spawn_rate_expression}`. Any previously set rate component is replaced.
- **Errors:** `VALIDATION_ERROR`, `INVALID_NUMBER`.

#### `emitter set-lifetime <identifier> --mode once|looping|expression [--active-time N] [--delay-time N] [--activation expr] [--project P]`

- **Purpose:** Set the emitter lifetime component (`once` / `looping` / `expression`); replaces any previous lifetime component.

#### `emitter set-shape <identifier> --shape point|sphere|box|disc|custom [--offset x,y,z] [--radius R] [--half-dims x,y,z] [--direction x,y,z|name] [--plane-normal x,y,z] [--surface-only] [--custom <json>] [--project P]`

- **Purpose:** Set the emitter shape component; replaces any previous shape component. `--direction` accepts a vector or a string such as `outwards` (disc). `--surface-only` sets `surface_only: true`.

#### `emitter show <identifier> [--project P]`

- **Output:** `{ "identifier", "emitter": { "<component>": value, ... } }` with all emitter-related components present.

### `appearance` — typed appearance operations

#### `appearance set-size <identifier> --size w,h [--project P]`

- **Purpose:** Set billboard `size` (numbers or Molang expressions).

#### `appearance set-billboard <identifier> --facing MODE [--custom-direction x,y,z] [--project P]`

- **Purpose:** Set `facing_camera_mode` (`rotate_xyz|lookat_xyz|lookat_y|direction_x|direction_y|direction_z`); `--custom-direction` writes a `direction {mode: "custom", custom_direction}` object.

#### `appearance set-uv <identifier> [--uv x,y] [--uv-size w,h] [--tex-width W] [--tex-height H] [--flipbook <json>] [--project P]`

- **Purpose:** Create/update billboard `uv` data (`texture_width`, `texture_height`, `uv`, `uv_size`, `flipbook`). Merges with existing UV data.

#### `appearance set-color <identifier> --color <json> [--project P]`

- **Purpose:** Set `minecraft:particle_appearance_tinting`. `--color` is `[r,g,b,a]` (0..1) or `{"interpolant": "...", "gradient": {...}}`.

#### `appearance show <identifier> [--project P]`

- **Output:** `{ "identifier", "appearance": { "<component>": value, ... } }`.

### `molang` — expression validation

#### `molang validate <expression> [--file <path>]`

- **Purpose:** Validate Molang syntax conservatively. The expression is **never executed**. Unknown math functions/variable roots are warnings.
- **Output:** success `{ "expression", "ok": true, "errors": [], "warnings" }`; failure envelope `INVALID_MOLANG` — exit `2`.
- **Example:** `bedrock-particles molang validate "math.clamp(0.3 + variable.particle_random_4/7, 0, 1)" --json`

### `build` — blueprint generation

#### `build --blueprint <file> [--project P] | [--output <file>]`

- **Purpose:** Build a complete particle effect from a documented JSON blueprint. **Deterministic**: the same blueprint always produces byte-identical output. Validates before writing.
- **With `--project`:** adds the effect to the project; refuses duplicates (`DUPLICATE_IDENTIFIER`).
- **With `--output`:** writes a standalone Bedrock particle JSON file.
- **Output:** `{ "identifier", "file" }`
- **Errors:** `INVALID_JSON`, `MISSING_FIELD`, `INVALID_BLUEPRINT`, `VALIDATION_ERROR`, `DUPLICATE_IDENTIFIER`.
- **Example:** `bedrock-particles build --blueprint spark.json --project my_pack --json`
- **Blueprint schema:** `bedrock-particles schema blueprint --json`; documentation in [PARTICLE_SCHEMA.md](PARTICLE_SCHEMA.md#blueprint-input).

### `import` / `export` — file transfer

#### `import particle <file.json> [--identifier I] [--project P]`

- **Purpose:** Import a Bedrock particle JSON document into a project. Unknown data is preserved. Use `--identifier` to override/rename the identifier.
- **Errors:** `INVALID_JSON`, `MISSING_IDENTIFIER`, `VALIDATION_ERROR`.

#### `export particle <identifier> --output <file> [--project P]`

- **Purpose:** Write one effect as a Bedrock particle JSON file.

### `capabilities` / `schema` — discovery

#### `capabilities [--json]`

- **Output (JSON):** `{ "tool", "version", "format_versions", "default_format_version", "units", "materials", "facing_camera_modes", "direction_modes", "known_molang_functions", "known_molang_variable_roots", "components" [each with id, category, summary, confidence, value_type, conflict_group, fields], "typed_operations", "commands", "exit_codes", "output_envelope" }`

#### `schema <topic> --json`

- `components` — the full component registry with field schemas.
- `blueprint` — the JSON Schema of the blueprint input.
- `envelope` — the success/error envelope shape and all error codes.
- `cli` — command groups, flags, and exit codes.

## Notes for agents

1. Prefer `--json` for all programmatic use; never parse human-mode output.
2. Check exit codes: `0` success, `2` validation failure — a `2` means nothing was written for mutating commands.
3. `pack validate` before `pack export` is the recommended safety flow.
4. Unknown components are warnings, not errors — always round-trip unknown data untouched.
5. There is no interactive prompt anywhere; if a command needs more input it fails with `USAGE`/`MISSING_FIELD`.
