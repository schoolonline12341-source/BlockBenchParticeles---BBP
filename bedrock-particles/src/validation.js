// Validation of canonical particle documents and whole projects.
//
// Every problem is reported as a stable machine-readable finding:
//   { code, severity: 'error' | 'warning', path, message, details? }
// Errors prevent mutation/export; warnings never do.

import path from 'node:path';
import { isKnownComponent, getComponentSchema } from './components.js';
import { validateMolang } from './molang.js';
import { SUPPORTED_FORMAT_VERSIONS } from './model.js';
import { assertSafeRelativePath } from './util.js';

export const IDENTIFIER_RE = /^[a-z0-9_-]+:[a-z0-9_./-]+$/;
export const KNOWN_MATERIALS = ['particles_add', 'particles_alpha', 'particles_blend', 'particles_emissive'];

function finding(severity, code, message, extra = {}) {
  return { severity, code, message, ...extra };
}

function isPlainObject(v) {
  return v !== null && typeof v === 'object' && !Array.isArray(v);
}

function isExpressionLike(v) {
  return typeof v === 'string' && v.trim().length > 0;
}

function checkNumber(ctx, value, fieldPath, { min = -Infinity, max = Infinity, allowExpression = true, strict = true } = {}) {
  if (allowExpression && typeof value === 'string') {
    if (isExpressionLike(value)) {
      const molang = validateMolang(value);
      for (const e of molang.errors) {
        ctx.add(finding('error', 'INVALID_MOLANG', `Molang syntax error in ${fieldPath}: ${e.message}`, { path: fieldPath }));
      }
      for (const w of molang.warnings) {
        ctx.add(finding('warning', w.code, `${w.message} (in ${fieldPath})`, { path: fieldPath }));
      }
      return;
    }
  }
  if (typeof value === 'string') {
    ctx.add(finding(strict ? 'error' : 'warning', 'INVALID_NUMBER', `${fieldPath} must be a number or Molang expression, got string ${JSON.stringify(value)}`, { path: fieldPath }));
    return;
  }
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    ctx.add(finding('error', 'INVALID_NUMBER', `${fieldPath} must be a finite number, got ${JSON.stringify(value)}`, { path: fieldPath }));
    return;
  }
  if (value < min || value > max) {
    ctx.add(finding('error', 'INVALID_NUMBER_RANGE', `${fieldPath} must be within [${min}, ${max}], got ${value}`, { path: fieldPath }));
  }
}

function checkVec(ctx, value, fieldPath, length) {
  if (!Array.isArray(value)) {
    ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath} must be an array of ${length} values`, { path: fieldPath }));
    return;
  }
  if (value.length !== length) {
    ctx.add(finding('error', 'INVALID_VECTOR_LENGTH', `${fieldPath} must have exactly ${length} components, got ${value.length}`, { path: fieldPath }));
    return;
  }
  value.forEach((component, i) => {
    if (typeof component === 'number') {
      if (!Number.isFinite(component)) {
        ctx.add(finding('error', 'INVALID_NUMBER', `${fieldPath}[${i}] must be finite`, { path: `${fieldPath}[${i}]` }));
      }
    } else if (typeof component !== 'string') {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}[${i}] must be a number or Molang expression`, { path: `${fieldPath}[${i}]` }));
    }
  });
}

function checkColor(ctx, value, fieldPath) {
  if (Array.isArray(value)) {
    if (value.length !== 3 && value.length !== 4) {
      ctx.add(finding('error', 'INVALID_COLOR', `${fieldPath} color array must have 3 or 4 components, got ${value.length}`, { path: fieldPath }));
      return;
    }
    value.forEach((c, i) => {
      if (typeof c !== 'number' || !Number.isFinite(c) || c < 0 || c > 1) {
        ctx.add(finding('error', 'INVALID_NUMBER_RANGE', `${fieldPath}[${i}] color components must be numbers in [0, 1]`, { path: `${fieldPath}[${i}]` }));
      }
    });
    return;
  }
  if (isPlainObject(value)) {
    if (typeof value.interpolant !== 'string') {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}.interpolant must be a string`, { path: `${fieldPath}.interpolant` }));
    }
    if (!isPlainObject(value.gradient)) {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}.gradient must be an object mapping stops to colors`, { path: `${fieldPath}.gradient` }));
    }
    return;
  }
  ctx.add(finding('error', 'INVALID_COLOR', `${fieldPath} must be an [r,g,b,a] array or a {interpolant, gradient} object`, { path: fieldPath }));
}

