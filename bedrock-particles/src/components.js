// Component registry and typed component operations.
//
// Component schemas are derived from the official Bedrock component set as
// exercised by the Snowstorm reference examples (used as a schema reference
// only; no code or assets are taken from it). Field confidence:
//   - "verified": observed in reference examples / official component list
//   - "best-effort": documented component whose exact field set could not be
//     verified against an in-game fixture here; unknown fields are never
//     rejected, only warned about
//
// Unknown components are never rejected by the registry: they pass through
// generic add/remove/set operations and survive round trips.

export const CATEGORY_RATE = 'emitter_rate';
export const CATEGORY_LIFETIME_EMITTER = 'emitter_lifetime';
export const CATEGORY_SHAPE = 'emitter_shape';
export const CATEGORY_LIFETIME_PARTICLE = 'particle_lifetime';
export const CATEGORY_MOTION = 'particle_motion';
export const CATEGORY_APPEARANCE = 'particle_appearance';
export const CATEGORY_OTHER = 'other';

/**
 * Registry entry shape:
 * {
 *   id, category, summary, confidence,
 *   valueType: 'object' | 'number|expression' | 'identifier[]' | undefined,
 *   fields: [{ name, type, required, enum?, description? }],
 *   conflictGroup?: string,   // exactly one component from the group may exist
 * }
 */
