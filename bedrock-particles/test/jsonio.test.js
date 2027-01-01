import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseJson, stringifyJson, JsonError } from '../src/jsonio.js';

test('parses and stringifies a simple document', () => {
  const doc = parseJson('{"a": 1, "b": [true, null, "x"]}');
  assert.deepEqual(doc, { a: 1, b: [true, null, 'x'] });
  assert.equal(stringifyJson(doc), '{\n  "a": 1,\n  "b": [\n    true,\n    null,\n    "x"\n  ]\n}\n');
});

test('preserves key insertion order on round trip', () => {
  const text = '{"z": 1, "a": 2, "m": 3}';
  const doc = parseJson(text);
  assert.deepEqual(Object.keys(doc), ['z', 'a', 'm']);
  assert.equal(stringifyJson(doc).indexOf('"z"') < stringifyJson(doc).indexOf('"a"'), true);
});

test('rejects duplicate keys', () => {
  assert.throws(() => parseJson('{"a": 1, "a": 2}'), (err) => err instanceof JsonError && err.code === 'DUPLICATE_KEY');
});

test('reports parse errors with paths', () => {
  assert.throws(
    () => parseJson('{"particle_effect": {"description": oops}}'),
    (err) => err instanceof JsonError && err.code === 'PARSE_ERROR' && err.path.startsWith('$.particle_effect'),
  );
});

test('reports trailing content', () => {
  assert.throws(() => parseJson('{"a": 1} extra'), (err) => err.code === 'PARSE_ERROR');
});

test('handles escapes and control characters', () => {
  const doc = parseJson('"line\\nbreak\\ttab \\"quoted\\" \\u00e9"');
  assert.equal(doc, 'line\nbreak\ttab "quoted" é');
  assert.equal(stringifyJson(doc), '"line\\nbreak\\ttab \\"quoted\\" é"\n');
});

test('rejects unescaped control characters', () => {
  assert.throws(() => parseJson('"bad\nstring"'), (err) => err.code === 'PARSE_ERROR');
});

test('formats numbers deterministically', () => {
  assert.equal(stringifyJson(0.25), '0.25\n');
  assert.equal(stringifyJson(-0), '-0\n');
  assert.equal(stringifyJson(1e21), '1e+21\n');
});

test('rejects cycles on serialize', () => {
  const a = {};
  a.self = a;
  assert.throws(() => stringifyJson(a), (err) => err.code === 'SERIALIZE_ERROR');
});

test('rejects non-finite numbers on serialize', () => {
  assert.throws(() => stringifyJson(Number.NaN), (err) => err.code === 'SERIALIZE_ERROR');
});