function checkFieldByType(ctx, value, field, fieldPath) {
  const t = field.type;
  if (t === 'boolean') {
    if (typeof value !== 'boolean') ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath} must be a boolean`, { path: fieldPath }));
    return;
  }
  if (t === 'string' || t === 'identifier') {
    if (typeof value !== 'string' || value.length === 0) ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath} must be a non-empty string`, { path: fieldPath }));
    if (t === 'identifier' && typeof value === 'string' && !IDENTIFIER_RE.test(value)) {
      ctx.add(finding('error', 'INVALID_IDENTIFIER', `${fieldPath} is not a valid namespaced identifier: ${value}`, { path: fieldPath }));
    }
    return;
  }
  if (t === 'expression') {
    if (typeof value !== 'string') {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath} must be a Molang expression string`, { path: fieldPath }));
    } else {
      const molang = validateMolang(value);
      for (const e of molang.errors) ctx.add(finding('error', 'INVALID_MOLANG', `${fieldPath}: ${e.message}`, { path: fieldPath }));
      for (const w of molang.warnings) ctx.add(finding('warning', w.code, `${w.message} (in ${fieldPath})`, { path: fieldPath }));
    }
    return;
  }
  if (t === 'vec3') return checkVec(ctx, value, fieldPath, 3);
  if (t === 'vec2') return checkVec(ctx, value, fieldPath, 2);
  if (t === 'color') return checkColor(ctx, value, fieldPath);
  if (t === 'number') return checkNumber(ctx, value, fieldPath, { allowExpression: false, min: field.min });
  if (t === 'number|expression') return checkNumber(ctx, value, fieldPath, { allowExpression: true, min: field.min });
  if (t === 'identifier[]') {
    if (!Array.isArray(value)) {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath} must be an array of block identifiers`, { path: fieldPath }));
      return;
    }
    for (const item of value) {
      if (typeof item !== 'string' || !IDENTIFIER_RE.test(item)) {
        ctx.add(finding('error', 'INVALID_IDENTIFIER', `${fieldPath} contains invalid block identifier ${JSON.stringify(item)}`, { path: fieldPath }));
      }
    }
    return;
  }
  if (t === 'object' || t === 'array') return; // shape checked by component-specific rules
}