export const COMPONENT_REGISTRY = [
  // --- emitter rate (conflictGroup: rate; exactly one) --------------------
  {
    id: 'minecraft:emitter_rate_instant',
    category: CATEGORY_RATE,
    conflictGroup: 'rate',
    summary: 'Spawn a fixed batch of particles immediately when the emitter activates.',
    confidence: 'verified',
    fields: [
      { name: 'num_particles', type: 'number|expression', required: true, min: 0, description: 'Number of particles spawned at once.' },
    ],
  },
  {
    id: 'minecraft:emitter_rate_steady',
    category: CATEGORY_RATE,
    conflictGroup: 'rate',
    summary: 'Spawn particles continuously at a steady rate.',
    confidence: 'verified',
    fields: [
      { name: 'spawn_rate', type: 'number|expression', required: true, min: 0, description: 'Particles spawned per second.' },
      { name: 'max_particles', type: 'number', required: false, min: 0, description: 'Maximum concurrent particles (0 = no explicit cap).' },
    ],
  },
  {
    id: 'minecraft:emitter_rate_manual',
    category: CATEGORY_RATE,
    conflictGroup: 'rate',
    summary: 'Control the spawn rate through a Molang expression.',
    confidence: 'best-effort',
    fields: [
      { name: 'spawn_rate_expression', type: 'expression', required: true, description: 'Molang expression returning particles per second.' },
    ],
  },
  // --- emitter lifetime (conflictGroup: emitter_lifetime; exactly one) -----
  {
    id: 'minecraft:emitter_lifetime_once',
    category: CATEGORY_LIFETIME_EMITTER,
    conflictGroup: 'emitter_lifetime',
    summary: 'The emitter activates once and then stops.',
    confidence: 'verified',
    fields: [
      { name: 'active_time', type: 'number', required: false, min: 0, description: 'Time the emitter stays active (seconds).' },
    ],
  },
  {
    id: 'minecraft:emitter_lifetime_looping',
    category: CATEGORY_LIFETIME_EMITTER,
    conflictGroup: 'emitter_lifetime',
    summary: 'The emitter activates repeatedly for a fixed active time.',
    confidence: 'verified',
    fields: [
      { name: 'active_time', type: 'number', required: true, min: 0, description: 'Duration of each active cycle (seconds).' },
      { name: 'delay_time', type: 'number', required: false, min: 0, description: 'Pause between cycles (seconds).' },
    ],
  },
  {
    id: 'minecraft:emitter_lifetime_expression',
    category: CATEGORY_LIFETIME_EMITTER,
    conflictGroup: 'emitter_lifetime',
    summary: 'The emitter activates based on a Molang expression.',
    confidence: 'verified',
    fields: [
      { name: 'activation_expression', type: 'expression', required: true, description: 'Molang expression that returns the activation time in seconds.' },
    ],
  },
  // --- emitter shape (conflictGroup: shape; exactly one) ------------------
  {
    id: 'minecraft:emitter_shape_point',
    category: CATEGORY_SHAPE,
    conflictGroup: 'shape',
    summary: 'Particles spawn from a single point.',
    confidence: 'verified',
    fields: [
      { name: 'offset', type: 'vec3', required: false, description: 'Emitter offset [x, y, z] from entity position.' },
      { name: 'surface_only', type: 'boolean', required: false, description: 'Only spawn on block surfaces.' },
    ],
  },
  {
    id: 'minecraft:emitter_shape_box',
    category: CATEGORY_SHAPE,
    conflictGroup: 'shape',
    summary: 'Particles spawn throughout a box volume.',
    confidence: 'verified',
    fields: [
      { name: 'offset', type: 'vec3', required: false, description: 'Box center offset [x, y, z].' },
      { name: 'half_dimensions', type: 'vec3', required: false, description: 'Half extents [x, y, z] of the box.' },
      { name: 'direction', type: 'vec3', required: false, description: 'Initial emission direction per particle [x, y, z].' },
      { name: 'surface_only', type: 'boolean', required: false, description: 'Only spawn on block surfaces.' },
    ],
  },
  {
    id: 'minecraft:emitter_shape_sphere',
    category: CATEGORY_SHAPE,
    conflictGroup: 'shape',
    summary: 'Particles spawn throughout a sphere volume.',
    confidence: 'best-effort',
    fields: [
      { name: 'offset', type: 'vec3', required: false, description: 'Sphere center offset [x, y, z].' },
      { name: 'radius', type: 'number', required: false, min: 0, description: 'Sphere radius in meters.' },
      { name: 'direction', type: 'vec3', required: false, description: 'Initial emission direction [x, y, z].' },
      { name: 'surface_only', type: 'boolean', required: false, description: 'Only spawn on block surfaces.' },
    ],
  },
  {
    id: 'minecraft:emitter_shape_disc',
    category: CATEGORY_SHAPE,
    conflictGroup: 'shape',
    summary: 'Particles spawn on a disc (circle) region.',
    confidence: 'verified',
    fields: [
      { name: 'offset', type: 'vec3', required: false, description: 'Disc center offset [x, y, z].' },
      { name: 'radius', type: 'number', required: false, min: 0, description: 'Disc radius in meters.' },
      { name: 'plane_normal', type: 'vec3', required: false, description: 'Normal vector of the disc plane [x, y, z].' },
      { name: 'surface_only', type: 'boolean', required: false, description: 'Only spawn on block surfaces.' },
      { name: 'direction', type: 'string', required: false, description: 'Emission direction, e.g. "outwards".' },
    ],
  },
  {
    id: 'minecraft:emitter_shape_custom',
    category: CATEGORY_SHAPE,
    conflictGroup: 'shape',
    summary: 'Custom emitter shape; fields are preserved generically.',
    confidence: 'best-effort',
    fields: [],
  },
  // --- emitter helpers ---------------------------------------------------
  {
    id: 'minecraft:emitter_local_space',
    category: CATEGORY_OTHER,
    summary: 'Position/rotation of the emitter is relative to the spawning entity.',
    confidence: 'verified',
    fields: [
      { name: 'position', type: 'boolean', required: false },
      { name: 'rotation', type: 'boolean', required: false },
    ],
  },
  {
    id: 'minecraft:emitter_initialization',
    category: CATEGORY_OTHER,
    summary: 'Runs a Molang assignment block when the emitter is created.',
    confidence: 'verified',
    fields: [
      { name: 'creation_expression', type: 'expression', required: true, description: 'Molang assignment expression.' },
    ],
  },
  // --- particle lifetime (conflictGroup: particle_lifetime; exactly one) --
  {
    id: 'minecraft:particle_lifetime_expression',
    category: CATEGORY_LIFETIME_PARTICLE,
    conflictGroup: 'particle_lifetime',
    summary: 'Particle lifetime is a Molang expression.',
    confidence: 'verified',
    fields: [
      { name: 'max_lifetime', type: 'number|expression', required: true, min: 0, description: 'Maximum particle lifetime in seconds.' },
    ],
  },
  {
    id: 'minecraft:particle_lifetime_constant',
    category: CATEGORY_LIFETIME_PARTICLE,
    conflictGroup: 'particle_lifetime',
    summary: 'Particles live for a constant duration.',
    confidence: 'verified',
    fields: [
      { name: 'lifetime', type: 'number', required: true, min: 0, description: 'Constant particle lifetime in seconds.' },
    ],
  },
  {
    id: 'minecraft:particle_lifetime_events',
    category: CATEGORY_LIFETIME_PARTICLE,
    conflictGroup: 'particle_lifetime',
    summary: 'Trigger an effect event when the particle expires.',
    confidence: 'verified',
    fields: [
      { name: 'expiration_event', type: 'string', required: true, description: 'Name of the event defined in particle_effect.events.' },
    ],
  },
  // --- particle motion -----------------------------------------------------
  {
    id: 'minecraft:particle_motion_dynamic',
    category: CATEGORY_MOTION,
    summary: 'Velocity changes over time via linear acceleration and drag.',
    confidence: 'verified',
    fields: [
      { name: 'linear_acceleration', type: 'vec3', required: false, description: 'Acceleration [x, y, z] in m/s^2.' },
      { name: 'linear_drag_coefficient', type: 'number', required: false, description: 'Drag coefficient slowing particles.' },
    ],
  },
  {
    id: 'minecraft:particle_motion_linear',
    category: CATEGORY_MOTION,
    summary: 'Constant velocity motion.',
    confidence: 'best-effort',
    fields: [
      { name: 'linear_velocity', type: 'vec3', required: false, description: 'Constant velocity [x, y, z] in m/s.' },
    ],
  },
  {
    id: 'minecraft:particle_motion_collision',
    category: CATEGORY_MOTION,
    summary: 'Particles collide with the world and can expire on contact.',
    confidence: 'verified',
    fields: [
      { name: 'collision_drag', type: 'number', required: false, min: 0 },
      { name: 'coefficient_of_restitution', type: 'number', required: false, min: 0 },
      { name: 'collision_radius', type: 'number', required: false, min: 0 },
      { name: 'expire_on_contact', type: 'boolean', required: false },
    ],
  },
  // --- particle appearance -------------------------------------------------
  {
    id: 'minecraft:particle_appearance_billboard',
    category: CATEGORY_APPEARANCE,
    summary: 'Renders particles as billboards with size, facing mode and UV data.',
    confidence: 'verified',
    fields: [
      { name: 'size', type: 'vec2', required: true, description: 'Particle size [width, height].' },
      { name: 'facing_camera_mode', type: 'string', required: false, enum: ['rotate_xyz', 'lookat_xyz', 'lookat_y', 'direction_x', 'direction_y', 'direction_z'], description: 'How the particle faces the camera.' },
      { name: 'direction', type: 'object', required: false, description: 'Custom direction object {mode, custom_direction}.' },
      { name: 'uv', type: 'object', required: false, description: 'UV data {texture_width, texture_height, uv, uv_size, flipbook}.' },
    ],
  },
  {
    id: 'minecraft:particle_appearance_tinting',
    category: CATEGORY_APPEARANCE,
    summary: 'Tints particles with a color or a color gradient.',
    confidence: 'verified',
    fields: [
      { name: 'color', type: 'color', required: true, description: '[r, g, b, a] array or {interpolant, gradient} object.' },
    ],
  },
  {
    id: 'minecraft:particle_appearance_disc',
    category: CATEGORY_APPEARANCE,
    summary: 'Renders particles as discs.',
    confidence: 'best-effort',
    fields: [
      { name: 'radius', type: 'number', required: false, min: 0 },
      { name: 'thickness', type: 'number', required: false, min: 0 },
    ],
  },
  // --- other particle components -------------------------------------------
  {
    id: 'minecraft:particle_initial_speed',
    category: CATEGORY_OTHER,
    valueType: 'number|expression',
    summary: 'Initial particle speed in m/s. Bare value: number or Molang expression string.',
    confidence: 'verified',
    fields: [],
  },
  {
    id: 'minecraft:particle_initial_spin',
    category: CATEGORY_OTHER,
    summary: 'Initial particle spin.',
    confidence: 'verified',
    fields: [
      { name: 'rotation_rate', type: 'number|expression', required: false },
      { name: 'rotation', type: 'number|expression', required: false },
    ],
  },
  {
    id: 'minecraft:particle_expire_if_not_in_blocks',
    category: CATEGORY_OTHER,
    valueType: 'identifier[]',
    summary: 'Particles expire when not inside one of the given block identifiers.',
    confidence: 'verified',
    fields: [],
  },
];

