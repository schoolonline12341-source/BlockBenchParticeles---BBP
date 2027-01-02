#!/usr/bin/env node
// bedrock-particles — headless, AI-oriented editor for Minecraft: Bedrock
// Edition particle effects. See docs/AI_TOOLS.md for the full contract.

import path from 'node:path';
import { parseJson, stringifyJson } from './jsonio.js';
import {
  parseEffectDocument,
  serializeEffectDocument,
  assertEffectIdentifier,
  getIdentifier,
  getComponent,
  setComponent,
  removeComponent,
  SUPPORTED_FORMAT_VERSIONS,
  DEFAULT_FORMAT_VERSION,
  ModelError,
} from './model.js';
import {
  getComponentSchema,
  isKnownComponent,
  COMPONENT_REGISTRY,
  CATEGORY_RATE,
  CATEGORY_LIFETIME_EMITTER,
  CATEGORY_SHAPE,
  CATEGORY_LIFETIME_PARTICLE,
  CATEGORY_MOTION,
  CATEGORY_APPEARANCE,
  CATEGORY_OTHER,
  setEmitterRate,
  setEmitterLifetime,
  setEmitterShape,
  setParticleLifetime,
  setInitialSpeed,
  setDynamicMotion,
  setBillboardSize,
  setBillboardFacing,
  setBillboardUv,
  setTinting,
  componentsInGroup,
} from './components.js';
import { validateMolang, KNOWN_MOLANG_FUNCTIONS } from './molang.js';
import { validateEffect, KNOWN_MATERIALS } from './validation.js';
import { buildFromBlueprint, BlueprintError } from './blueprint.js';
import {
  initProject,
  loadProject,
  listParticleFiles,
  loadEffectFromProject,
  saveEffectToProject,
  removeEffectFromProject,
  exportPack,
  exportPackZip,
  validateProject,
} from './pack.js';
import {
  IoError,
  readTextFile,
  writeFileAtomic,
  acquireLock,
  assertSafeRelativePath,
} from './util.js';

const VERSION = '0.1.0';

// --- output helpers ------------------------------------------------------

let jsonMode = false;

function emitEnvelope(ok, dataOrError) {
  if (ok) {
    process.stdout.write(stringifyJson({ ok: true, data: dataOrError }));
  } else {
    process.stdout.write(stringifyJson({ ok: false, error: dataOrError }));
  }
}

function fail(code, message, details = {}, exitCode = 1) {
  if (jsonMode) {
    emitEnvelope(false, { code, message, details });
  } else {
    process.stderr.write(`error [${code}]: ${message}\n`);
  }
  process.exit(exitCode);
}

function emitWarnings(warnings) {
  for (const w of warnings) {
    process.stderr.write(`warning [${w.code}]: ${w.message}\n`);
  }
}

function printHuman(text) {
  if (!jsonMode) process.stdout.write(text + '\n');
}

// --- argument parsing ----------------------------------------------------

function parseArgs(argv) {
  const opts = { _: [] };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--json') {
      jsonMode = true;
    } else if (arg === '--help' || arg === '-h') {
      opts.help = true;
    } else if (arg === '--version' || arg === '-v') {
      opts.version = true;
    } else if (arg.startsWith('--')) {
      const key = arg.slice(2);
      const value = argv[i + 1];
      if (value === undefined || value.startsWith('--')) {
        opts[key] = true;
      } else {
        opts[key] = value;
        i += 1;
      }
    } else {
      opts._.push(arg);
    }
  }
  return opts;
}

const USAGE = `bedrock-particles ${VERSION} — headless Bedrock particle effect editor

Usage:
  bedrock-particles <command> [args] [--json] [--project <dir>]

Commands:
  pack init <dir> [--name N] [--description D] [--format-version V]
  pack show
  pack validate
  pack export --output <dir> [--mcpack]

  particle new <identifier> --material M --texture T
  particle show <identifier>
  particle remove <identifier>
  particle set-render <identifier> --material M --texture T
  particle validate [identifier]

  component add <identifier> <component-id> [--set <json>]
  component remove <identifier> <component-id>
  component set <identifier> <component-id> --set <json>
  component show <identifier> <component-id>

  emitter set-rate <identifier> --mode instant|steady|manual [...]
  emitter set-lifetime <identifier> --mode once|looping|expression [...]
  emitter set-shape <identifier> --shape point|sphere|box|disc|custom [...]
  emitter show <identifier>

  appearance set-size <identifier> --size w,h
  appearance set-billboard <identifier> --facing MODE [--custom-direction x,y,z]
  appearance set-uv <identifier> [--uv x,y] [--uv-size w,h] [--tex-width W] [--tex-height H] [--flipbook <json>]
  appearance set-color <identifier> --color <json>
  appearance show <identifier>

  molang validate <expression> [--file <path>]
  build --blueprint <file> [--project <dir> | --output <file>]
  import particle <file> [--identifier I]
  export particle <identifier> --output <file>
  capabilities
  schema <components|blueprint|envelope|cli>

Use --json for machine-readable output: {"ok":true,"data":...} or
{"ok":false,"error":{"code","message","details"}}.
Exit codes: 0 success, 1 usage/IO/internal error, 2 validation error.`;

