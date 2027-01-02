import { test, beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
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
} from '../src/pack.js';
import { parseEffectDocument } from '../src/model.js';
import { makeEffect, VALID_EFFECT_TEXT } from './helpers.js';

let tmp;

beforeEach(async () => {
  tmp = await fs.mkdtemp(path.join(os.tmpdir(), 'bp-pack-'));
});

afterEach(async () => {
  await fs.rm(tmp, { recursive: true, force: true });
});

test('initProject creates the project layout', async () => {
  const project = path.join(tmp, 'my_pack');
  const meta = await initProject(project, { name: 'My Pack', description: 'test' });
  assert.equal(meta.pack.name, 'My Pack');
  await assert.doesNotReject(fs.access(path.join(project, 'project.json')));
  await assert.doesNotReject(fs.access(path.join(project, 'particles')));
  // re-init is refused
  await assert.rejects(() => initProject(project, { name: 'again' }), (err) => err.code === 'PROJECT_EXISTS');
});

test('effects save, list, load and remove by identifier', async () => {
  const project = path.join(tmp, 'p');
  await initProject(project, { name: 'p' });
  const effect = makeEffect({ description: { identifier: 'my_mod:a', basic_render_parameters: { material: 'particles_alpha', texture: 'textures/particle/a' } } });
  const saved = await saveEffectToProject(project, effect);
  assert.match(saved.file, /particles\/my_mod\/a\.json$/);

  const files = await listParticleFiles(project);
  assert.equal(files.length, 1);
  assert.equal(files[0].relPath, 'my_mod/a.json');

  const loaded = await loadEffectFromProject(project, 'my_mod:a');
  assert.equal(loaded.description.identifier, 'my_mod:a');

  await removeEffectFromProject(project, 'my_mod:a');
  assert.equal((await listParticleFiles(project)).length, 0);
});

test('validateProject catches invalid effects and duplicates', async () => {
  const project = path.join(tmp, 'p');
  await initProject(project, { name: 'p' });
  await fs.mkdir(path.join(project, 'particles', 'my_mod'), { recursive: true });

  // duplicate identifier under a different file name
  await fs.writeFile(path.join(project, 'particles', 'my_mod', 'dup.json'), VALID_EFFECT_TEXT);
  await fs.writeFile(path.join(project, 'particles', 'my_mod', 'dup2.json'), VALID_EFFECT_TEXT);
  const result = await validateProject(project);
  assert.equal(result.ok, false);
  assert.ok(result.errors.some((e) => e.code === 'DUPLICATE_IDENTIFIER'));
});

test('validateProject reports per-effect findings', async () => {
  const project = path.join(tmp, 'p');
  await initProject(project, { name: 'p' });
  const bad = VALID_EFFECT_TEXT.replace('"spawn_rate": 10', '"spawn_rate": -1');
  await fs.mkdir(path.join(project, 'particles', 'my_mod'), { recursive: true });
  await fs.writeFile(path.join(project, 'particles', 'my_mod', 'test.json'), bad);
  const result = await validateProject(project);
  assert.equal(result.ok, false);
  assert.ok(result.errors.some((e) => e.code === 'INVALID_NUMBER_RANGE'));
});

test('exportPack writes manifest, particles and textures', async () => {
  const project = path.join(tmp, 'p');
  const out = path.join(tmp, 'dist');
  await initProject(project, { name: 'Exportable', description: 'd' });
  await saveEffectToProject(project, makeEffect({ description: { identifier: 'my_mod:a', basic_render_parameters: { material: 'particles_alpha', texture: 'textures/particle/a' } } }));
  await fs.mkdir(path.join(project, 'textures', 'particle'), { recursive: true });
  await fs.writeFile(path.join(project, 'textures', 'particle', 'a.png'), 'fake-png-bytes');

  const result = await exportPack(project, out);
  assert.ok(result.written.includes('manifest.json'));
  assert.ok(result.written.includes('particles/my_mod/a.json'));
  assert.ok(result.written.includes('textures/particle/a.png'));

  const manifest = JSON.parse(await fs.readFile(path.join(out, 'manifest.json'), 'utf8'));
  assert.equal(manifest.header.name, 'Exportable');
  assert.equal(manifest.header.type, 'client_resource');
  const exported = await fs.readFile(path.join(out, 'particles', 'my_mod', 'a.json'), 'utf8');
  assert.equal(JSON.parse(exported).particle_effect.description.identifier, 'my_mod:a');
});

test('exportPackZip produces a ZIP archive', async () => {
  const project = path.join(tmp, 'p');
  await initProject(project, { name: 'Zip' });
  await saveEffectToProject(project, makeEffect());
  const archive = path.join(tmp, 'pack.mcpack');
  const result = await exportPackZip(project, archive);
  const data = await fs.readFile(archive);
  assert.equal(data.subarray(0, 2).toString('latin1'), 'PK');
  assert.ok(result.files.length >= 2);
});

test('unknown data survives a save/load/export round trip', async () => {
  const project = path.join(tmp, 'p');
  const out = path.join(tmp, 'dist');
  await initProject(project, { name: 'Keep' });
  const effect = parseEffectDocument(`{
    "format_version": "1.10.0",
    "particle_effect": {
      "description": {
        "identifier": "my_mod:keep",
        "basic_render_parameters": { "material": "particles_alpha", "texture": "textures/particle/keep" },
        "unknown_description_field": 42
      },
      "components": {
        "minecraft:emitter_rate_steady": { "spawn_rate": 5, "unknown_field": "kept" },
        "my_mod:whole_custom": { "x": 1 }
      },
      "my_mod:custom_top": { "y": 2 }
    }
  }`);
  await saveEffectToProject(project, effect);
  await exportPack(project, out);
  const exported = JSON.parse(await fs.readFile(path.join(out, 'particles', 'my_mod', 'keep.json'), 'utf8'));
  assert.equal(exported.particle_effect.description.unknown_description_field, 42);
  assert.equal(exported.particle_effect.components['minecraft:emitter_rate_steady'].unknown_field, 'kept');
  assert.deepEqual(exported.particle_effect.components['my_mod:whole_custom'], { x: 1 });
  assert.deepEqual(exported.particle_effect['my_mod:custom_top'], { y: 2 });
});

test('loadProject rejects a missing project', async () => {
  await assert.rejects(() => loadProject(path.join(tmp, 'nope')), (err) => err.code === 'PROJECT_NOT_FOUND');
});
