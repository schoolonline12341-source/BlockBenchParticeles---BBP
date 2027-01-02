// Canonical, language-independent particle project model plus the Bedrock JSON
// codecs. Bedrock particle documents are converted from and to this canonical
// model; the canonical model is what all editing operations work on.
//
// Canonical particle effect document:
//   {
//     "format_version": "1.10.0",
//     "particle_effect": {
//       "description": { "identifier": "ns:name", "basic_render_parameters": {...} },
//       "components": { "minecraft:emitter_rate_steady": {...}, ... },
//       "events": { "expire": {...} },        // optional
//       ... unknown top-level keys are preserved
//     }
//   }

import { parseJson, stringifyJson, JsonError } from './jsonio.js';
import { IoError, identifierToParticlePath } from './util.js';

export const SUPPORTED_FORMAT_VERSIONS = ['1.10.0'];
export const DEFAULT_FORMAT_VERSION = '1.10.0';
export const PROJECT_SCHEMA_VERSION = 1;

export class ModelError extends Error {
  constructor(code, message, details = {}) {
    super(message);
    this.name = 'ModelError';
    this.code = code;
    this.details = details;
  }
}

export function isSupportedFormatVersion(version) {
  return SUPPORTED_FORMAT_VERSIONS.includes(version);
}

// --- Bedrock particle document codecs ------------------------------------

/**
 * Parse a Bedrock particle effect JSON document into the canonical model.
 * Throws ModelError with stable codes for malformed envelopes.
 */
export function parseEffectDocument(text, { source = '<particle>' } = {}) {
  let doc;
  try {
    doc = parseJson(text, { source });
  } catch (err) {
    if (err instanceof JsonError) {
      throw new ModelError(err.code === 'DUPLICATE_KEY' ? 'DUPLICATE_KEY' : 'INVALID_JSON', err.message, { path: err.path });
    }
    throw err;
  }
  return normalizeEffectDocument(doc, { source });
}

function normalizeEffectDocument(doc, { source }) {
  if (doc === null || typeof doc !== 'object' || Array.isArray(doc)) {
    throw new ModelError('INVALID_EFFECT', `${source}: particle document must be a JSON object`);
  }
  const formatVersion = doc.format_version;
  if (formatVersion === undefined) {
    throw new ModelError('MISSING_FORMAT_VERSION', `${source}: missing required key 'format_version'`);
  }
  if (typeof formatVersion !== 'string') {
    throw new ModelError('INVALID_FORMAT_VERSION', `${source}: 'format_version' must be a string`);
  }
  if (!isSupportedFormatVersion(formatVersion)) {
    throw new ModelError(
      'UNSUPPORTED_FORMAT_VERSION',
      `${source}: unsupported format_version ${formatVersion}; supported: ${SUPPORTED_FORMAT_VERSIONS.join(', ')}`,
      { supported: SUPPORTED_FORMAT_VERSIONS },
    );
  }
  const particleEffect = doc.particle_effect;
  if (particleEffect === undefined) {
    throw new ModelError('MISSING_DESCRIPTION', `${source}: 'particle_effect.description' is required`);
  }
  if (particleEffect === null || typeof particleEffect !== 'object' || Array.isArray(particleEffect)) {
    throw new ModelError('INVALID_EFFECT', `${source}: 'particle_effect' must be an object`);
  }
  const description = particleEffect.description;
  if (description === undefined) {
    throw new ModelError('MISSING_DESCRIPTION', `${source}: 'particle_effect.description' is required`);
  }
  if (description === null || typeof description !== 'object' || Array.isArray(description)) {
    throw new ModelError('INVALID_DESCRIPTION', `${source}: 'particle_effect.description' must be an object`);
  }
  const components = particleEffect.components;
  if (components !== undefined && (components === null || typeof components !== 'object' || Array.isArray(components))) {
    throw new ModelError('INVALID_COMPONENTS', `${source}: 'particle_effect.components' must be an object`);
  }
  // Return the canonical document. Unknown keys at every level are kept as-is.
  return {
    format_version: formatVersion,
    particle_effect: particleEffect,
    description,
    components: components ?? {},
    events: particleEffect.events,
  };
}