// --- effect helpers ------------------------------------------------------

function mustParseEffect(text, source) {
  try {
    return parseEffectDocument(text, { source });
  } catch (err) {
    if (err instanceof ModelError) fail(err.code, err.message, err.details, err.code === 'UNSUPPORTED_FORMAT_VERSION' ? 2 : 1);
    throw err;
  }
}

/** Mutate-and-save flow: apply mutation in memory, validate, then atomically save. */
async function mutateAndSave(projectDir, identifier, mutate) {
  const effect = await loadEffectFromProject(projectDir, identifier);
  mutate(effect);
  const result = validateEffect(effect, { textureRoot: path.join(projectDir, 'textures') });
  if (!result.ok) {
    fail('VALIDATION_ERROR', 'mutation produced an invalid effect; nothing was saved', { findings: result.errors }, 2);
  }
  const saved = await saveEffectToProject(projectDir, effect);
  return { identifier, file: saved.file, warnings: result.warnings };
}

function lockAndMutate(projectDir, fn) {
  return acquireLock(projectDir).then(async (lock) => {
    try {
      return await fn();
    } finally {
      await lock.release();
    }
  });
}

function withProject(opts, fn) {
  const projectDir = path.resolve(opts.project ?? '.');
  return lockAndMutate(projectDir, async () => {
    await loadProject(projectDir);
    return fn(projectDir);
  });
}

function getNumberArg(opts, key) {
  const raw = opts[key];
  if (raw === undefined) return undefined;
  const n = Number(raw);
  if (!Number.isFinite(n)) fail('INVALID_NUMBER', `option --${key} must be a number, got ${JSON.stringify(raw)}`);
  return n;
}

function getBoolArg(opts, key) {
  return opts[key] === true || opts[key] === 'true';
}

function parseJsonArg(raw, flag) {
  try {
    return parseJson(String(raw), { source: flag });
  } catch (err) {
    fail('INVALID_JSON', `${flag} is not valid JSON: ${err.message}`);
  }
}

// --- command handlers ----------------------------------------------------

async function cmdPackInit(opts) {
  const dir = opts._[0];
  if (!dir) fail('USAGE', "usage: pack init <dir> [--name N] [--description D] [--format-version V]");
  const name = opts.name ?? path.basename(path.resolve(dir));
  const meta = await initProject(path.resolve(dir), {
    name,
    description: opts.description,
    formatVersion: opts['format-version'] ?? DEFAULT_FORMAT_VERSION,
  });
  if (jsonMode) {
    emitEnvelope(true, { project: path.resolve(dir), pack: meta });
  } else {
    printHuman(`Initialized particle project at ${path.resolve(dir)}`);
    printHuman(`  pack name:    ${meta.pack.name}`);
    printHuman(`  format_version: ${meta.pack.format_version}`);
  }
}

async function cmdPackShow(opts) {
  const { dir, meta } = await loadProject(path.resolve(opts.project ?? '.'));
  const files = await listParticleFiles(dir);
  const effects = [];
  for (const f of files) {
    let identifier = null;
    try {
      const effect = mustParseEffect(await readTextFile(f.file, { source: f.file }), f.file);
      identifier = getIdentifier(effect);
    } catch {
      identifier = null;
    }
    effects.push({ file: f.relPath, identifier });
  }
  if (jsonMode) {
    emitEnvelope(true, { pack: meta, particles: effects });
  } else {
    printHuman(`Project: ${dir}`);
    printHuman(`  pack name:    ${meta.pack.name}`);
    printHuman(`  description:  ${meta.pack.description || '(none)'}`);
    printHuman(`  format_version: ${meta.pack.format_version}`);
    printHuman(`  particle effects (${effects.length}):`);
    for (const e of effects) printHuman(`    ${e.identifier ?? '(unparseable)'}  [${e.file}]`);
  }
}

