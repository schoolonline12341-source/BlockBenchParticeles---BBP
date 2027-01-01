// Deterministic blueprint generation: a documented JSON blueprint constructs a
// complete particle effect without manual editing. The same blueprint always
// produces byte-identical output. No AI API, network service, or randomness.

import {
  setEmitterRate,
  setEmitterLifetime,
  setEmitterShape,
  setParticleLifetime,
  setInitialSpeed,
  setDynamicMotion,
  setBillboardSize,
  setBillboardFacing,
  setBillboardUv,
  setTinting,
  coerceVec,
} from './components.js';
import { DEFAULT_FORMAT_VERSION } from './model.js';

export class BlueprintError extends Error {
  constructor(code, message, details = {}) {
    super(message);
    this.name = 'BlueprintError';
    this.code = code;
    this.details = details;
  }
}

function requireField(obj, key, what) {
  if (!obj || typeof obj !== 'object') {
    throw new BlueprintError('INVALID_BLUEPRINT', `${what} must be an object`);
  }
  const v = obj[key];
  if (v === undefined || v === null) {
    throw new BlueprintError('MISSING_FIELD', `blueprint is missing required field '${key}'`);
  }
  return v;
}

/**
 * Build a complete canonical particle effect document from a blueprint object.
 * Throws BlueprintError on malformed blueprints.
 */
export function buildFromBlueprint(bp) {
  if (bp === null || typeof bp !== 'object' || Array.isArray(bp)) {
    throw new BlueprintError('INVALID_BLUEPRINT', 'blueprint must be a JSON object');
  }

  const identifier = requireField(bp, 'identifier', 'blueprint');
  const material = requireField(bp, 'material', 'blueprint');
  const texture = requireField(bp, 'texture', 'blueprint');

  const particleEffect = {
    description: {
      identifier,
      basic_render_parameters: { material, texture },
    },
    components: {},
  };
  if (bp.events !== undefined && bp.events !== null) {
    particleEffect.events = bp.events;
  }
  const effect = {
    format_version: bp.format_version ?? DEFAULT_FORMAT_VERSION,
    particle_effect: particleEffect,
    description: particleEffect.description,
    components: particleEffect.components,
    events: bp.events,
  };

  // --- emitter ---
  const emitter = bp.emitter ?? {};
  const rate = emitter.rate ?? { mode: 'steady', spawn_rate: 10 };
  setEmitterRate(effect, {
    mode: rate.mode ?? 'steady',
    num_particles: rate.num_particles,
    spawn_rate: rate.spawn_rate,
    max_particles: rate.max_particles,
    spawn_rate_expression: rate.spawn_rate_expression,
  });

  const emitterLifetime = emitter.lifetime ?? { mode: 'looping', active_time: 1 };
  setEmitterLifetime(effect, {
    mode: emitterLifetime.mode ?? 'looping',
    active_time: emitterLifetime.active_time,
    delay_time: emitterLifetime.delay_time,
    activation_expression: emitterLifetime.activation_expression,
  });

  const shape = emitter.shape ?? { shape: 'point' };
  setEmitterShape(effect, {
    shape: shape.shape ?? 'point',
    offset: shape.offset,
    radius: shape.radius,
    half_dimensions: shape.half_dimensions,
    direction: shape.direction,
    surface_only: shape.surface_only,
    plane_normal: shape.plane_normal,
    custom: shape.custom,
  });

  if (emitter.local_space !== undefined) {
    effect.components['minecraft:emitter_local_space'] = emitter.local_space;
  }
  if (emitter.initialization !== undefined) {
    effect.components['minecraft:emitter_initialization'] = emitter.initialization;
  }

  // --- particle ---
  const particle = bp.particle ?? {};
  const lifetime = particle.lifetime ?? { mode: 'expression', max_lifetime: 1 };
  setParticleLifetime(effect, {
    mode: lifetime.mode ?? 'expression',
    max_lifetime: lifetime.max_lifetime,
    lifetime: lifetime.lifetime,
    expiration_event: lifetime.expiration_event,
  });

  if (particle.speed !== undefined) {
    setInitialSpeed(effect, particle.speed);
  }
  if (particle.motion !== undefined) {
    setDynamicMotion(effect, {
      linear_acceleration: particle.motion.linear_acceleration,
      linear_drag_coefficient: particle.motion.linear_drag_coefficient,
    });
  }
  if (particle.spin !== undefined) {
    const spin = particle.spin;
    effect.components['minecraft:particle_initial_spin'] = {
      ...(spin.rotation_rate !== undefined ? { rotation_rate: spin.rotation_rate } : {}),
      ...(spin.rotation !== undefined ? { rotation: spin.rotation } : {}),
    };
  }

  // --- appearance ---
  const appearance = bp.appearance ?? {};
  if (appearance.size !== undefined) {
    setBillboardSize(effect, coerceVec(appearance.size, 2, { what: 'appearance.size' }));
  }
  if (appearance.facing_camera_mode !== undefined || appearance.custom_direction !== undefined) {
    setBillboardFacing(effect, appearance.facing_camera_mode ?? 'rotate_xyz', {
      customDirection: appearance.custom_direction,
    });
  }
  if (appearance.uv !== undefined) {
    setBillboardUv(effect, {
      texture_width: appearance.uv.texture_width,
      texture_height: appearance.uv.texture_height,
      uv: appearance.uv.uv,
      uv_size: appearance.uv.uv_size,
      flipbook: appearance.uv.flipbook,
    });
  }
  if (appearance.color !== undefined) {
    setTinting(effect, appearance.color);
  }
  if (appearance.disc !== undefined) {
    effect.components['minecraft:particle_appearance_disc'] = appearance.disc;
  }

  // --- extra components and events pass through untouched ---
  if (bp.components !== undefined) {
    if (bp.components === null || typeof bp.components !== 'object' || Array.isArray(bp.components)) {
      throw new BlueprintError('INVALID_BLUEPRINT', "blueprint.components must be an object");
    }
    for (const [id, value] of Object.entries(bp.components)) {
      effect.components[id] = value;
    }
  }

  return effect;
}

/** Serialize a built effect deterministically (canonical key order). */
export function blueprintToDocument(bp) {
  const effect = buildFromBlueprint(bp);
  return {
    format_version: effect.format_version,
    particle_effect: effect.particle_effect,
  };
}
