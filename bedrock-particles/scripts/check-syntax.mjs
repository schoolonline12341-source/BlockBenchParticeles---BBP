// Syntax-check every source and test file (zero-dependency lint gate).
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dirs = ['src', 'test', 'scripts'];
let failed = 0;

for (const dir of dirs) {
  const abs = path.join(root, dir);
  if (!fs.existsSync(abs)) continue;
  for (const entry of fs.readdirSync(abs)) {
    if (!entry.endsWith('.js') && !entry.endsWith('.mjs')) continue;
    const file = path.join(abs, entry);
    try {
      execFileSync(process.execPath, ['--check', file], { stdio: 'pipe' });
      console.log(`ok  ${path.relative(root, file)}`);
    } catch (err) {
      failed += 1;
      console.error(`FAIL ${path.relative(root, file)}`);
      console.error(String(err.stderr ?? err.message));
    }
  }
}

if (failed > 0) {
  console.error(`${failed} file(s) failed syntax check`);
  process.exit(1);
}
console.log('syntax check passed');