async function cmdPackValidate(opts) {
  const dir = path.resolve(opts.project ?? '.');
  const result = await validateProject(dir);
  emitWarnings(result.warnings);
  if (!result.ok) {
    if (jsonMode) {
      emitEnvelope(false, {
        code: 'VALIDATION_ERROR',
        message: `${result.errors.length} validation error(s) in ${dir}`,
        details: { errors: result.errors, warnings: result.warnings, effects: result.effects },
      });
    } else {
      for (const e of result.effects) {
        printHuman(`${e.identifier ?? '(unparseable)'}  ${e.file}  errors=${e.errors} warnings=${e.warnings}`);
      }
      for (const err of result.errors) printHuman(`error [${err.code}]: ${err.message}`);
      printHuman(`project has ${result.errors.length} error(s)`);
    }
    process.exit(2);
    return;
  }
  if (jsonMode) {
    emitEnvelope(true, {
      project: dir,
      ok: true,
      errors: [],
      warnings: result.warnings,
      effects: result.effects,
    });
  } else {
    for (const e of result.effects) {
      printHuman(`${e.identifier ?? '(unparseable)'}  ${e.file}  errors=${e.errors} warnings=${e.warnings}`);
    }
    printHuman('project is valid');
  }
}

async function cmdPackExport(opts) {
  if (!opts.output) fail('USAGE', 'usage: pack export --output <dir> [--mcpack]');
  const dir = path.resolve(opts.project ?? '.');
  const result = opts.mcpack === true
    ? await exportPackZip(dir, path.resolve(opts.output))
    : await exportPack(dir, path.resolve(opts.output));
  const fileList = result.files ?? result.written;
  if (jsonMode) {
    emitEnvelope(true, { output: opts.mcpack === true ? result.archive : opts.output, files: fileList });
  } else {
    const target = opts.mcpack === true ? result.archive : opts.output;
    printHuman(`Exported resource pack to ${target}`);
    for (const f of fileList) printHuman(`  ${f}`);
  }
}

async function cmdParticleNew(opts) {
  const identifier = opts._[0];
  if (!identifier) fail('USAGE', 'usage: particle new <identifier> --material M --texture T');
  const material = opts.material;
  const texture = opts.texture;
  if (!material) fail('MISSING_FIELD', '--material is required');
  if (!texture) fail('MISSING_FIELD', '--texture is required');
  try {
    assertSafeRelativePath(texture, { what: 'texture' });
  } catch (err) {
    fail('UNSAFE_TEXTURE_PATH', err.message);
  }
  const effect = {
    format_version: DEFAULT_FORMAT_VERSION,
    particle_effect: {
      description: {
        identifier,
        basic_render_parameters: { material, texture },
      },
      components: {},
    },
    description: undefined,
    components: undefined,
    events: undefined,
  };
  effect.description = effect.particle_effect.description;
  effect.components = effect.particle_effect.components;

  setEmitterRate(effect, { mode: 'steady', spawn_rate: 10, max_particles: 100 });
  setEmitterLifetime(effect, { mode: 'looping', active_time: 1 });
  setEmitterShape(effect, { shape: 'point' });
  setParticleLifetime(effect, { mode: 'expression', max_lifetime: 1 });
  setInitialSpeed(effect, 0);
  setDynamicMotion(effect, {});
  setBillboardSize(effect, [0.1, 0.1]);
  setBillboardUv(effect, { texture_width: 128, texture_height: 128, uv: [0, 0], uv_size: [8, 8] });

  const result = validateEffect(effect);
  if (!result.ok) {
    fail('VALIDATION_ERROR', 'generated effect is invalid', { findings: result.errors }, 2);
  }
  emitWarnings(result.warnings);
  const saved = await withProject(opts, (dir) => saveEffectToProject(dir, effect));
  if (jsonMode) {
    emitEnvelope(true, { identifier, file: saved.file });
  } else {
    printHuman(`Created particle effect ${identifier}`);
    printHuman(`  file: ${saved.file}`);
  }
}

async function cmdParticleShow(opts) {
  const identifier = opts._[0];
  if (!identifier) fail('USAGE', 'usage: particle show <identifier>');
  const effect = await loadEffectFromProject(path.resolve(opts.project ?? '.'), identifier);
  if (jsonMode) {
    emitEnvelope(true, {
      identifier,
      effect: { format_version: effect.format_version, particle_effect: effect.particle_effect },
    });
  } else {
    printHuman(`Particle effect: ${getIdentifier(effect) ?? '(missing identifier)'}`);
    printHuman(stringifyJson(effect.particle_effect));
  }
}

async function cmdParticleRemove(opts) {
  const identifier = opts._[0];
  if (!identifier) fail('USAGE', 'usage: particle remove <identifier>');
  const result = await withProject(opts, (dir) => removeEffectFromProject(dir, identifier));
  if (jsonMode) emitEnvelope(true, { identifier, removed: true });
  else printHuman(`Removed particle effect ${identifier}`);
}

