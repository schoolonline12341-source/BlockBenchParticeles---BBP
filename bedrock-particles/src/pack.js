// Project and resource-pack management: init, load, list, save, remove,
// validate, and export resource-pack folders (or .mcpack ZIP archives).

import path from 'node:path';
import fsp from 'node:fs/promises';
import {
  createProjectMetadata,
  parseProjectMetadata,
  serializeProjectMetadata,
  parseEffectDocument,
  serializeEffectDocument,
  assertEffectIdentifier,
  particleFilePath,
  DEFAULT_FORMAT_VERSION,
  ModelError,
} from './model.js';
import { validateEffect, checkTextureExistence, validateManifest } from './validation.js';
import {
  IoError,
  ensureDir,
  writeFileAtomic,
  readTextFile,
  acquireLock,
  copyTree,
  countFilesRecursive,
  buildZip,
  MAX_FILES_PER_PACK,
} from './util.js';

export class PackError extends Error {
  constructor(code, message, details = {}) {
    super(message);
    this.name = 'PackError';
    this.code = code;
    this.details = details;
  }
}

export function projectJsonPath(projectDir) {
  return path.join(projectDir, 'project.json');
}

export function particlesDir(projectDir) {
  return path.join(projectDir, 'particles');
}

export function texturesDir(projectDir) {
  return path.join(projectDir, 'textures');
}

export async function initProject(projectDir, { name, description, formatVersion = DEFAULT_FORMAT_VERSION } = {}) {
  if (!name) throw new PackError('MISSING_NAME', 'project name is required');
  await acquireLock(projectDir);
  try {
    let stat;
    try {
      stat = await fsp.stat(projectDir);
    } catch {
      stat = null;
    }
    if (stat && stat.isFile()) throw new PackError('INVALID_PROJECT_DIR', `${projectDir} exists and is not a directory`);
    if (stat && (await exists(projectJsonPath(projectDir)))) {
      throw new PackError('PROJECT_EXISTS', `${projectDir} already contains a project.json; refusing to overwrite`);
    }
    await ensureDir(particlesDir(projectDir));
    const meta = createProjectMetadata({ name, description, formatVersion });
    await writeFileAtomic(projectJsonPath(projectDir), serializeProjectMetadata(meta));
    return meta;
  } finally {
    await fsp.rm(path.join(projectDir, '.bedrock-particles.lock'), { force: true }).catch(() => {});
  }
}

export async function loadProject(projectDir) {
  let text;
  try {
    text = await readTextFile(projectJsonPath(projectDir));
  } catch (err) {
    if (err instanceof IoError && err.code === 'NOT_FOUND') {
      throw new PackError('PROJECT_NOT_FOUND', `no project.json found in ${projectDir}; run 'pack init' first`);
    }
    throw err;
  }
  let meta;
  try {
    meta = parseProjectMetadata(text, { source: path.join(projectDir, 'project.json') });
  } catch (err) {
    if (err instanceof ModelError) throw new PackError(err.code, err.message, err.details);
    throw err;
  }
  return { dir: projectDir, meta };
}

