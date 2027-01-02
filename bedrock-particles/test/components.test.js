import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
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
  coerceVec,
  getComponentSchema,
  isKnownComponent,
} from '../src/components.js';
import { makeEffect } from './helpers.js';

function eff() {
  return makeEffect();
}

test('setEmitterRate replaces previous rate components', () => {
  const e = eff();
  setEmitterRate(e, { mode: 'steady', spawn_rate: 10, max_particles: 5 });
  setEmitterRate(e, { mode: 'instant', num_particles: 3 });
  assert.deepEqual(e.components['minecraft:emitter_rate_instant'], { num_particles: 3 });
  assert.equal(e.components['minecraft:emitter_rate_steady'], undefined);
  assert.equal(e.components['minecraft:emitter_rate_manual'], undefined);
});

test('setEmitterRate supports manual mode expressions', () => {
  const e = eff();
  setEmitterRate(e, { mode: 'manual', spawn_rate_expression: 'q.value * 2' });
  assert.deepEqual(e.components['minecraft:emitter_rate_manual'], { spawn_rate_expression: 'q.value * 2' });
});

test('setEmitterRate rejects unknown modes', () => {
  const e = eff();
  assert.throws(() => setEmitterRate(e, { mode: 'burst' }));
});

test('setEmitterLifetime replaces previous lifetime components', () => {
  const e = eff();
  setEmitterLifetime(e, { mode: 'once' });
  setEmitterLifetime(e, { mode: 'expression', activation_expression: 'q.time' });
  assert.deepEqual(e.components['minecraft:emitter_lifetime_expression'], { activation_expression: 'q.time' });
  assert.equal(e.components['minecraft:emitter_lifetime_once'], undefined);
});

test('setEmitterShape replaces previous shape components and coerces vectors', () => {
  const e = eff();
  setEmitterShape(e, { shape: 'box', offset: '0,40,0', half_dimensions: [32, 0, 32], direction: [0, -16, 0] });
  setEmitterShape(e, { shape: 'sphere', offset: [0, 2, 0], radius: 1.5 });
  assert.deepEqual(e.components['minecraft:emitter_shape_sphere'], { offset: [0, 2, 0], radius: 1.5 });
  assert.equal(e.components['minecraft:emitter_shape_box'], undefined);
});

test('setEmitterShape passes disc direction strings through', () => {
  const e = eff();
  setEmitterShape(e, { shape: 'disc', direction: 'outwards', radius: 1.6 });
  assert.equal(e.components['minecraft:emitter_shape_disc'].direction, 'outwards');
});

test('setParticleLifetime replaces previous particle lifetime components', () => {
  const e = eff();
  setParticleLifetime(e, { mode: 'constant', lifetime: 2 });
  setParticleLifetime(e, { mode: 'events', expiration_event: 'expire' });
  assert.deepEqual(e.components['minecraft:particle_lifetime_events'], { expiration_event: 'expire' });
  assert.equal(e.components['minecraft:particle_lifetime_constant'], undefined);
});

test('setInitialSpeed accepts numbers and expressions', () => {
  const e = eff();
  setInitialSpeed(e, 0.4);
  assert.equal(e.components['minecraft:particle_initial_speed'], 0.4);
  setInitialSpeed(e, 'Math.random(3, 4)');
  assert.equal(e.components['minecraft:particle_initial_speed'], 'Math.random(3, 4)');
});

test('setDynamicMotion merges without dropping existing keys', () => {
  const e = eff();
  setDynamicMotion(e, { linear_acceleration: [0, -10, 0] });
  setDynamicMotion(e, { linear_drag_coefficient: 0.8 });
  assert.deepEqual(e.components['minecraft:particle_motion_dynamic'], {
    linear_acceleration: [0, -10, 0],
    linear_drag_coefficient: 0.8,
  });
});

test('billboard operations build on existing component data', () => {
  const e = eff();
  setBillboardSize(e, [0.2, 0.3]);
  setBillboardFacing(e, 'lookat_y', { customDirection: '0,0,-1' });
  setBillboardUv(e, { texture_width: 128, texture_height: 128, uv: [8, 112], uv_size: [64, 16] });
  const billboard = e.components['minecraft:particle_appearance_billboard'];
  assert.deepEqual(billboard.size, [0.2, 0.3]);
  assert.equal(billboard.facing_camera_mode, 'lookat_y');
  assert.deepEqual(billboard.direction, { mode: 'custom', custom_direction: [0, 0, -1] });
  assert.deepEqual(billboard.uv, { texture_width: 128, texture_height: 128, uv: [8, 112], uv_size: [64, 16] });
});

test('setTinting stores array and gradient colors', () => {
  const e = eff();
  setTinting(e, [0.5, 0.5, 0.5, 1]);
  assert.deepEqual(e.components['minecraft:particle_appearance_tinting'], { color: [0.5, 0.5, 0.5, 1] });
});

test('coerceVec converts numeric strings to numbers and keeps expressions', () => {
  assert.deepEqual(coerceVec('0.2,2,0', 3), [0.2, 2, 0]);
  assert.deepEqual(coerceVec(['1', 'math.random(1,2)', 3], 3), [1, 'math.random(1,2)', 3]);
  assert.throws(() => coerceVec('1,2', 3));
  assert.throws(() => coerceVec(5, 3));
});

test('registry lookup works', () => {
  assert.ok(isKnownComponent('minecraft:emitter_rate_steady'));
  assert.ok(!isKnownComponent('my_mod:not_real'));
  assert.equal(getComponentSchema('minecraft:emitter_rate_steady').conflictGroup, 'rate');
});