async function cmdParticleSetRender(opts) {
  const identifier = opts._[0];
  if (!identifier) fail('USAGE', 'usage: particle set-render <identifier> --material M --texture T');
  if (!opts.material) fail('MISSING_FIELD', '--material is required');
  if (!opts.texture) fail('MISSING_FIELD', '--texture is required');
  const result = await mutateAndSave(path.resolve(opts.project ?? '.'), identifier, (effect) => {
    effect.description.basic_render_parameters = { material: opts.material, texture: opts.texture };
  });
  emitWarnings(result.warnings);
  if (jsonMode) emitEnvelope(true, result);
  else printHuman(`Updated render parameters for ${identifier}`);
}

async function cmdParticleValidate(opts) {
  const dir = path.resolve(opts.project ?? '.');
  const identifier = opts._[0];
  if (identifier) {
    const effect = await loadEffectFromProject(dir, identifier);
    const result = validateEffect(effect, { textureRoot: path.join(dir, 'textures') });
    emitWarnings(result.warnings);
    if (!result.ok) {
      if (jsonMode) {
        emitEnvelope(false, {
          code: 'VALIDATION_ERROR',
          message: `${identifier}: ${result.errors.length} validation error(s)`,
          details: { identifier, errors: result.errors, warnings: result.warnings },
        });
      } else {
        printHuman(`${identifier}: errors=${result.errors.length} warnings=${result.warnings.length}`);
        for (const err of result.errors) printHuman(`  error [${err.code}]: ${err.message}`);
      }
      process.exit(2);
      return;
    }
    if (jsonMode) {
      emitEnvelope(true, { identifier, ok: true, errors: [], warnings: result.warnings });
    } else {
      printHuman(`${identifier}: valid (${result.warnings.length} warning(s))`);
    }
    return;
  }
  await cmdPackValidate(opts);
}

async function cmdComponent(opts) {
  const sub = opts._[0];
  const identifier = opts._[1];
  const componentId = opts._[2];
  if (!sub || !identifier || !componentId) {
    fail('USAGE', 'usage: component add|remove|set|show <identifier> <component-id> [--set <json>]');
  }
  const dir = path.resolve(opts.project ?? '.');
  if (sub === 'show') {
    const effect = await loadEffectFromProject(dir, identifier);
    const value = getComponent(effect, componentId);
    if (value === undefined) fail('NOT_FOUND', `component ${componentId} not present on ${identifier}`);
    if (jsonMode) emitEnvelope(true, { identifier, component: componentId, value });
    else printHuman(stringifyJson({ component: componentId, value }));
    return;
  }
  if (sub === 'remove') {
    const result = await withProject(opts, (d) => mutateAndSave(d, identifier, (effect) => {
      if (!removeComponent(effect, componentId)) fail('NOT_FOUND', `component ${componentId} not present on ${identifier}`);
    }));
    emitWarnings(result.warnings);
    if (jsonMode) emitEnvelope(true, result);
    else printHuman(`Removed component ${componentId} from ${identifier}`);
    return;
  }
  // add / set
  let value;
  if (opts.set !== undefined) {
    try {
      value = parseJson(String(opts.set), { source: '--set' });
    } catch (err) {
      fail('INVALID_JSON', `--set is not valid JSON: ${err.message}`);
    }
  } else if (sub === 'set') {
    fail('MISSING_FIELD', 'component set requires --set <json>');
  } else {
    value = {};
  }
  if (value === null || typeof value !== 'object' || Array.isArray(value)) {
    fail('INVALID_FIELD_TYPE', 'component value must be a JSON object');
  }
  const result = await withProject(opts, (d) => mutateAndSave(d, identifier, (effect) => {
    setComponent(effect, componentId, value);
  }));
  emitWarnings(result.warnings);
  if (jsonMode) emitEnvelope(true, result);
  else printHuman(`${sub === 'add' ? 'Added' : 'Set'} component ${componentId} on ${identifier}`);
}