const BY_ID = new Map(COMPONENT_REGISTRY.map((c) => [c.id, c]));

export function getComponentSchema(id) {
  return BY_ID.get(id);
}

export function isKnownComponent(id) {
  return BY_ID.has(id);
}

export function componentsInGroup(group) {
  return COMPONENT_REGISTRY.filter((c) => c.conflictGroup === group).map((c) => c.id);
}

export function componentsByCategory(category) {
  return COMPONENT_REGISTRY.filter((c) => c.category === category).map((c) => c.id);
}

export function removeComponentsInGroup(effect, group) {
  const removed = [];
  for (const id of componentsInGroup(group)) {
    if (Object.prototype.hasOwnProperty.call(effect.components, id)) {
      delete effect.components[id];
      removed.push(id);
    }
  }
  return removed;
}

// --- Vec helpers ----------------------------------------------------------

/** Coerce "x,y,z" strings, arrays, or scalars into an array of numbers/expressions. */
export function coerceVec(input, length, { what = 'vector' } = {}) {
  let parts;
  if (typeof input === 'number' || typeof input === 'string') {
    parts = String(input).split(',').map((s) => s.trim());
  } else if (Array.isArray(input)) {
    parts = input;
  } else {
    throw new TypeError(`${what} must be a number, "x,y,z" string, or array`);
  }
  if (parts.length !== length) {
    throw new TypeError(`${what} must have exactly ${length} components, got ${parts.length}`);
  }
  return parts.map((part) => {
    if (typeof part === 'string' && part.trim() !== '' && Number.isFinite(Number(part))) {
      return Number(part);
    }
    return part;
  });
}

