// Shared test helpers.

/** Build a minimal valid canonical effect document for tests. */
export function makeEffect(overrides = {}) {
  const effect = {
    format_version: '1.10.0',
    particle_effect: {
      description: {
        identifier: 'my_mod:test',
        basic_render_parameters: {
          material: 'particles_alpha',
          texture: 'textures/particle/test',
        },
      },
      components: {
        'minecraft:emitter_rate_steady': { spawn_rate: 10 },
        'minecraft:emitter_lifetime_looping': { active_time: 1 },
        'minecraft:emitter_shape_point': {},
        'minecraft:particle_lifetime_expression': { max_lifetime: 1 },
        'minecraft:particle_appearance_billboard': { size: [0.1, 0.1] },
      },
    },
  };
  if (overrides.description) effect.particle_effect.description = overrides.description;
  if (overrides.components) effect.particle_effect.components = overrides.components;
  if (overrides.events !== undefined) effect.particle_effect.events = overrides.events;
  // expose the canonical flat accessors used by the editor core
  effect.description = effect.particle_effect.description;
  effect.components = effect.particle_effect.components;
  effect.events = effect.particle_effect.events;
  return effect;
}

export const VALID_EFFECT_TEXT = `{
  "format_version": "1.10.0",
  "particle_effect": {
    "description": {
      "identifier": "my_mod:test",
      "basic_render_parameters": {
        "material": "particles_alpha",
        "texture": "textures/particle/test"
      }
    },
    "components": {
      "minecraft:emitter_rate_steady": { "spawn_rate": 10 },
      "minecraft:emitter_lifetime_looping": { "active_time": 1 },
      "minecraft:emitter_shape_point": {},
      "minecraft:particle_lifetime_expression": { "max_lifetime": 1 },
      "minecraft:particle_appearance_billboard": { "size": [0.1, 0.1] }
    }
  }
}`;
