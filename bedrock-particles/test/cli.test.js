import { test, beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const execFileAsync = promisify(execFile);
const CLI = fileURLToPath(new URL('../src/main.js', import.meta.url));

let tmp;

beforeEach(async () => {
  tmp = await fs.mkdtemp(path.join(os.tmpdir(), 'bp-cli-'));
});

afterEach(async () => {
  await fs.rm(tmp, { recursive: true, force: true });
});

async function runCli(args, cwd = tmp) {
  try {
    const { stdout, stderr } = await execFileAsync(process.execPath, [CLI, ...args], { cwd });
    return { code: 0, stdout, stderr };
  } catch (err) {
    return { code: err.code, stdout: err.stdout ?? '', stderr: err.stderr ?? '' };
  }
}

async function runJson(args, cwd = tmp) {
  const res = await runCli(args, cwd);
  assert.equal(res.code, 0, `expected exit 0 for ${args.join(' ')}: ${res.stdout}${res.stderr}`);
  const envelope = JSON.parse(res.stdout);
  assert.equal(envelope.ok, true);
  return envelope.data;
}

test('capabilities returns machine-readable schema info', async () => {
  const data = await runJson(['capabilities', '--json']);
  assert.equal(data.tool, 'bedrock-particles');
  assert.deepEqual(data.format_versions, ['1.10.0']);
  assert.ok(data.components.length >= 10);
  assert.ok(data.commands.length >= 10);
});

test('pack init and particle new work headlessly', async () => {
  const init = await runJson(['pack', 'init', 'my_pack', '--name', 'Test Pack', '--json']);
  assert.match(init.project, /my_pack$/);
  const created = await runJson(['particle', 'new', 'my_mod:spark', '--material', 'particles_alpha', '--texture', 'textures/particle/spark', '--project', 'my_pack', '--json']);
  assert.equal(created.identifier, 'my_mod:spark');
  const text = await fs.readFile(created.file, 'utf8');
  const doc = JSON.parse(text);
  assert.equal(doc.particle_effect.description.identifier, 'my_mod:spark');
  assert.equal(doc.format_version, '1.10.0');
});

test('emitter and appearance typed operations', async () => {
  await runJson(['pack', 'init', 'p', '--json']);
  await runJson(['particle', 'new', 'my_mod:e', '--material', 'particles_alpha', '--texture', 'textures/particle/e', '--project', 'p', '--json']);
  await runJson(['emitter', 'set-rate', 'my_mod:e', '--mode', 'steady', '--spawn-rate', '50', '--max-particles', '200', '--project', 'p', '--json']);
  await runJson(['emitter', 'set-lifetime', 'my_mod:e', '--mode', 'looping', '--active-time', '2', '--project', 'p', '--json']);
  await runJson(['emitter', 'set-shape', 'my_mod:e', '--shape', 'box', '--offset', '0,5,0', '--half-dims', '3,0,3', '--project', 'p', '--json']);
  await runJson(['appearance', 'set-size', 'my_mod:e', '--size', '0.2,0.3', '--project', 'p', '--json']);
  await runJson(['appearance', 'set-billboard', 'my_mod:e', '--facing', 'lookat_y', '--project', 'p', '--json']);
  await runJson(['appearance', 'set-uv', 'my_mod:e', '--uv', '8,112', '--uv-size', '64,16', '--tex-width', '128', '--tex-height', '128', '--project', 'p', '--json']);
  const shown = await runJson(['appearance', 'show', 'my_mod:e', '--project', 'p', '--json']);
  assert.deepEqual(shown.appearance['minecraft:particle_appearance_billboard'].size, [0.2, 0.3]);
  assert.equal(shown.appearance['minecraft:particle_appearance_billboard'].facing_camera_mode, 'lookat_y');
});

test('component generic operations and preservation', async () => {
  await runJson(['pack', 'init', 'p', '--json']);
  await runJson(['particle', 'new', 'my_mod:c', '--material', 'particles_alpha', '--texture', 'textures/particle/c', '--project', 'p', '--json']);
  await runJson(['component', 'add', 'my_mod:c', 'minecraft:particle_motion_collision', '--set', '{"collision_radius":0.1}', '--project', 'p', '--json']);
  const shown = await runJson(['component', 'show', 'my_mod:c', 'minecraft:particle_motion_collision', '--project', 'p', '--json']);
  assert.deepEqual(shown.value, { collision_radius: 0.1 });
  // unknown component: warning only, exit 0
  await runJson(['component', 'add', 'my_mod:c', 'my_mod:future_thing', '--set', '{"a":1}', '--project', 'p', '--json']);
  await runJson(['component', 'remove', 'my_mod:c', 'my_mod:future_thing', '--project', 'p', '--json']);
});

test('build from blueprint, deterministic and valid', async () => {
  await runJson(['pack', 'init', 'p', '--json']);
  const blueprint = path.join(tmp, 'bp.json');
  await fs.writeFile(blueprint, JSON.stringify({
    identifier: 'my_mod:built',
    material: 'particles_add',
    texture: 'textures/particle/built',
    emitter: { rate: { mode: 'instant', num_particles: 5 }, lifetime: { mode: 'once' }, shape: { shape: 'point' } },
    particle: { lifetime: { mode: 'constant', lifetime: 2 }, speed: 1 },
    appearance: { size: [0.1, 0.1], color: [1, 0, 0, 1] },
  }), 'utf8');
  const built = await runJson(['build', '--blueprint', blueprint, '--project', 'p', '--json']);
  assert.equal(built.identifier, 'my_mod:built');
  const validation = await runJson(['pack', 'validate', '--project', 'p', '--json']);
  assert.equal(validation.ok, true);
  // duplicate build is rejected
  const dup = await runCli(['build', '--blueprint', blueprint, '--project', 'p', '--json']);
  assert.equal(dup.code, 2);
  const env = JSON.parse(dup.stdout);
  assert.equal(env.error.code, 'DUPLICATE_IDENTIFIER');
});

test('build can write a standalone file without a project', async () => {
  const blueprint = path.join(tmp, 'bp.json');
  await fs.writeFile(blueprint, JSON.stringify({
    identifier: 'my_mod:standalone',
    material: 'particles_alpha',
    texture: 'textures/particle/standalone',
  }), 'utf8');
  const out = path.join(tmp, 'standalone.json');
  await runJson(['build', '--blueprint', blueprint, '--output', out, '--json']);
  const doc = JSON.parse(await fs.readFile(out, 'utf8'));
  assert.equal(doc.particle_effect.description.identifier, 'my_mod:standalone');
});

test('validation failures exit with code 2 and stable errors', async () => {
  await runJson(['pack', 'init', 'p', '--json']);
  await fs.mkdir(path.join(tmp, 'p', 'particles', 'bad_mod'), { recursive: true });
  await fs.writeFile(path.join(tmp, 'p', 'particles', 'bad_mod', 'x.json'), '{"format_version":"1.10.0","particle_effect":{"description":{"identifier":"bad"}}}', 'utf8');
  const res = await runCli(['pack', 'validate', '--project', 'p', '--json']);
  assert.equal(res.code, 2);
  const env = JSON.parse(res.stdout);
  assert.equal(env.ok, false);
  assert.equal(env.error.code, 'VALIDATION_ERROR');
  assert.ok(env.error.details.errors.length > 0);
});

test('molang validate exit codes', async () => {
  const ok = await runJson(['molang', 'validate', 'math.random(1, 2)', '--json']);
  assert.equal(ok.ok, true);
  const bad = await runCli(['molang', 'validate', 'math.(', '--json']);
  assert.equal(bad.code, 2);
  const env = JSON.parse(bad.stdout);
  assert.equal(env.ok, false);
});

test('import and export particle files', async () => {
  await runJson(['pack', 'init', 'p', '--json']);
  const source = path.join(tmp, 'import.json');
  await fs.writeFile(source, JSON.stringify({
    format_version: '1.10.0',
    particle_effect: {
      description: { identifier: 'ignored:original', basic_render_parameters: { material: 'particles_alpha', texture: 'textures/particle/x' } },
      components: {
        'minecraft:emitter_rate_steady': { spawn_rate: 7 },
        'minecraft:emitter_lifetime_looping': { active_time: 1 },
        'minecraft:emitter_shape_point': {},
        'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
      },
    },
  }), 'utf8');
  await runJson(['import', 'particle', source, '--identifier', 'my_mod:imported', '--project', 'p', '--json']);
  const out = path.join(tmp, 'exported.json');
  await runJson(['export', 'particle', 'my_mod:imported', '--output', out, '--project', 'p', '--json']);
  const doc = JSON.parse(await fs.readFile(out, 'utf8'));
  assert.equal(doc.particle_effect.description.identifier, 'my_mod:imported');
});

test('pack export folder and mcpack', async () => {
  await runJson(['pack', 'init', 'p', '--name', 'ExportPack', '--json']);
  await runJson(['particle', 'new', 'my_mod:e', '--material', 'particles_alpha', '--texture', 'textures/particle/e', '--project', 'p', '--json']);
  const folderData = await runJson(['pack', 'export', '--project', 'p', '--output', 'dist', '--json']);
  assert.ok(folderData.files.includes('manifest.json'));
  await assert.doesNotReject(fs.access(path.join(tmp, 'dist', 'manifest.json')));

  const zipData = await runJson(['pack', 'export', '--project', 'p', '--output', 'dist.mcpack', '--mcpack', '--json']);
  const data = await fs.readFile(zipData.output);
  assert.equal(data.subarray(0, 2).toString('latin1'), 'PK');
});

test('schema commands return JSON', async () => {
  const comps = await runJson(['schema', 'components', '--json']);
  assert.ok(Array.isArray(comps.component_schemas));
  const bp = await runJson(['schema', 'blueprint', '--json']);
  assert.ok(bp.blueprint_schema.properties.identifier);
  const env = await runJson(['schema', 'envelope', '--json']);
  assert.ok(env.envelope.error_codes.includes('INVALID_MOLANG'));
});

test('unknown commands exit 1 with a usage error', async () => {
  const res = await runCli(['frobnicate', '--json']);
  assert.equal(res.code, 1);
  const env = JSON.parse(res.stdout);
  assert.equal(env.error.code, 'USAGE');
});

test('JSON stdout is valid JSON only in --json mode', async () => {
  const res = await runCli(['pack', 'init', 'p2', '--json']);
  assert.equal(res.code, 0);
  const env = JSON.parse(res.stdout);
  assert.equal(env.ok, true);
  assert.equal(typeof env.data.project, 'string');
});

test('human mode prints readable output without JSON envelope', async () => {
  const res = await runCli(['pack', 'init', 'human_pack', '--name', 'Human']);
  assert.equal(res.code, 0);
  assert.match(res.stdout, /Initialized particle project/);
});