async function cmdEmitter(opts) {
  const sub = opts._[0];
  const identifier = opts._[1];
  if (!sub || !identifier) fail('USAGE', 'usage: emitter set-rate|set-lifetime|set-shape|show <identifier> ...');
  const dir = path.resolve(opts.project ?? '.');

  if (sub === 'show') {
    const effect = await loadEffectFromProject(dir, identifier);
    const emitterIds = ['minecraft:emitter_rate_instant', 'minecraft:emitter_rate_steady', 'minecraft:emitter_rate_manual', 'minecraft:emitter_lifetime_once', 'minecraft:emitter_lifetime_looping', 'minecraft:emitter_lifetime_expression', 'minecraft:emitter_shape_point', 'minecraft:emitter_shape_box', 'minecraft:emitter_shape_sphere', 'minecraft:emitter_shape_disc', 'minecraft:emitter_shape_custom', 'minecraft:emitter_local_space', 'minecraft:emitter_initialization'];
    const picked = {};
    for (const id of emitterIds) {
      if (getComponent(effect, id) !== undefined) picked[id] = effect.components[id];
    }
    if (jsonMode) emitEnvelope(true, { identifier, emitter: picked });
    else printHuman(stringifyJson({ identifier, emitter: picked }));
    return;
  }

  const mutate = (effect) => {
    if (sub === 'set-rate') {
      setEmitterRate(effect, {
        mode: opts.mode,
        num_particles: opts['num-particles'],
        spawn_rate: getNumberArg(opts, 'spawn-rate') ?? opts['spawn-rate'],
        max_particles: getNumberArg(opts, 'max-particles'),
        spawn_rate_expression: opts['spawn-rate-expression'],
      });
    } else if (sub === 'set-lifetime') {
      setEmitterLifetime(effect, {
        mode: opts.mode,
        active_time: getNumberArg(opts, 'active-time'),
        delay_time: getNumberArg(opts, 'delay-time'),
        activation_expression: opts.activation,
      });
    } else if (sub === 'set-shape') {
      setEmitterShape(effect, {
        shape: opts.shape,
        offset: opts.offset,
        radius: getNumberArg(opts, 'radius'),
        half_dimensions: opts['half-dims'],
        direction: opts.direction,
        plane_normal: opts['plane-normal'],
        surface_only: opts['surface-only'] === undefined ? undefined : getBoolArg(opts, 'surface-only'),
        custom: opts.custom !== undefined ? parseJsonArg(opts.custom, '--custom') : undefined,
      });
    } else {
      fail('USAGE', 'usage: emitter set-rate|set-lifetime|set-shape|show <identifier> ...');
    }
  };
  const result = await withProject(opts, (d) => mutateAndSave(d, identifier, mutate));
  emitWarnings(result.warnings);
  if (jsonMode) emitEnvelope(true, result);
  else printHuman(`Updated emitter (${sub}) for ${identifier}`);
}

async function cmdAppearance(opts) {
  const sub = opts._[0];
  const identifier = opts._[1];
  if (!sub || !identifier) fail('USAGE', 'usage: appearance set-size|set-billboard|set-uv|set-color|show <identifier> ...');
  const dir = path.resolve(opts.project ?? '.');

  if (sub === 'show') {
    const effect = await loadEffectFromProject(dir, identifier);
    const ids = ['minecraft:particle_appearance_billboard', 'minecraft:particle_appearance_tinting', 'minecraft:particle_appearance_disc', 'minecraft:particle_initial_speed', 'minecraft:particle_initial_spin'];
    const picked = {};
    for (const id of ids) {
      if (getComponent(effect, id) !== undefined) picked[id] = effect.components[id];
    }
    if (jsonMode) emitEnvelope(true, { identifier, appearance: picked });
    else printHuman(stringifyJson({ identifier, appearance: picked }));
    return;
  }

  const mutate = (effect) => {
    if (sub === 'set-size') {
      if (opts.size === undefined) fail('MISSING_FIELD', '--size w,h is required');
      setBillboardSize(effect, opts.size);
    } else if (sub === 'set-billboard') {
      if (opts.facing === undefined) fail('MISSING_FIELD', '--facing MODE is required');
      setBillboardFacing(effect, opts.facing, { customDirection: opts['custom-direction'] });
    } else if (sub === 'set-uv') {
      setBillboardUv(effect, {
        texture_width: getNumberArg(opts, 'tex-width'),
        texture_height: getNumberArg(opts, 'tex-height'),
        uv: opts.uv,
        uv_size: opts['uv-size'],
        flipbook: opts.flipbook !== undefined ? parseJsonArg(opts.flipbook, '--flipbook') : undefined,
      });
    } else if (sub === 'set-color') {
      if (opts.color === undefined) fail('MISSING_FIELD', '--color <json> is required');
      setTinting(effect, parseJsonArg(opts.color, '--color'));
    } else {
      fail('USAGE', 'usage: appearance set-size|set-billboard|set-uv|set-color|show <identifier> ...');
    }
  };
  const result = await withProject(opts, (d) => mutateAndSave(d, identifier, mutate));
  emitWarnings(result.warnings);
  if (jsonMode) emitEnvelope(true, result);
  else printHuman(`Updated appearance (${sub}) for ${identifier}`);
}

