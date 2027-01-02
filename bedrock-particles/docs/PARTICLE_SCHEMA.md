# Particle Schema — Bedrock Format Documentation

This document describes the particle format this tool reads and writes, the supported components, units, Molang limitations, resource-pack layout, and the blueprint input schema.

## Target format

**Modern component-based particle format**, `format_version: "1.10.0"` (the only supported version). Particle files live in the resource pack's `particles/` folder, one file per effect:

```json
{
  "format_version": "1.10.0",
  "particle_effect": {
    "description": {
      "identifier": "my_mod:magic_spark",
      "basic_render_parameters": {
        "material": "particles_alpha",
        "texture": "textures/particle/magic_spark"
      }
    },
    "components": {},
    "events": {}
  }
}
```

- **Identifiers** are namespaced (`ns:path`), lowercase; `path` may contain `/` for directory layout. The `minecraft:` namespace is reserved for vanilla content — custom effects use a custom namespace (a `RESERVED_NAMESPACE` warning is emitted otherwise).
- **`material`** is a string. Known materials: `particles_add`, `particles_alpha`, `particles_blend`, `particles_emissive`. Other values produce an `UNKNOWN_MATERIAL` warning but are preserved.
- **`texture`** is a pack-relative path **without** the `.png` suffix, following the `textures/` convention. Paths must be relative and free of `..` segments (`UNSAFE_TEXTURE_PATH` otherwise; non-`textures/` prefix → `TEXTURE_PATH_CONVENTION` warning).
- The legacy `particles` map format is **not** generated. Legacy documents are not imported.

## Units

| Quantity | Unit |
| --- | --- |
| Time | seconds |
| Position | meters / blocks |
| Velocity | meters per second |
| Acceleration | meters per second squared |
| Rotation | degrees |
| Size | meters |
| Color | 0..1 per channel (array form) |

## Component registry

Component schemas are derived from the official Bedrock component set as exercised by the Snowstorm reference examples (schema reference only — no code or assets are taken from it). Each entry has a **confidence** level:

- `verified` — observed in reference examples / official component list.
- `best-effort` — documented component whose exact field set could not be verified against an in-game fixture here. Unknown fields are never rejected; they are preserved and only warned about.

Conflict groups: **exactly one** component from each group may be present (enforced as a validation error when a group is empty; typed operations replace previous members automatically).

### Emitter rate (group `rate`)

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:emitter_rate_instant` | `num_particles` (number\|expression, required, ≥ 0) | verified |
| `minecraft:emitter_rate_steady` | `spawn_rate` (number\|expression, required, ≥ 0), `max_particles` (number, ≥ 0) | verified |
| `minecraft:emitter_rate_manual` | `spawn_rate_expression` (expression, required) | best-effort |

### Emitter lifetime (group `emitter_lifetime`)

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:emitter_lifetime_once` | `active_time` (number, ≥ 0) | verified |
| `minecraft:emitter_lifetime_looping` | `active_time` (number, required, ≥ 0), `delay_time` (number, ≥ 0) | verified |
| `minecraft:emitter_lifetime_expression` | `activation_expression` (expression, required) | verified |

### Emitter shape (group `shape`)

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:emitter_shape_point` | `offset` (vec3), `surface_only` (boolean) | verified |
| `minecraft:emitter_shape_box` | `offset` (vec3), `half_dimensions` (vec3), `direction` (vec3), `surface_only` (boolean) | verified |
| `minecraft:emitter_shape_sphere` | `offset` (vec3), `radius` (number, ≥ 0), `direction` (vec3), `surface_only` (boolean) | best-effort |
| `minecraft:emitter_shape_disc` | `offset` (vec3), `radius` (number, ≥ 0), `plane_normal` (vec3), `surface_only` (boolean), `direction` (string, e.g. `"outwards"`) | verified |
| `minecraft:emitter_shape_custom` | any (preserved generically) | best-effort |

### Emitter helpers

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:emitter_local_space` | `position` (boolean), `rotation` (boolean) | verified |
| `minecraft:emitter_initialization` | `creation_expression` (expression, required) | verified |

### Particle lifetime (group `particle_lifetime`)

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:particle_lifetime_expression` | `max_lifetime` (number\|expression, required, ≥ 0) | verified |
| `minecraft:particle_lifetime_constant` | `lifetime` (number, required, ≥ 0) | verified |
| `minecraft:particle_lifetime_events` | `expiration_event` (string, required) | verified |

### Particle motion

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:particle_motion_dynamic` | `linear_acceleration` (vec3), `linear_drag_coefficient` (number) | verified |
| `minecraft:particle_motion_linear` | `linear_velocity` (vec3) | best-effort |
| `minecraft:particle_motion_collision` | `collision_drag`, `coefficient_of_restitution`, `collision_radius` (numbers, ≥ 0), `expire_on_contact` (boolean) | verified |

### Particle appearance