/** Serialize a canonical particle document back to Bedrock JSON text. */
export function serializeEffectDocument(effect) {
  const doc = {
    format_version: effect.format_version,
    particle_effect: effect.particle_effect,
  };
  return stringifyJson(doc);
}

// --- Canonical effect accessors -------------------------------------------

export function getIdentifier(effect) {
  const identifier = effect.description.identifier;
  return typeof identifier === 'string' ? identifier : undefined;
}

export function getRenderParameters(effect) {
  return effect.description.basic_render_parameters ?? null;
}

export function getComponent(effect, name) {
  return Object.prototype.hasOwnProperty.call(effect.components, name) ? effect.components[name] : undefined;
}

/** Add or replace a component. Returns true if the component was added. */
export function setComponent(effect, name, value) {
  if (value === undefined) {
    effect.components[name] = {};
    return true;
  }
  effect.components[name] = value;
  return true;
}

export function removeComponent(effect, name) {
  return delete effect.components[name];
}

// --- Project model --------------------------------------------------------

/**
 * A project directory contains:
 *   project.json   canonical project metadata (this is the only bookkeeping file)
 *   particles/     one Bedrock particle JSON file per effect, path mirrors identifier
 *   textures/      optional user-supplied textures (copied verbatim on export)
 * Particle files are discovered from disk so unmanaged files are never lost.
 */

export function createProjectMetadata({ name, description, formatVersion = DEFAULT_FORMAT_VERSION }) {
  return {
    schema_version: PROJECT_SCHEMA_VERSION,
    pack: {
      name,
      description: description ?? '',
      format_version: formatVersion,
    },
  };
}

export function parseProjectMetadata(text, { source = 'project.json' } = {}) {
  let doc;
  try {
    doc = parseJson(text, { source });
  } catch (err) {
    if (err instanceof JsonError) {
      throw new ModelError(err.code === 'DUPLICATE_KEY' ? 'DUPLICATE_KEY' : 'INVALID_JSON', err.message);
    }
    throw err;
  }
  if (doc === null || typeof doc !== 'object' || Array.isArray(doc)) {
    throw new ModelError('INVALID_PROJECT', `${source}: project metadata must be a JSON object`);
  }
  if (doc.schema_version !== PROJECT_SCHEMA_VERSION) {
    throw new ModelError('UNSUPPORTED_PROJECT_SCHEMA', `${source}: unsupported project schema_version ${doc.schema_version}`);
  }
  if (doc.pack === undefined || doc.pack === null || typeof doc.pack !== 'object' || Array.isArray(doc.pack)) {
    throw new ModelError('INVALID_PROJECT', `${source}: 'pack' must be an object`);
  }
  if (typeof doc.pack.name !== 'string' || doc.pack.name.length === 0) {
    throw new ModelError('INVALID_PROJECT', `${source}: 'pack.name' must be a non-empty string`);
  }
  return {
    schema_version: doc.schema_version,
    pack: {
      name: doc.pack.name,
      description: doc.pack.description ?? '',
      format_version: doc.pack.format_version ?? DEFAULT_FORMAT_VERSION,
    },
  };
}

export function serializeProjectMetadata(meta) {
  return stringifyJson(meta);
}

/** Resolve the absolute path of a particle file inside a project. */
export function particleFilePath(projectDir, identifier) {
  const rel = identifierToParticlePath(identifier);
  return `${projectDir.replace(/[/\\]$/, '')}/particles/${rel}`;
}

export function assertEffectIdentifier(effect, { source = '<particle>' } = {}) {
  const identifier = getIdentifier(effect);
  if (identifier === undefined) {
    throw new ModelError('MISSING_IDENTIFIER', `${source}: 'particle_effect.description.identifier' is required`);
  }
  return identifier;
}

export { IoError };
