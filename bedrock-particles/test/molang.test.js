import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validateMolang } from '../src/molang.js';

function codes(findings) {
  return findings.map((f) => f.code);
}

test('numbers and simple expressions are valid', () => {
  for (const expr of ['1', '0.5', 'q.0', '1 + 2', 'a * b - c / d % e', '-5', '!false']) {
    if (expr === 'a * b - c / d % e') {
      const r = validateMolang(expr);
      assert.equal(r.ok, true, expr);
      assert.ok(codes(r.warnings).includes('MOLANG_UNKNOWN_VARIABLE'));
      continue;
    }
    assert.equal(validateMolang(expr).ok, true, expr);
  }
});

test('dotted variables and math functions validate', () => {
  for (const expr of [
    'variable.particle_random_1',
    'this.x',
    'q.value',
    'math.random(1, 2)',
    'math.clamp(0.3 + variable.particle_random_4/7, 0, 1)',
    'Math.random(-100, 100)',
    'variable.particle_random_3>0.2 ? -10 : -4',
    '0.04+variable.particle_random_2/5',
  ]) {
    assert.equal(validateMolang(expr).ok, true, expr);
  }
});

test('assignment statement blocks validate', () => {
  const r = validateMolang('variable.size = 0.03; variable.lifetime = 2.2;');
  assert.equal(r.ok, true);
});

test('unknown math functions are warnings, not errors', () => {
  const r = validateMolang('math.does_not_exist(1)');
  assert.equal(r.ok, true);
  assert.ok(codes(r.warnings).includes('MOLANG_UNKNOWN_FUNCTION'));
});

test('unknown variable roots are warnings', () => {
  const r = validateMolang('nosuch.value + 1');
  assert.equal(r.ok, true);
  assert.ok(codes(r.warnings).includes('MOLANG_UNKNOWN_VARIABLE'));
});

test('syntax errors are reported', () => {
  for (const expr of ['a +', '(1, 2', 'math.(', '1 2', '"unterminated']) {
    assert.equal(validateMolang(expr).ok, false, expr);
    assert.ok(codes(validateMolang(expr).errors).includes('MOLANG_SYNTAX_ERROR'), expr);
  }
});

test('empty expressions are rejected', () => {
  assert.equal(validateMolang('   ').ok, false);
  assert.equal(validateMolang('').ok, false);
});

test('validation never throws and never hangs on error input', () => {
  for (const expr of [',,,', '));((', '? ? ?', '1?2', 'a ? : 3']) {
    const r = validateMolang(expr);
    assert.equal(typeof r.ok, 'boolean');
  }
});