async function cmdMolangValidate(opts) {
  let expression;
  if (opts.file) {
    expression = await readTextFile(path.resolve(String(opts.file)), { source: String(opts.file) });
  } else {
    expression = opts._.join(' ');
  }
  if (!expression.trim()) fail('USAGE', 'usage: molang validate <expression> [--file <path>]');
  const result = validateMolang(expression);
  emitWarnings(result.warnings);
  if (!result.ok) {
    if (jsonMode) {
      emitEnvelope(false, {
        code: 'INVALID_MOLANG',
        message: `${result.errors.length} Molang syntax error(s)`,
        details: { expression, errors: result.errors, warnings: result.warnings },
      });
    } else {
      for (const err of result.errors) printHuman(`error [${err.code}]: ${err.message}`);
    }
    process.exit(2);
    return;
  }
  if (jsonMode) {
    emitEnvelope(true, { expression, ok: true, errors: [], warnings: result.warnings });
  } else {
    printHuman(`expression is syntactically valid (${result.warnings.length} warning(s))`);
  }
}

async function cmdBuild(opts) {
  if (!opts.blueprint) fail('USAGE', 'usage: build --blueprint <file> [--project <dir> | --output <file>]');
  let bp;
  try {
    bp = parseJson(await readTextFile(path.resolve(String(opts.blueprint)), { source: String(opts.blueprint) }), { source: String(opts.blueprint) });
  } catch (err) {
    fail('INVALID_JSON', `blueprint file is not valid JSON: ${err.message}`);
  }
  let effect;
  try {
    effect = buildFromBlueprint(bp);
  } catch (err) {
    if (err instanceof BlueprintError) fail(err.code, err.message, err.details, 2);
    throw err;
  }
  const identifier = assertEffectIdentifier(effect);
  const result = validateEffect(effect);
  if (!result.ok) {
    fail('VALIDATION_ERROR', `blueprint produced an invalid effect for ${identifier}`, { findings: result.errors }, 2);
  }
  emitWarnings(result.warnings);

  if (opts.project) {
    const saved = await withProject({ project: opts.project }, async (dir) => {
      // reject duplicates inside the lock
      const files = await listParticleFiles(dir);
      for (const f of files) {
        const text = await readTextFile(f.file, { source: f.file });
        const existing = parseEffectDocument(text, { source: f.file });
        if (getIdentifier(existing) === identifier) {
          fail('DUPLICATE_IDENTIFIER', `effect ${identifier} already exists in project; remove it first`, {}, 2);
        }
      }
      return saveEffectToProject(dir, effect);
    });
    if (jsonMode) emitEnvelope(true, { identifier, file: saved.file });
    else printHuman(`Built particle effect ${identifier} into project`);
    return;
  }
  if (!opts.output) fail('USAGE', 'provide --project <dir> or --output <file>');
  const outPath = path.resolve(String(opts.output));
  await writeFileAtomic(outPath, serializeEffectDocument(effect));
  if (jsonMode) emitEnvelope(true, { identifier, file: outPath });
  else printHuman(`Wrote particle effect ${identifier} to ${outPath}`);
}

async function cmdImportParticle(opts) {
  const fileArg = opts._[0];
  if (!fileArg) fail('USAGE', 'usage: import particle <file.json> [--identifier I]');
  const text = await readTextFile(path.resolve(fileArg), { source: fileArg });
  const effect = mustParseEffect(text, fileArg);
  const identifier = opts.identifier ? opts.identifier : getIdentifier(effect);
  if (!identifier) fail('MISSING_IDENTIFIER', 'particle document has no identifier and --identifier was not provided');
  effect.description.identifier = identifier;
  const result = validateEffect(effect);
  if (!result.ok) {
    fail('VALIDATION_ERROR', `imported effect ${identifier} is invalid`, { findings: result.errors }, 2);
  }
  emitWarnings(result.warnings);
  const saved = await withProject(opts, (dir) => saveEffectToProject(dir, effect));
  if (jsonMode) emitEnvelope(true, { identifier, file: saved.file });
  else printHuman(`Imported particle effect ${identifier}`);
}

async function cmdExportParticle(opts) {
  const identifier = opts._[0];
  if (!identifier) fail('USAGE', 'usage: export particle <identifier> --output <file>');
  if (!opts.output) fail('MISSING_FIELD', '--output <file> is required');
  const effect = await loadEffectFromProject(path.resolve(opts.project ?? '.'), identifier);
  const outPath = path.resolve(String(opts.output));
  await writeFileAtomic(outPath, serializeEffectDocument(effect));
  if (jsonMode) emitEnvelope(true, { identifier, file: outPath });
  else printHuman(`Exported particle effect ${identifier} to ${outPath}`);
}