// --- Typed operations -----------------------------------------------------

/**
 * Set emitter rate. Exactly one of {mode} instant/steady/manual.
 * Replaces any existing rate component.
 */
export function setEmitterRate(effect, {
  mode,
  num_particles,
  spawn_rate,
  max_particles,
  spawn_rate_expression,
}) {
  removeComponentsInGroup(effect, 'rate');
  let id;
  let value;
  if (mode === 'instant') {
    id = 'minecraft:emitter_rate_instant';
    value = { num_particles: required(num_particles, 'num_particles') };
  } else if (mode === 'steady') {
    id = 'minecraft:emitter_rate_steady';
    value = { spawn_rate: required(spawn_rate, 'spawn_rate') };
    if (max_particles !== undefined) value.max_particles = max_particles;
  } else if (mode === 'manual') {
    id = 'minecraft:emitter_rate_manual';
    value = { spawn_rate_expression: required(spawn_rate_expression, 'spawn_rate_expression') };
  } else {
    throw new TypeError(`invalid emitter rate mode ${JSON.stringify(mode)} (expected instant, steady or manual)`);
  }
  effect.components[id] = value;
  return { component: id, value };
}

export function setEmitterLifetime(effect, {
  mode,
  active_time,
  delay_time,
  activation_expression,
}) {
  removeComponentsInGroup(effect, 'emitter_lifetime');
  let id;
  let value;
  if (mode === 'once') {
    id = 'minecraft:emitter_lifetime_once';
    value = {};
    if (active_time !== undefined) value.active_time = active_time;
  } else if (mode === 'looping') {
    id = 'minecraft:emitter_lifetime_looping';
    value = { active_time: required(active_time, 'active_time') };
    if (delay_time !== undefined) value.delay_time = delay_time;
  } else if (mode === 'expression') {
    id = 'minecraft:emitter_lifetime_expression';
    value = { activation_expression: required(activation_expression, 'activation_expression') };
  } else {
    throw new TypeError(`invalid emitter lifetime mode ${JSON.stringify(mode)} (expected once, looping or expression)`);
  }
  effect.components[id] = value;
  return { component: id, value };
}

export function setEmitterShape(effect, {
  shape,
  offset,
  radius,
  half_dimensions,
  direction,
  surface_only,
  plane_normal,
  custom,
}) {
  removeComponentsInGroup(effect, 'shape');
  let id;
  let value;
  if (shape === 'point') {
    id = 'minecraft:emitter_shape_point';
    value = {};
  } else if (shape === 'box') {
    id = 'minecraft:emitter_shape_box';
    value = {};
  } else if (shape === 'sphere') {
    id = 'minecraft:emitter_shape_sphere';
    value = {};
  } else if (shape === 'disc') {
    id = 'minecraft:emitter_shape_disc';
    value = {};
  } else if (shape === 'custom') {
    id = 'minecraft:emitter_shape_custom';
    value = custom ?? {};
  } else {
    throw new TypeError(`invalid emitter shape ${JSON.stringify(shape)} (expected point, sphere, box, disc or custom)`);
  }
  if (offset !== undefined) value.offset = coerceVec(offset, 3, { what: 'offset' });
  if (radius !== undefined) value.radius = radius;
  if (half_dimensions !== undefined) value.half_dimensions = coerceVec(half_dimensions, 3, { what: 'half_dimensions' });
  if (direction !== undefined) {
    value.direction = typeof direction === 'string' && !direction.includes(',') ? direction : coerceVec(direction, 3, { what: 'direction' });
  }
  if (plane_normal !== undefined) value.plane_normal = coerceVec(plane_normal, 3, { what: 'plane_normal' });
  if (surface_only !== undefined) value.surface_only = surface_only;
  effect.components[id] = value;
  return { component: id, value };
}

