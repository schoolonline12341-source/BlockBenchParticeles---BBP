# Testing

## Commands

All tests use Node's built-in test runner. From the `bedrock-particles/` directory:

```bash
npm test              # runs every suite under test/
npm run lint          # syntax-checks src/, test/, scripts/ (zero-dependency)
```

Individual suites:

```bash
node --test test/jsonio.test.js
node --test test/model.test.js
node --test test/validation.test.js
node --test test/molang.test.js
node --test test/components.test.js
node --test test/blueprint.test.js
node --test test/pack.test.js
node --test test/cli.test.js
```

## Result recorded on 2027-01-01

```
$ npm run lint
... (all files) ...
syntax check passed

$ npm test
# tests 88
# pass 88
# fail 0
# duration_ms ~2800
```

**88/88 tests pass.** Environment: Node.js v22.22.3, Linux x86_64.

## What is covered

| Suite | Coverage |
| --- | --- |
| `jsonio.test.js` | Parse/serialize, key-order preservation, duplicate-key rejection, error paths/positions, escapes, number formatting, cycle/non-finite rejection. |
| `model.test.js` | Bedrock JSON ↔ canonical model codecs, unknown-field/component preservation, envelope errors, unsupported format versions, project metadata. |
| `validation.test.js` | Identifier syntax/namespaces, render parameters, texture path safety/conventions, component conflict groups, required fields, enums, numeric ranges, vectors, colors, UV/flipbook shapes, Molang findings, manifests. |
| `molang.test.js` | Valid expressions (numbers, fixed-point, dotted variables, math functions, ternary, assignments), unknown function/variable warnings, syntax errors, no-hang guarantees. |
| `components.test.js` | Typed operations: rate/lifetime/shape replacement, motion/billboard/UV merging, vector coercion, registry lookups. |
| `blueprint.test.js` | Full and minimal blueprints, determinism (byte-identical output), pass-through of extra components/events, instant/once variants. |
| `pack.test.js` | Project init/load/list/save/remove, per-project validation, duplicate identifiers, export layout (manifest/particles/textures), `.mcpack` ZIP magic bytes, unknown-data round trips. |
| `cli.test.js` | End-to-end CLI: init → new → emitter/appearance ops → component ops → build → validate → export → import/export; JSON envelopes, exit codes (0/1/2), human mode, capabilities/schema. |

## Golden-fixture note

Fixtures are self-created JSON documents modeled on the documented modern component format; no proprietary assets are bundled. Snowstorm's public example particles were used only as a schema reference when deriving component field sets.

## Limitations of this test evidence

- A successful round trip through this tool's own reader/writer is **necessary but not sufficient** proof of in-game Minecraft compatibility. **No in-game Minecraft testing was performed** in this environment; component field sets marked `best-effort` in `docs/PARTICLE_SCHEMA.md` were not verified against a running game.
- Molang validation is conservative syntax checking; semantic validation (e.g., whether a variable is defined in a given context) is intentionally incomplete and reported as warnings.