function cmdCapabilities() {
  const commands = [
    'pack init|show|validate|export',
    'particle new|show|remove|set-render|validate',
    'component add|remove|set|show',
    'emitter set-rate|set-lifetime|set-shape|show',
    'appearance set-size|set-billboard|set-uv|set-color|show',
    'molang validate',
    'build',
    'import particle',
    'export particle',
    'capabilities',
    'schema components|blueprint|envelope|cli',
  ];
  const data = {
    tool: 'bedrock-particles',
    version: VERSION,
    format_versions: SUPPORTED_FORMAT_VERSIONS,
    default_format_version: DEFAULT_FORMAT_VERSION,
    units: {
      time: 'seconds',
      position: 'meters/blocks',
      velocity: 'meters per second',
      acceleration: 'meters per second squared',
      rotation: 'degrees',
      size: 'meters',
      color: '0..1 per channel',
    },
    materials: KNOWN_MATERIALS,
    facing_camera_modes: ['rotate_xyz', 'lookat_xyz', 'lookat_y', 'direction_x', 'direction_y', 'direction_z'],
    direction_modes: ['custom', 'velocity', 'emitter_direction'],
    known_molang_functions: KNOWN_MOLANG_FUNCTIONS,
    known_molang_variable_roots: ['this', 'q', 'variable'],
    components: COMPONENT_REGISTRY.map((c) => ({
      id: c.id,
      category: c.category,
      summary: c.summary,
      confidence: c.confidence,
      value_type: c.valueType ?? 'object',
      conflict_group: c.conflictGroup ?? null,
      fields: c.fields,
    })),
    typed_operations: {
      emitter_rate_modes: componentsInGroup('rate'),
      emitter_lifetime_modes: componentsInGroup('emitter_lifetime'),
      particle_lifetime_modes: componentsInGroup('particle_lifetime'),
      emitter_shapes: componentsInGroup('shape'),
    },
    commands,
    exit_codes: { 0: 'success', 1: 'usage/IO/internal error', 2: 'validation error' },
    output_envelope: { success: '{"ok":true,"data":...}', error: '{"ok":false,"error":{"code","message","details"}}' },
  };
  if (jsonMode) {
    emitEnvelope(true, data);
  } else {
    printHuman(`bedrock-particles ${VERSION}`);
    printHuman(`  format versions:    ${SUPPORTED_FORMAT_VERSIONS.join(', ')}`);
    printHuman(`  components:         ${COMPONENT_REGISTRY.length} registered`);
    printHuman(`  materials:          ${KNOWN_MATERIALS.join(', ')}`);
    printHuman(`  commands:           ${commands.length} command groups`);
    printHuman('  use --json for the full machine-readable capabilities document');
  }
}