/** Component-specific deep checks beyond generic field typing. */
function checkComponentDeep(ctx, id, value, fieldPath) {
  if (!isPlainObject(value)) {
    // bare-value components (e.g. particle_initial_speed) carry the value directly
    if (id === 'minecraft:particle_initial_speed') {
      checkNumber(ctx, value, fieldPath, { min: 0 });
      return;
    }
    ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath} must be an object`, { path: fieldPath }));
    return;
  }
  switch (id) {
    case 'minecraft:particle_appearance_billboard': {
      const uv = value.uv;
      if (uv !== undefined) {
        if (!isPlainObject(uv)) {
          ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}.uv must be an object`, { path: `${fieldPath}.uv` }));
        } else {
          const uvPath = `${fieldPath}.uv`;
          if (uv.texture_width !== undefined) checkNumber(ctx, uv.texture_width, `${uvPath}.texture_width`, { min: 1, allowExpression: false });
          if (uv.texture_height !== undefined) checkNumber(ctx, uv.texture_height, `${uvPath}.texture_height`, { min: 1, allowExpression: false });
          if (uv.uv !== undefined) checkVec(ctx, uv.uv, `${uvPath}.uv`, 2);
          if (uv.uv_size !== undefined) checkVec(ctx, uv.uv_size, `${uvPath}.uv_size`, 2);
          const flip = uv.flipbook;
          if (flip !== undefined) {
            if (!isPlainObject(flip)) {
              ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${uvPath}.flipbook must be an object`, { path: `${uvPath}.flipbook` }));
            } else {
              const fp = `${uvPath}.flipbook`;
              if (flip.base_UV !== undefined) checkVec(ctx, flip.base_UV, `${fp}.base_UV`, 2);
              if (flip.size_UV !== undefined) checkVec(ctx, flip.size_UV, `${fp}.size_UV`, 2);
              if (flip.step_UV !== undefined) checkVec(ctx, flip.step_UV, `${fp}.step_UV`, 2);
              if (flip.max_frame !== undefined) checkNumber(ctx, flip.max_frame, `${fp}.max_frame`, { min: 0, allowExpression: false });
              if (flip.stretch_to_lifetime !== undefined && typeof flip.stretch_to_lifetime !== 'boolean') {
                ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fp}.stretch_to_lifetime must be a boolean`, { path: `${fp}.stretch_to_lifetime` }));
              }
            }
          }
        }
      }
      const dir = value.direction;
      if (dir !== undefined) {
        if (!isPlainObject(dir)) {
          ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}.direction must be an object`, { path: `${fieldPath}.direction` }));
        } else {
          if (dir.mode !== undefined && typeof dir.mode !== 'string') {
            ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}.direction.mode must be a string`, { path: `${fieldPath}.direction.mode` }));
          }
          if (dir.custom_direction !== undefined) checkVec(ctx, dir.custom_direction, `${fieldPath}.direction.custom_direction`, 3);
        }
      }
      break;
    }
    case 'minecraft:particle_appearance_tinting': {
      if (value.color === undefined) {
        ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${fieldPath}.color is required`, { path: `${fieldPath}.color` }));
      } else {
        checkColor(ctx, value.color, `${fieldPath}.color`);
      }
      break;
    }
    case 'minecraft:particle_initial_spin': {
      if (value.rotation_rate === undefined && value.rotation === undefined) {
        ctx.add(finding('warning', 'MISSING_FIELD', `${fieldPath} should set at least one of rotation_rate or rotation`, { path: fieldPath }));
      }
      if (value.rotation_rate !== undefined) checkNumber(ctx, value.rotation_rate, `${fieldPath}.rotation_rate`, { allowExpression: true });
      if (value.rotation !== undefined) checkNumber(ctx, value.rotation, `${fieldPath}.rotation`, { allowExpression: true });
      break;
    }
    default:
      break;
  }
}

/**
 * Validate one canonical particle document.
 * opts: { textureRoot: string|null } - project dir used to check texture existence.
 * Returns { errors, warnings, ok }.
 */
export function validateEffect(effect, { textureRoot = null } = {}) {
  const ctx = {
    items: [],
    add(f) {
      this.items.push(f);
    },
  };

  if (!SUPPORTED_FORMAT_VERSIONS.includes(effect.format_version)) {
    ctx.add(finding('error', 'UNSUPPORTED_FORMAT_VERSION', `unsupported format_version ${effect.format_version}`, { path: '$.format_version' }));
  }

  // --- description ---
  const desc = effect.description;
  const identifier = desc.identifier;
  if (identifier === undefined) {
    ctx.add(finding('error', 'MISSING_IDENTIFIER', "'particle_effect.description.identifier' is required", { path: '$.particle_effect.description.identifier' }));
  } else if (typeof identifier !== 'string' || !IDENTIFIER_RE.test(identifier)) {
    ctx.add(finding('error', 'INVALID_IDENTIFIER', `identifier ${JSON.stringify(identifier)} is not a valid namespaced identifier (ns:path)`, { path: '$.particle_effect.description.identifier' }));
  } else {
    const ns = identifier.split(':')[0];
    if (ns === 'minecraft') {
      ctx.add(finding('warning', 'RESERVED_NAMESPACE', `identifier uses the reserved 'minecraft:' namespace; custom effects should use a custom namespace`, { path: '$.particle_effect.description.identifier' }));
    }
  }

  const render = desc.basic_render_parameters;
  if (render === undefined || render === null) {
    ctx.add(finding('error', 'MISSING_RENDER_PARAMETERS', "'particle_effect.description.basic_render_parameters' is required", { path: '$.particle_effect.description.basic_render_parameters' }));
  } else if (!isPlainObject(render)) {
    ctx.add(finding('error', 'INVALID_FIELD_TYPE', "'basic_render_parameters' must be an object", { path: '$.particle_effect.description.basic_render_parameters' }));
  } else {
    if (typeof render.material !== 'string' || render.material.length === 0) {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', "'basic_render_parameters.material' must be a non-empty string", { path: '$.particle_effect.description.basic_render_parameters.material' }));
    } else if (!KNOWN_MATERIALS.includes(render.material)) {
      ctx.add(finding('warning', 'UNKNOWN_MATERIAL', `material ${JSON.stringify(render.material)} is not in the known material list ${KNOWN_MATERIALS.join(', ')}`, { path: '$.particle_effect.description.basic_render_parameters.material' }));
    }
    const texture = render.texture;
    if (typeof texture !== 'string' || texture.length === 0) {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', "'basic_render_parameters.texture' must be a non-empty string", { path: '$.particle_effect.description.basic_render_parameters.texture' }));
    } else {
      for (const f of checkTexturePath(ctx, texture, '$.particle_effect.description.basic_render_parameters.texture')) {
        if (f.severity !== 'info') ctx.add(f);
      }
    }
  }

  // --- components ---
  const components = effect.components ?? {};
  const presentGroups = new Set();
  for (const [id, value] of Object.entries(components)) {
    const compPath = `$.particle_effect.components.${id}`;
    if (!IDENTIFIER_RE.test(id)) {
      ctx.add(finding('error', 'INVALID_COMPONENT_ID', `component key ${JSON.stringify(id)} is not a valid namespaced identifier`, { path: compPath }));
      continue;
    }
    const schema = getComponentSchema(id);
    if (!schema) {
      ctx.add(finding('warning', 'UNKNOWN_COMPONENT', `component ${id} is not in the registry; it will be preserved as-is`, { path: compPath }));
      continue;
    }
    if (schema.conflictGroup) presentGroups.add(schema.conflictGroup);
    if (schema.valueType === 'number|expression') {
      checkNumber(ctx, value, compPath, { min: 0 });
      continue;
    }
    if (schema.valueType === 'identifier[]') {
      if (!Array.isArray(value)) {
        ctx.add(finding('error', 'INVALID_FIELD_TYPE', `${compPath} must be an array of block identifiers`, { path: compPath }));
      } else {
        for (const item of value) {
          if (typeof item !== 'string' || !IDENTIFIER_RE.test(item)) {
            ctx.add(finding('error', 'INVALID_IDENTIFIER', `${compPath} contains invalid block identifier ${JSON.stringify(item)}`, { path: compPath }));
          }
        }
      }
      continue;
    }
    if (!isPlainObject(value)) {
      ctx.add(finding('error', 'INVALID_FIELD_TYPE', `component ${id} must be an object`, { path: compPath }));
      continue;
    }
    for (const field of schema.fields) {
      const value2 = value[field.name];
      const fieldPath = `${compPath}.${field.name}`;
      if (value2 === undefined) {
        if (field.required) {
          ctx.add(finding('error', 'MISSING_FIELD', `component ${id} requires field '${field.name}'`, { path: fieldPath }));
        }
        continue;
      }
      if (field.enum && !field.enum.includes(value2)) {
        ctx.add(finding('error', 'INVALID_ENUM', `${fieldPath} must be one of ${field.enum.join(', ')}, got ${JSON.stringify(value2)}`, { path: fieldPath }));
      }
      checkFieldByType(ctx, value2, field, fieldPath);
    }
    checkComponentDeep(ctx, id, value, compPath);
  }

  // conflict groups: exactly one member per group
  for (const group of ['rate', 'emitter_lifetime', 'particle_lifetime', 'shape']) {
    if (presentGroups.has(group)) continue;
    const groupComponents = group === 'rate'
      ? ['minecraft:emitter_rate_instant', 'minecraft:emitter_rate_steady', 'minecraft:emitter_rate_manual']
      : group === 'emitter_lifetime'
        ? ['minecraft:emitter_lifetime_once', 'minecraft:emitter_lifetime_looping', 'minecraft:emitter_lifetime_expression']
        : group === 'particle_lifetime'
          ? ['minecraft:particle_lifetime_expression', 'minecraft:particle_lifetime_constant', 'minecraft:particle_lifetime_events']
          : ['minecraft:emitter_shape_point', 'minecraft:emitter_shape_box', 'minecraft:emitter_shape_sphere', 'minecraft:emitter_shape_disc', 'minecraft:emitter_shape_custom'];
    ctx.add(finding('error', 'MISSING_COMPONENT_GROUP', `no ${group} component present; add one of: ${groupComponents.join(', ')}`, { path: '$.particle_effect.components' }));
  }

  // events shape (best-effort)
  const events = effect.events;
  if (events !== undefined && events !== null) {
    if (!isPlainObject(events)) {
      ctx.add(finding('error', 'INVALID_EVENTS', "'particle_effect.events' must be an object", { path: '$.particle_effect.events' }));
    } else {
      for (const [name, def] of Object.entries(events)) {
        if (!isPlainObject(def)) {
          ctx.add(finding('error', 'INVALID_EVENTS', `event ${name} must be an object`, { path: `$.particle_effect.events.${name}` }));
          continue;
        }
        if (def.randomize !== undefined) {
          if (!Array.isArray(def.randomize)) {
            ctx.add(finding('error', 'INVALID_EVENTS', `event ${name}.randomize must be an array`, { path: `$.particle_effect.events.${name}.randomize` }));
          }
        }
      }
    }
  }

  const errors = ctx.items.filter((f) => f.severity === 'error');
  const warnings = ctx.items.filter((f) => f.severity === 'warning');
  return { ok: errors.length === 0, errors, warnings, findings: ctx.items };
}

function checkTexturePath(ctx, texture, fieldPath) {
  const out = [];
  try {
    assertSafeRelativePath(texture, { what: 'texture path' });
  } catch (err) {
    out.push(finding('error', 'UNSAFE_TEXTURE_PATH', `${err.message}`, { path: fieldPath }));
    return out;
  }
  if (!texture.startsWith('textures/')) {
    out.push(finding('warning', 'TEXTURE_PATH_CONVENTION', `texture ${JSON.stringify(texture)} does not start with 'textures/' (Bedrock convention)`, { path: fieldPath }));
  }
  return out;
}

/** Check that a texture file exists under textureRoot (if textureRoot given). */
export async function checkTextureExistence(ctx, effect, textureRoot) {
  if (!textureRoot) return;
  const texture = effect.description.basic_render_parameters?.texture;
  if (typeof texture !== 'string' || texture.length === 0) return;
  try {
    assertSafeRelativePath(texture, { what: 'texture path' });
  } catch {
    return; // already reported as unsafe
  }
  const fs = await import('node:fs/promises');
  const abs = path.join(textureRoot, texture);
  try {
    await fs.access(abs);
  } catch {
    ctx.add(finding('error', 'MISSING_TEXTURE_FILE', `texture file not found: ${texture}`, { path: '$.particle_effect.description.basic_render_parameters.texture' }));
  }
}

/** Validate a resource-pack manifest object (best-effort schema check). */
export function validateManifest(manifest, { source = 'manifest.json' } = {}) {
  const ctx = {
    items: [],
    add(f) {
      this.items.push(f);
    },
  };
  if (!isPlainObject(manifest)) {
    ctx.add(finding('error', 'INVALID_MANIFEST', `${source} must be a JSON object`));
    return ctx.items;
  }
  if (typeof manifest.format_version !== 'number') {
    ctx.add(finding('error', 'INVALID_MANIFEST', `${source}.format_version must be a number`));
  }
  const header = manifest.header;
  if (!isPlainObject(header)) {
    ctx.add(finding('error', 'INVALID_MANIFEST', `${source}.header must be an object`));
  } else {
    if (typeof header.name !== 'string' || header.name.length === 0) {
      ctx.add(finding('error', 'INVALID_MANIFEST', `${source}.header.name must be a non-empty string`));
    }
    if (typeof header.type !== 'string' || header.type.length === 0) {
      ctx.add(finding('error', 'INVALID_MANIFEST', `${source}.header.type must be a non-empty string`));
    }
    if (header.version !== undefined && !Array.isArray(header.version)) {
      ctx.add(finding('error', 'INVALID_MANIFEST', `${source}.header.version must be an array`));
    }
  }
  return ctx.items;
}