export function setParticleLifetime(effect, {
  mode,
  max_lifetime,
  lifetime,
  expiration_event,
}) {
  removeComponentsInGroup(effect, 'particle_lifetime');
  let id;
  let value;
  if (mode === 'expression') {
    id = 'minecraft:particle_lifetime_expression';
    value = { max_lifetime: required(max_lifetime, 'max_lifetime') };
  } else if (mode === 'constant') {
    id = 'minecraft:particle_lifetime_constant';
    value = { lifetime: required(lifetime, 'lifetime') };
  } else if (mode === 'events') {
    id = 'minecraft:particle_lifetime_events';
    value = { expiration_event: required(expiration_event, 'expiration_event') };
  } else {
    throw new TypeError(`invalid particle lifetime mode ${JSON.stringify(mode)} (expected expression, constant or events)`);
  }
  effect.components[id] = value;
  return { component: id, value };
}

export function setInitialSpeed(effect, value) {
  effect.components['minecraft:particle_initial_speed'] = value;
  return { component: 'minecraft:particle_initial_speed', value };
}

export function setDynamicMotion(effect, {
  linear_acceleration,
  linear_drag_coefficient,
}) {
  const existing = effect.components['minecraft:particle_motion_dynamic'];
  const value = existing && typeof existing === 'object' && !Array.isArray(existing) ? { ...existing } : {};
  if (linear_acceleration !== undefined) value.linear_acceleration = coerceVec(linear_acceleration, 3, { what: 'linear_acceleration' });
  if (linear_drag_coefficient !== undefined) value.linear_drag_coefficient = linear_drag_coefficient;
  effect.components['minecraft:particle_motion_dynamic'] = value;
  return { component: 'minecraft:particle_motion_dynamic', value };
}

/** Create or update the billboard component's size [width, height]. */
export function setBillboardSize(effect, size) {
  const existing = effect.components['minecraft:particle_appearance_billboard'];
  const value = existing && typeof existing === 'object' && !Array.isArray(existing) ? { ...existing } : {};
  value.size = coerceVec(size, 2, { what: 'size' });
  effect.components['minecraft:particle_appearance_billboard'] = value;
  return { component: 'minecraft:particle_appearance_billboard', value };
}

/** Create or update billboard facing mode and optional custom direction. */
export function setBillboardFacing(effect, mode, { customDirection } = {}) {
  const existing = effect.components['minecraft:particle_appearance_billboard'];
  const value = existing && typeof existing === 'object' && !Array.isArray(existing) ? { ...existing } : {};
  value.facing_camera_mode = mode;
  if (customDirection !== undefined) {
    value.direction = { mode: 'custom', custom_direction: coerceVec(customDirection, 3, { what: 'custom_direction' }) };
  }
  effect.components['minecraft:particle_appearance_billboard'] = value;
  return { component: 'minecraft:particle_appearance_billboard', value };
}

/** Create or update billboard UV data (uv region, size, texture size, flipbook). */
export function setBillboardUv(effect, {
  texture_width,
  texture_height,
  uv,
  uv_size,
  flipbook,
}) {
  const existing = effect.components['minecraft:particle_appearance_billboard'];
  const value = existing && typeof existing === 'object' && !Array.isArray(existing) ? { ...existing } : {};
  const uvObj = value.uv && typeof value.uv === 'object' && !Array.isArray(value.uv) ? { ...value.uv } : {};
  if (texture_width !== undefined) uvObj.texture_width = texture_width;
  if (texture_height !== undefined) uvObj.texture_height = texture_height;
  if (uv !== undefined) uvObj.uv = coerceVec(uv, 2, { what: 'uv' });
  if (uv_size !== undefined) uvObj.uv_size = coerceVec(uv_size, 2, { what: 'uv_size' });
  if (flipbook !== undefined) uvObj.flipbook = flipbook;
  value.uv = uvObj;
  effect.components['minecraft:particle_appearance_billboard'] = value;
  return { component: 'minecraft:particle_appearance_billboard', value };
}

export function setTinting(effect, color) {
  effect.components['minecraft:particle_appearance_tinting'] = { color };
  return { component: 'minecraft:particle_appearance_tinting', value: { color } };
}

function required(value, what) {
  if (value === undefined) {
    throw new TypeError(`missing required value: ${what}`);
  }
  return value;
}