function cmdSchema(opts) {
  const topic = opts._[0];
  if (!topic) fail('USAGE', 'usage: schema <components|blueprint|envelope|cli>');
  if (topic === 'components') {
    emitEnvelope(true, {
      component_schemas: COMPONENT_REGISTRY.map((c) => ({
        id: c.id,
        category: c.category,
        confidence: c.confidence,
        conflict_group: c.conflictGroup ?? null,
        fields: c.fields,
      })),
    });
    return;
  }
  if (topic === 'blueprint') {
    emitEnvelope(true, {
      blueprint_schema: {
        type: 'object',
        required: ['identifier', 'material', 'texture'],
        properties: {
          identifier: { type: 'string', description: 'Namespaced identifier, e.g. my_mod:magic_spark' },
          material: { type: 'string', enum: KNOWN_MATERIALS },
          texture: { type: 'string', description: 'Pack-relative texture path without .png suffix' },
          emitter: {
            type: 'object',
            properties: {
              rate: {
                type: 'object',
                properties: {
                  mode: { type: 'string', enum: ['instant', 'steady', 'manual'] },
                  num_particles: {},
                  spawn_rate: {},
                  max_particles: {},
                  spawn_rate_expression: {},
                },
              },
              lifetime: {
                type: 'object',
                properties: {
                  mode: { type: 'string', enum: ['once', 'looping', 'expression'] },
                  active_time: { type: 'number' },
                  delay_time: { type: 'number' },
                  activation_expression: { type: 'string' },
                },
              },
              shape: {
                type: 'object',
                properties: {
                  shape: { type: 'string', enum: ['point', 'sphere', 'box', 'disc', 'custom'] },
                  offset: {},
                  radius: { type: 'number' },
                  half_dimensions: {},
                  direction: {},
                  surface_only: { type: 'boolean' },
                  plane_normal: {},
                  custom: { type: 'object' },
                },
              },
              local_space: { type: 'object' },
              initialization: { type: 'object' },
            },
          },
          particle: {
            type: 'object',
            properties: {
              lifetime: {
                type: 'object',
                properties: {
                  mode: { type: 'string', enum: ['expression', 'constant', 'events'] },
                  max_lifetime: {},
                  lifetime: { type: 'number' },
                  expiration_event: { type: 'string' },
                },
              },
              speed: { description: 'number or Molang expression' },
              motion: {
                type: 'object',
                properties: {
                  linear_acceleration: {},
                  linear_drag_coefficient: { type: 'number' },
                },
              },
              spin: {
                type: 'object',
                properties: {
                  rotation_rate: {},
                  rotation: {},
                },
              },
            },
          },
          appearance: {
            type: 'object',
            properties: {
              size: {},
              facing_camera_mode: { type: 'string', enum: ['rotate_xyz', 'lookat_xyz', 'lookat_y', 'direction_x', 'direction_y', 'direction_z'] },
              custom_direction: {},
              uv: {
                type: 'object',
                properties: {
                  texture_width: { type: 'number' },
                  texture_height: { type: 'number' },
                  uv: {},
                  uv_size: {},
                  flipbook: { type: 'object' },
                },
              },
              color: {},
              disc: { type: 'object' },
            },
          },
          components: { type: 'object', description: 'extra components added verbatim' },
          events: { type: 'object', description: 'particle_effect.events definitions' },
        },
      },
    });
    return;
  }
  if (topic === 'envelope') {
    emitEnvelope(true, {
      envelope: {
        success: { ok: true, data: 'any' },
        error: { ok: false, error: { code: 'string', message: 'string', details: 'object' } },
        error_codes: ['INVALID_JSON', 'DUPLICATE_KEY', 'UNSUPPORTED_FORMAT_VERSION', 'MISSING_IDENTIFIER', 'INVALID_IDENTIFIER', 'UNKNOWN_COMPONENT', 'MISSING_COMPONENT_GROUP', 'INVALID_MOLANG', 'UNSAFE_PATH', 'VALIDATION_ERROR', 'NOT_FOUND', 'LOCKED', 'FILE_TOO_LARGE'],
      },
    });
    return;
  }
  if (topic === 'cli') {
    emitEnvelope(true, {
      commands: [
        'pack init|show|validate|export',
        'particle new|show|remove|set-render|validate',
        'component add|remove|set|show',
        'emitter set-rate|set-lifetime|set-shape|show',
        'appearance set-size|set-billboard|set-uv|set-color|show',
        'molang validate',
        'build',
        'import particle',
        'export particle',
        'capabilities',
        'schema components|blueprint|envelope|cli',
      ],
      flags: { '--json': 'machine-readable envelope on stdout', '--project': 'project directory (default .)', '--output': 'output path for export/build', '--set': 'JSON value for component ops' },
      exit_codes: { 0: 'success', 1: 'usage/IO/internal error', 2: 'validation error' },
    });
    return;
  }
  fail('USAGE', `unknown schema topic ${JSON.stringify(topic)}; expected components|blueprint|envelope|cli`);
}

// --- dispatch ------------------------------------------------------------

const ROUTES = [
  [['pack', 'init'], cmdPackInit],
  [['pack', 'show'], cmdPackShow],
  [['pack', 'validate'], cmdPackValidate],
  [['pack', 'export'], cmdPackExport],
  [['particle', 'new'], cmdParticleNew],
  [['particle', 'show'], cmdParticleShow],
  [['particle', 'remove'], cmdParticleRemove],
  [['particle', 'set-render'], cmdParticleSetRender],
  [['particle', 'validate'], cmdParticleValidate],
  [['component'], cmdComponent],
  [['emitter'], cmdEmitter],
  [['appearance'], cmdAppearance],
  [['molang', 'validate'], cmdMolangValidate],
  [['build'], cmdBuild],
  [['import', 'particle'], cmdImportParticle],
  [['export', 'particle'], cmdExportParticle],
  [['capabilities'], cmdCapabilities],
  [['schema'], cmdSchema],
];

async function main() {
  const argv = process.argv.slice(2);
  if (argv.length === 0) {
    process.stderr.write(USAGE + '\n');
    process.exit(1);
  }
  if (argv[0] === '--version' || argv[0] === '-v') {
    process.stdout.write(`bedrock-particles ${VERSION}\n`);
    return;
  }
  if (argv[0] === '--help' || argv[0] === '-h') {
    process.stdout.write(USAGE + '\n');
    return;
  }
  const opts = parseArgs(argv);
  for (const [prefix, handler] of ROUTES) {
    if (opts._.slice(0, prefix.length).join(' ') === prefix.join(' ')) {
      // strip the command tokens so handlers see only user arguments
      const userOpts = { ...opts, _: opts._.slice(prefix.length) };
      try {
        await handler(userOpts);
      } catch (err) {
        if (err instanceof IoError) fail(err.code, err.message, err.details);
        if (err instanceof ModelError || err instanceof BlueprintError) fail(err.code, err.message, err.details, 2);
        fail('INTERNAL_ERROR', `${err.name}: ${err.message}`);
      }
      return;
    }
  }
  fail('USAGE', `unknown command ${JSON.stringify(opts._[0])}\n\n${USAGE}`);
}

main();
