import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildFromBlueprint, BlueprintError } from '../src/blueprint.js';
import { stringifyJson } from '../src/jsonio.js';
import { validateEffect } from '../src/validation.js';

const FULL_BLUEPRINT = {
  identifier: 'my_mod:full',
  material: 'particles_alpha',
  texture: 'textures/particle/full',
  emitter: {
    rate: { mode: 'steady', spawn_rate: 50, max_particles: 200 },
    lifetime: { mode: 'looping', active_time: 2, delay_time: 0.5 },
    shape: { shape: 'box', offset: [0, 10, 0], half_dimensions: [5, 0, 5], direction: [0, -1, 0] },
  },
  particle: {
    lifetime: { mode: 'expression', max_lifetime: 'math.random(1, 2)' },
    speed: 0.4,
    motion: { linear_acceleration: [0, -10, 0], linear_drag_coefficient: 0.8 },
    spin: { rotation: 'Math.random(0, 360)' },
  },
  appearance: {
    size: [0.1, 0.2],
    facing_camera_mode: 'rotate_xyz',
    uv: { texture_width: 128, texture_height: 128, uv: [8, 112], uv_size: [64, 16] },
    color: [0.5, 0.5, 0.5, 1],
  },
};

test('a full blueprint builds a complete valid effect', () => {
  const effect = buildFromBlueprint(FULL_BLUEPRINT);
  const result = validateEffect(effect);
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  assert.equal(effect.description.identifier, 'my_mod:full');
  assert.deepEqual(effect.components['minecraft:emitter_rate_steady'], { spawn_rate: 50, max_particles: 200 });
  assert.deepEqual(effect.components['minecraft:emitter_lifetime_looping'], { active_time: 2, delay_time: 0.5 });
  assert.deepEqual(effect.components['minecraft:emitter_shape_box'], {
    offset: [0, 10, 0],
    half_dimensions: [5, 0, 5],
    direction: [0, -1, 0],
  });
  assert.deepEqual(effect.components['minecraft:particle_lifetime_expression'], { max_lifetime: 'math.random(1, 2)' });
  assert.equal(effect.components['minecraft:particle_initial_speed'], 0.4);
  assert.deepEqual(effect.components['minecraft:particle_appearance_billboard'].size, [0.1, 0.2]);
});

test('blueprint output is deterministic', () => {
  const doc = (bp) => {
    const e = buildFromBlueprint(bp);
    return stringifyJson({ format_version: e.format_version, particle_effect: e.particle_effect });
  };
  assert.equal(doc(FULL_BLUEPRINT), doc(FULL_BLUEPRINT));
});

test('minimal blueprint applies documented defaults', () => {
  const effect = buildFromBlueprint({ identifier: 'my_mod:min', material: 'particles_add', texture: 'textures/particle/min' });
  assert.equal(validateEffect(effect).ok, true);
  assert.deepEqual(effect.components['minecraft:emitter_rate_steady'], { spawn_rate: 10 });
  assert.deepEqual(effect.components['minecraft:emitter_lifetime_looping'], { active_time: 1 });
  assert.deepEqual(effect.components['minecraft:emitter_shape_point'], {});
});

test('missing required blueprint fields are errors', () => {
  assert.throws(() => buildFromBlueprint({ material: 'particles_add', texture: 't' }), (err) => err instanceof BlueprintError && err.code === 'MISSING_FIELD');
  assert.throws(() => buildFromBlueprint({ identifier: 'x', texture: 't' }), (err) => err.code === 'MISSING_FIELD');
  assert.throws(() => buildFromBlueprint([]), (err) => err.code === 'INVALID_BLUEPRINT');
});

test('extra components and events pass through the blueprint', () => {
  const bp = {
    identifier: 'my_mod:extra',
    material: 'particles_alpha',
    texture: 'textures/particle/extra',
    components: { 'my_mod:custom': { a: 1 } },
    events: { expire: { randomize: [{ weight: 1 }] } },
  };
  const effect = buildFromBlueprint(bp);
  assert.deepEqual(effect.components['my_mod:custom'], { a: 1 });
  assert.deepEqual(effect.events, { expire: { randomize: [{ weight: 1 }] } });
  assert.deepEqual(effect.particle_effect.events, effect.events);
});

test('instant/once blueprint variants validate', () => {
  const effect = buildFromBlueprint({
    identifier: 'my_mod:burst',
    material: 'particles_add',
    texture: 'textures/particle/burst',
    emitter: {
      rate: { mode: 'instant', num_particles: 'Math.random_integer(5, 10)' },
      lifetime: { mode: 'once', active_time: 1 },
      shape: { shape: 'point' },
    },
  });
  const result = validateEffect(effect);
  assert.equal(result.ok, true, JSON.stringify(result.errors));
  assert.deepEqual(effect.components['minecraft:emitter_rate_instant'], { num_particles: 'Math.random_integer(5, 10)' });
});