| Component | Fields | Confidence |
| --- | --- | --- |
| `minecraft:particle_appearance_billboard` | `size` (vec2, required), `facing_camera_mode` (enum: `rotate_xyz`, `lookat_xyz`, `lookat_y`, `direction_x`, `direction_y`, `direction_z`), `direction` (object `{mode, custom_direction}`), `uv` (object, see below) | verified |
| `minecraft:particle_appearance_tinting` | `color` (required; `[r,g,b,a]` with channels in 0..1, or `{interpolant, gradient}`) | verified |
| `minecraft:particle_appearance_disc` | `radius`, `thickness` (numbers, ≥ 0) | best-effort |

**Billboard `uv` object:** `texture_width` / `texture_height` (positive numbers), `uv` (vec2), `uv_size` (vec2), and optional `flipbook` with `base_UV` / `size_UV` / `step_UV` (vec2), `max_frame` (number, ≥ 0), `stretch_to_lifetime` (boolean).

### Other particle components

| Component | Value | Confidence |
| --- | --- | --- |
| `minecraft:particle_initial_speed` | bare value: number (≥ 0) or Molang expression string | verified |
| `minecraft:particle_initial_spin` | `rotation_rate`, `rotation` (number\|expression) | verified |
| `minecraft:particle_expire_if_not_in_blocks` | bare array of block identifiers | verified |

**Unknown components** are not rejected: they are preserved on round trips and can be managed with generic `component add/set/remove/show`.

## Events

`particle_effect.events` maps event names to definitions (best-effort shape check):

```json
"events": {
  "expire": {
    "randomize": [
      { "weight": 2, "particle_effect": { "effect": "my_mod:other", "type": "emitter" } },
      { "weight": 1 }
    ]
  }
}
```

`minecraft:particle_lifetime_events.expiration_event` references an event name. Events pass through blueprints and import/export untouched.

## Molang limitations

- **Conservative syntax validation** with a maintained tokenizer/parser: numbers, fixed-point (`q.0`), strings, arithmetic, comparisons, logical operators, ternary, function calls, dotted variable access, and `;`-separated assignment statements.
- **Never executed.** No Molang code is evaluated anywhere in this tool.
- Known function roots: `math.*` (abs, ceil, clamp, cos, exp, floor, log, max, min, pow, random, random_integer, round, sin, sqrt, tan — matched case-insensitively). Known variable roots: `this`, `q`, `variable`.
- **Unknown functions/variables are warnings** (`MOLANG_UNKNOWN_FUNCTION`, `MOLANG_UNKNOWN_VARIABLE`), not errors — semantic validation is intentionally incomplete and reported as such.
- Expression strings are preserved verbatim and never rewritten.

## Resource-pack layout

Exported packs contain:

```
<output>/
├── manifest.json       # { "format_version": 4, "header": { name, description, type: "client_resource", image: null, version: [1,0,0] } }
├── particles/          # one file per effect; path mirrors identifier (my_mod/magic_spark.json)
└── textures/           # user-supplied textures only, copied verbatim
```

- Only user-supplied (or explicitly generated original) textures are bundled; proprietary Minecraft textures are never included.
- `pack export --mcpack` produces a `.mcpack` ZIP (STORE method, UTF-8 names) with the same layout.

## Blueprint input

`build --blueprint <file>` accepts:

| Field | Type | Notes |
| --- | --- | --- |
| `identifier` | string | **required**, namespaced |
| `material` | string | **required** |
| `texture` | string | **required**, pack-relative |
| `format_version` | string | optional, defaults to `1.10.0` |
| `emitter.rate` | object | `mode: instant|steady|manual`, plus `num_particles` / `spawn_rate` / `max_particles` / `spawn_rate_expression` |
| `emitter.lifetime` | object | `mode: once|looping|expression`, plus `active_time` / `delay_time` / `activation_expression` |
| `emitter.shape` | object | `shape: point|sphere|box|disc|custom`, plus `offset` / `radius` / `half_dimensions` / `direction` / `surface_only` / `plane_normal` / `custom` |
| `emitter.local_space`, `emitter.initialization` | object | pass-through |
| `particle.lifetime` | object | `mode: expression|constant|events`, plus `max_lifetime` / `lifetime` / `expiration_event` |
| `particle.speed` | number \| string | initial speed |
| `particle.motion` | object | `linear_acceleration`, `linear_drag_coefficient` |
| `particle.spin` | object | `rotation_rate`, `rotation` |
| `appearance.size` | vec2 | billboard size |
| `appearance.facing_camera_mode` | string | billboard facing |
| `appearance.custom_direction` | vec3 | writes custom direction |
| `appearance.uv` | object | `texture_width`, `texture_height`, `uv`, `uv_size`, `flipbook` |
| `appearance.color` | array \| object | tinting color |
| `appearance.disc` | object | pass-through |
| `components` | object | extra components added verbatim |
| `events` | object | `particle_effect.events` definitions, verbatim |

Defaults (when a section is omitted): steady rate of 10 particles/s, looping lifetime of 1 s, point shape, expression lifetime of 1 s. **Output is deterministic** — the same blueprint always produces byte-identical JSON.