/** Recursively list .json files under the particles/ directory. */
export async function listParticleFiles(projectDir) {
  const dir = particlesDir(projectDir);
  const out = [];
  async function walk(current, rel) {
    let entries;
    try {
      entries = await fsp.readdir(current, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (entry.name.startsWith('.')) continue;
      const abs = path.join(current, entry.name);
      const relPath = rel ? `${rel}/${entry.name}` : entry.name;
      if (entry.isDirectory()) {
        await walk(abs, relPath);
      } else if (entry.isFile() && entry.name.endsWith('.json')) {
        out.push({ file: abs, relPath });
      }
    }
  }
  await walk(dir, '');
  return out;
}

export async function loadEffectFromProject(projectDir, identifier) {
  const file = particleFilePath(projectDir, identifier);
  const text = await readTextFile(file, { source: file });
  return parseEffectDocument(text, { source: file });
}

/**
 * Save (add or update) a canonical particle effect inside a project.
 * The identifier must match the file location; validation is NOT enforced
 * here (callers decide via `validateEffect` before mutating).
 */
export async function saveEffectToProject(projectDir, effect) {
  const identifier = assertEffectIdentifier(effect);
  await ensureDir(particlesDir(projectDir));
  const file = particleFilePath(projectDir, identifier);
  await writeFileAtomic(file, serializeEffectDocument(effect));
  return { identifier, file };
}

export async function removeEffectFromProject(projectDir, identifier) {
  const file = particleFilePath(projectDir, identifier);
  try {
    await fsp.unlink(file);
  } catch (err) {
    if (err.code === 'ENOENT') throw new PackError('NOT_FOUND', `particle effect not found in project: ${identifier}`);
    throw err;
  }
  return { identifier, file };
}

/** Build the resource-pack manifest for a project. */
export function buildManifest(meta) {
  return {
    format_version: 4,
    header: {
      name: meta.pack.name,
      description: meta.pack.description ?? '',
      type: 'client_resource',
      image: null,
      version: [1, 0, 0],
    },
  };
}

/**
 * Export a complete Bedrock resource-pack folder:
 *   manifest.json
 *   particles/**   (all effect files)
 *   textures/**    (user-supplied textures, only if present)
 * Returns the list of written files relative to the output dir.
 */
export async function exportPack(projectDir, outDir) {
  const { meta } = await loadProject(projectDir);
  await ensureDir(outDir);

  const particleFiles = await listParticleFiles(projectDir);
  const total = particleFiles.length + (await exists(texturesDir(projectDir)) ? 1 : 0);
  if (total > MAX_FILES_PER_PACK) {
    throw new PackError('TOO_MANY_FILES', `resource pack would contain more than ${MAX_FILES_PER_PACK} files`);
  }

  const manifest = buildManifest(meta);
  const manifestFindings = validateManifest(manifest, { source: 'manifest.json' });
  if (manifestFindings.some((f) => f.severity === 'error')) {
    throw new PackError('INVALID_MANIFEST', 'generated manifest failed validation', { findings: manifestFindings });
  }
  await writeFileAtomic(path.join(outDir, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');

  const written = ['manifest.json'];
  for (const { file, relPath } of particleFiles) {
    const dest = path.join(outDir, 'particles', relPath);
    await ensureDir(path.dirname(dest));
    await fsp.copyFile(file, dest);
    written.push(`particles/${relPath}`);
  }

  if (await exists(texturesDir(projectDir))) {
    const copied = await copyTree(texturesDir(projectDir), path.join(outDir, 'textures'));
    written.push(...copied.map((c) => `textures/${c}`));
  }
  return { written, manifest };
}

/** Export a resource pack as a .mcpack ZIP archive. */
export async function exportPackZip(projectDir, outPath) {
  const tmp = await fsp.mkdtemp(path.join(await fsp.realpath('.'), '.bp-export-'));
  try {
    const result = await exportPack(projectDir, tmp);
    const files = [];
    for (const rel of result.written) {
      files.push({ path: path.join(tmp, rel), name: rel });
    }
    const zip = await buildZip(files);
    await writeFileAtomic(outPath, zip);
    return { archive: outPath, files: result.written };
  } finally {
    await fsp.rm(tmp, { recursive: true, force: true });
  }
}

/**
 * Validate every particle file in a project.
 * Returns { errors, warnings, effects } with per-effect findings.
 */
export async function validateProject(projectDir) {
  await loadProject(projectDir);
  const particlesDirAbs = particlesDir(projectDir);
  const textureRoot = (await exists(texturesDir(projectDir))) ? texturesDir(projectDir) : null;
  const errors = [];
  const warnings = [];
  const effects = [];

  const files = await listParticleFiles(projectDir);
  const seen = new Map(); // identifier -> relPath

  for (const { file, relPath } of files) {
    let effect;
    try {
      const text = await readTextFile(file, { source: file });
      effect = parseEffectDocument(text, { source: file });
    } catch (err) {
      errors.push({ code: err.code ?? 'INVALID_JSON', message: err.message, path: relPath, file });
      continue;
    }
    const identifier = effect.description.identifier;
    if (typeof identifier === 'string') {
      if (seen.has(identifier)) {
        errors.push({ code: 'DUPLICATE_IDENTIFIER', message: `identifier ${identifier} is declared in both ${seen.get(identifier)} and ${relPath}`, path: relPath, file });
      } else {
        seen.set(identifier, relPath);
      }
    }
    const ctx = {
      add(f) {
        (f.severity === 'error' ? errors : warnings).push({ ...f, file: relPath });
      },
    };
    const result = validateEffect(effect, { textureRoot });
    for (const f of result.errors) ctx.add(f);
    for (const f of result.warnings) ctx.add(f);
    if (textureRoot) await checkTextureExistence(ctx, effect, textureRoot);
    effects.push({ identifier, file: relPath, errors: result.errors.length, warnings: result.warnings.length });
  }

  if (files.length === 0) {
    warnings.push({ code: 'EMPTY_PROJECT', message: `no particle files found under ${particlesDirAbs}`, path: 'particles/' });
  }
  return { ok: errors.length === 0, errors, warnings, effects };
}

async function exists(p) {
  try {
    await fsp.access(p);
    return true;
  } catch {
    return false;
  }
}
