import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  parseEffectDocument,
  serializeEffectDocument,
  ModelError,
  createProjectMetadata,
  parseProjectMetadata,
  serializeProjectMetadata,
  DEFAULT_FORMAT_VERSION,
} from '../src/model.js';

const FULL_DOC = `{
  "format_version": "1.10.0",
  "particle_effect": {
    "description": {
      "identifier": "my_mod:spark",
      "basic_render_parameters": {
        "material": "particles_alpha",
        "texture": "textures/particle/spark"
      }
    },
    "components": {
      "minecraft:emitter_rate_steady": { "spawn_rate": 10 },
      "minecraft:my_mod:custom_component": { "anything": true }
    },
    "my_mod:unknown_top": { "kept": true }
  }
}`;

test('parses a full Bedrock particle document into the canonical model', () => {
  const effect = parseEffectDocument(FULL_DOC, { source: 'test' });
  assert.equal(effect.format_version, '1.10.0');
  assert.equal(effect.description.identifier, 'my_mod:spark');
  assert.equal(effect.components['minecraft:emitter_rate_steady'].spawn_rate, 10);
});

test('round trip preserves unknown components and fields', () => {
  const effect = parseEffectDocument(FULL_DOC, { source: 'test' });
  const text = serializeEffectDocument(effect);
  const again = parseEffectDocument(text, { source: 'roundtrip' });
  assert.deepEqual(again.components, effect.components);
  assert.deepEqual(again.particle_effect['my_mod:unknown_top'], { kept: true });
});

test('rejects unsupported format versions', () => {
  assert.throws(
    () => parseEffectDocument('{"format_version": "1.0.0", "particle_effect": {"description": {}}}'),
    (err) => err instanceof ModelError && err.code === 'UNSUPPORTED_FORMAT_VERSION',
  );
});

test('rejects missing or malformed envelopes', () => {
  assert.throws(() => parseEffectDocument('{"particle_effect": {"description": {}}}'), (err) => err.code === 'MISSING_FORMAT_VERSION');
  assert.throws(() => parseEffectDocument('{"format_version": "1.10.0"}'), (err) => err.code === 'MISSING_DESCRIPTION');
  assert.throws(() => parseEffectDocument('{"format_version": "1.10.0", "particle_effect": 5}'), (err) => err.code === 'INVALID_EFFECT');
  assert.throws(() => parseEffectDocument('[]'), (err) => err.code === 'INVALID_EFFECT');
});

test('rejects invalid JSON with INVALID_JSON', () => {
  assert.throws(() => parseEffectDocument('{broken'), (err) => err.code === 'INVALID_JSON');
});

test('project metadata round trips', () => {
  const meta = createProjectMetadata({ name: 'Pack', description: 'd', formatVersion: DEFAULT_FORMAT_VERSION });
  const parsed = parseProjectMetadata(serializeProjectMetadata(meta));
  assert.deepEqual(parsed, meta);
});

test('project metadata rejects bad schema versions', () => {
  assert.throws(
    () => parseProjectMetadata('{"schema_version": 99, "pack": {"name": "x"}}'),
    (err) => err.code === 'UNSUPPORTED_PROJECT_SCHEMA',
  );
});
