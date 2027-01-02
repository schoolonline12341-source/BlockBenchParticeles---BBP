// Filesystem helpers: safe paths, atomic writes, project locking, resource limits.

import fs from 'node:fs';
import fsp from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';

export const MAX_FILE_BYTES = 2 * 1024 * 1024; // 2 MiB per input file
export const MAX_FILES_PER_PACK = 10_000;

export class IoError extends Error {
  constructor(code, message, details = {}) {
    super(message);
    this.name = 'IoError';
    this.code = code;
    this.details = details;
  }
}

/**
 * Validate that a relative path is safe to use inside a pack:
 * no absolute paths, no parent traversal, no backslashes, no drive letters.
 */
export function assertSafeRelativePath(relPath, { what = 'path' } = {}) {
  if (typeof relPath !== 'string' || relPath.length === 0) {
    throw new IoError('UNSAFE_PATH', `${what} must be a non-empty string`);
  }
  if (path.isAbsolute(relPath)) {
    throw new IoError('UNSAFE_PATH', `${what} must be relative, got absolute path ${relPath}`);
  }
  if (relPath.includes('\\')) {
    throw new IoError('UNSAFE_PATH', `${what} must use '/' separators, got ${relPath}`);
  }
  if (/^[a-zA-Z]:/.test(relPath)) {
    throw new IoError('UNSAFE_PATH', `${what} must not contain a drive letter: ${relPath}`);
  }
  const parts = relPath.split('/');
  if (parts.some((p) => p === '..')) {
    throw new IoError('UNSAFE_PATH', `${what} must not contain '..' segments: ${relPath}`);
  }
  return relPath;
}

/** Convert a namespaced identifier (ns:path) into a particles/ file path. */
export function identifierToParticlePath(identifier) {
  assertSafeRelativePath(identifier, { what: 'identifier' });
  if (!identifier.includes(':')) {
    throw new IoError('INVALID_IDENTIFIER', `identifier must be namespaced (ns:path), got ${identifier}`);
  }
  const [ns, ...rest] = identifier.split(':');
  const rel = [ns, ...rest].join('/');
  assertSafeRelativePath(rel, { what: 'identifier path' });
  if (!rel.endsWith('.json')) return `${rel}.json`;
  return rel;
}

export async function ensureDir(dir) {
  await fsp.mkdir(dir, { recursive: true });
}

/** Write a file atomically: full content in a temp file, then rename over target. */
export async function writeFileAtomic(targetPath, content) {
  const dir = path.dirname(targetPath);
  await ensureDir(dir);
  const tmp = path.join(dir, `.${path.basename(targetPath)}.${process.pid}.${Date.now()}.tmp`);
  const fd = await fsp.open(tmp, 'w');
  try {
    await fd.writeFile(content, 'utf8');
    await fd.sync();
  } finally {
    await fd.close();
  }
  await fsp.rename(tmp, targetPath);
}

export async function readTextFile(filePath, { maxBytes = MAX_FILE_BYTES } = {}) {
  let stat;
  try {
    stat = await fsp.stat(filePath);
  } catch {
    throw new IoError('NOT_FOUND', `file not found: ${filePath}`);
  }
  if (stat.size > maxBytes) {
    throw new IoError('FILE_TOO_LARGE', `file exceeds ${maxBytes} bytes limit: ${filePath}`, { size: stat.size });
  }
  return fsp.readFile(filePath, 'utf8');
}

export async function readJsonFile(filePath, opts) {
  const text = await readTextFile(filePath, opts);
  return text;
}

/**
 * Exclusive project lock. Mutating commands hold it for their whole run so
 * concurrent agent invocations cannot interleave file edits.
 */
export async function acquireLock(projectDir) {
  await ensureDir(projectDir);
  const lockPath = path.join(projectDir, '.bedrock-particles.lock');
  let fd;
  try {
    fd = await fsp.open(lockPath, 'wx');
  } catch (err) {
    if (err.code !== 'EEXIST') throw err;
    let stale = false;
    try {
      const raw = await fsp.readFile(lockPath, 'utf8');
      const info = JSON.parse(raw);
      const pid = Number(info.pid);
      if (pid > 0 && pid !== process.pid) {
        try {
          process.kill(pid, 0);
        } catch {
          stale = true; // lock holder is gone
        }
      } else {
        stale = true;
      }
    } catch {
      stale = true; // unreadable/corrupt lock: reclaim
    }
    if (!stale) {
      throw new IoError('LOCKED', `project is locked by another process (pid ${lockPath})`, { lockPath });
    }
    fd = await fsp.open(lockPath, 'r+');
  }
  try {
    await fd.writeFile(JSON.stringify({ pid: process.pid, startedAt: new Date().toISOString() }), 'utf8');
    await fd.sync();
  } finally {
    await fd.close();
  }
  return {
    release() {
      return fsp.rm(lockPath, { force: true }).catch(() => {});
    },
  };
}

export async function countFilesRecursive(dir) {
  let count = 0;
  const stack = [dir];
  while (stack.length > 0) {
    const current = stack.pop();
    let entries;
    try {
      entries = await fsp.readdir(current, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const entry of entries) {
      if (entry.isDirectory()) stack.push(path.join(current, entry.name));
      else if (entry.isFile()) count += 1;
    }
  }
  return count;
}

/** Recursively copy a directory tree, skipping dot-files. Returns copied file list. */
export async function copyTree(srcDir, destDir) {
  const copied = [];
  async function walk(src, dest) {
    const entries = await fsp.readdir(src, { withFileTypes: true });
    for (const entry of entries) {
      if (entry.name.startsWith('.')) continue;
      const from = path.join(src, entry.name);
      const to = path.join(dest, entry.name);
      if (entry.isDirectory()) {
        await walk(from, to);
      } else if (entry.isFile()) {
        await ensureDir(path.dirname(to));
        await fsp.copyFile(from, to);
        copied.push(path.relative(destDir, to));
      }
    }
  }
  await walk(srcDir, destDir);
  return copied;
}

// --- minimal ZIP (STORE method) for .mcpack export -------------------------

const CRC_TABLE = (() => {
  const table = new Int32Array(256);
  for (let n = 0; n < 256; n += 1) {
    let c = n;
    for (let k = 0; k < 8; k += 1) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c;
  }
  return table;
})();

export function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i += 1) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

/**
 * Build an in-memory ZIP archive (STORE, no compression) from absolute file
 * paths with explicit archive names. Deterministic given the same inputs.
 */
export async function buildZip(files) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const { path: filePath, name } of files) {
    const data = await fsp.readFile(filePath);
    const crc = crc32(data);
    const nameBuf = Buffer.from(name, 'utf8');
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4); // version needed
    local.writeUInt16LE(0x0800, 6); // UTF-8 flag
    local.writeUInt16LE(0, 8); // stored
    local.writeUInt16LE(0, 10); // mod time
    local.writeUInt16LE(0x21, 12); // mod date (1980-01-01)
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBuf.length, 26);
    local.writeUInt16LE(0, 28);
    localParts.push(local, nameBuf, data);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4); // version made by
    central.writeUInt16LE(20, 6); // version needed
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(0, 10);
    central.writeUInt16LE(0, 12);
    central.writeUInt16LE(0x21, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(nameBuf.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centralParts.push(central, nameBuf);

    offset += local.length + nameBuf.length + data.length;
  }

  const centralBuf = Buffer.concat(centralParts);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(0, 4);
  end.writeUInt16LE(0, 6);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(centralBuf.length, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(0, 20);
  return Buffer.concat([...localParts, centralBuf, end]);
}

export { fs, fsp, path, os };
