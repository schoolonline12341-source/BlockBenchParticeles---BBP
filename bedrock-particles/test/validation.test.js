import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validateEffect, validateManifest, IDENTIFIER_RE } from '../src/validation.js';
import { makeEffect } from './helpers.js';

function codes(findings, severity) {
  return findings.filter((f) => f.severity === severity).map((f) => f.code);
}

test('a minimal valid effect passes', () => {
  const result = validateEffect(makeEffect());
  assert.equal(result.ok, true);
  assert.deepEqual(result.errors, []);
});

test('invalid identifiers are errors', () => {
  const result = validateEffect(makeEffect({ description: { identifier: 'not-namespaced', basic_render_parameters: { material: 'particles_alpha', texture: 'textures/particle/t' } } }));
  assert.equal(result.ok, false);
  assert.ok(codes(result.errors, 'error').includes('INVALID_IDENTIFIER'));
  assert.ok(IDENTIFIER_RE.test('my_mod:magic_spark'));
  assert.ok(IDENTIFIER_RE.test('ns:a/b/c'));
  assert.ok(!IDENTIFIER_RE.test('My_Mod:spark'));
});

test('missing identifier is an error', () => {
  const result = validateEffect(makeEffect({ description: { basic_render_parameters: { material: 'particles_alpha', texture: 'textures/particle/t' } } }));
  assert.ok(codes(result.errors, 'error').includes('MISSING_IDENTIFIER'));
});

test('minecraft: namespace is a warning, not an error', () => {
  const result = validateEffect(makeEffect({ description: { identifier: 'minecraft:spark', basic_render_parameters: { material: 'particles_alpha', texture: 'textures/particle/t' } } }));
  assert.equal(result.ok, true);
  assert.ok(codes(result.warnings, 'warning').includes('RESERVED_NAMESPACE'));
});

test('missing basic_render_parameters is an error', () => {
  const result = validateEffect(makeEffect({ description: { identifier: 'my_mod:t' } }));
  assert.ok(codes(result.errors, 'error').includes('MISSING_RENDER_PARAMETERS'));
});

test('unsafe texture paths are errors', () => {
  const result = validateEffect(makeEffect({
    description: {
      identifier: 'my_mod:t',
      basic_render_parameters: { material: 'particles_alpha', texture: '../etc/passwd' },
    },
  }));
  assert.ok(codes(result.errors, 'error').includes('UNSAFE_TEXTURE_PATH'));
});

test('non-conventional texture paths warn', () => {
  const result = validateEffect(makeEffect({
    description: {
      identifier: 'my_mod:t',
      basic_render_parameters: { material: 'particles_alpha', texture: 'particle/t' },
    },
  }));
  assert.equal(result.ok, true);
  assert.ok(codes(result.warnings, 'warning').includes('TEXTURE_PATH_CONVENTION'));
});

test('unknown materials warn but pass', () => {
  const result = validateEffect(makeEffect({
    description: {
      identifier: 'my_mod:t',
      basic_render_parameters: { material: 'my_mod:material', texture: 'textures/particle/t' },
    },
  }));
  assert.equal(result.ok, true);
  assert.ok(codes(result.warnings, 'warning').includes('UNKNOWN_MATERIAL'));
});

test('missing emitter rate component is an error', () => {
  const components = {
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('MISSING_COMPONENT_GROUP'));
});

test('duplicate conflicting components warn-free: second rate component replaces via ops; validator flags missing group only when absent', () => {
  // validator checks presence per group; two rate components is allowed by the
  // registry model only if produced by ops which remove the previous one.
  const components = {
    'minecraft:emitter_rate_instant': { num_particles: 1 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.equal(result.ok, true);
});

test('unknown components warn but pass', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
    'my_mod:experimental': { foo: 'bar' },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.equal(result.ok, true);
  assert.ok(codes(result.warnings, 'warning').includes('UNKNOWN_COMPONENT'));
});

test('missing required component fields are errors', () => {
  const components = {
    'minecraft:emitter_rate_steady': {},
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('MISSING_FIELD'));
});

test('bad enum values are errors', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
    'minecraft:particle_appearance_billboard': { size: [0.1, 0.1], facing_camera_mode: 'sideways' },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('INVALID_ENUM'));
});

test('negative spawn_rate is an error', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: -5 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('INVALID_NUMBER_RANGE'));
});

test('Molang syntax errors in fields are errors', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 'math.(' },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('INVALID_MOLANG'));
});

test('unknown Molang functions are warnings', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 'math.does_not_exist(1)' },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.equal(result.ok, true);
  assert.ok(codes(result.warnings, 'warning').includes('MOLANG_UNKNOWN_FUNCTION'));
});

test('invalid billboard size is an error', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
    'minecraft:particle_appearance_billboard': { size: [0.1] },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('INVALID_VECTOR_LENGTH'));
});

test('invalid UV data is an error', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
    'minecraft:particle_appearance_billboard': {
      size: [0.1, 0.1],
      uv: { texture_width: 128, texture_height: 128, uv: [0, 0, 0], uv_size: [8, 8] },
    },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('INVALID_VECTOR_LENGTH'));
});

test('invalid color ranges are errors', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
    'minecraft:particle_appearance_tinting': { color: [1.5, 0, 0, 1] },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.ok(codes(result.errors, 'error').includes('INVALID_NUMBER_RANGE'));
});

test('gradient color objects are accepted', () => {
  const components = {
    'minecraft:emitter_rate_steady': { spawn_rate: 10 },
    'minecraft:emitter_lifetime_looping': { active_time: 1 },
    'minecraft:emitter_shape_point': {},
    'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
    'minecraft:particle_appearance_tinting': {
      color: { interpolant: 'variable.rainbow', gradient: { '0.0': '#d71c1c', '1.0': '#e21111' } },
    },
  };
  const result = validateEffect(makeEffect({ components }));
  assert.equal(result.ok, true);
});

test('manifest validation checks required shape', () => {
  const findings = validateManifest({ format_version: 4, header: { name: 'x', type: 'client_resource' } });
  assert.deepEqual(findings, []);
  const bad = validateManifest({ format_version: 4, header: { name: '' } });
  assert.ok(bad.some((f) => f.severity === 'error'));
});
