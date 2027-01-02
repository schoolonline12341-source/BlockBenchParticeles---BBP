//! Component registry and typed component operations.
//!
//! Mirrors the Node.js core's `components.js`: schemas derived from the
//! official Bedrock component set as exercised by the Snowstorm reference
//! examples (schema reference only). Unknown components are never rejected.

use crate::json::Json;
use crate::model::Effect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    Verified,
    BestEffort,
}

#[derive(Debug, Clone)]
pub struct FieldSchema {
    pub name: &'static str,
    pub type_: &'static str,
    pub required: bool,
    pub min: Option<f64>,
    pub enum_values: Vec<&'static str>,
    pub description: &'static str,
}

impl FieldSchema {
    fn new(name: &'static str, type_: &'static str, required: bool, description: &'static str) -> Self {
        FieldSchema { name, type_, required, min: None, enum_values: Vec::new(), description }
    }

    fn with_min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    fn with_enum(mut self, values: Vec<&'static str>) -> Self {
        self.enum_values = values;
        self
    }
}

#[derive(Debug, Clone)]
pub struct ComponentSchema {
    pub id: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub confidence: Confidence,
    pub value_type: Option<&'static str>,
    pub conflict_group: Option<&'static str>,
    pub fields: Vec<FieldSchema>,
}

impl ComponentSchema {
    fn object(id: &'static str, category: &'static str, group: &'static str, summary: &'static str, confidence: Confidence, fields: Vec<FieldSchema>) -> Self {
        ComponentSchema { id, category, summary, confidence, value_type: None, conflict_group: Some(group), fields }
    }

    fn plain(id: &'static str, category: &'static str, summary: &'static str, confidence: Confidence, fields: Vec<FieldSchema>) -> Self {
        ComponentSchema { id, category, summary, confidence, value_type: None, conflict_group: None, fields }
    }
}

pub const CATEGORY_RATE: &str = "emitter_rate";
pub const CATEGORY_LIFETIME_EMITTER: &str = "emitter_lifetime";
pub const CATEGORY_SHAPE: &str = "emitter_shape";
pub const CATEGORY_LIFETIME_PARTICLE: &str = "particle_lifetime";
pub const CATEGORY_MOTION: &str = "particle_motion";
pub const CATEGORY_APPEARANCE: &str = "particle_appearance";
pub const CATEGORY_OTHER: &str = "other";

static REGISTRY: std::sync::OnceLock<Vec<ComponentSchema>> = std::sync::OnceLock::new();

fn registry_ref() -> &'static [ComponentSchema] {
    REGISTRY.get_or_init(|| vec![
        ComponentSchema::object("minecraft:emitter_rate_instant", CATEGORY_RATE, "rate",
            "Spawn a fixed batch of particles immediately when the emitter activates.", Confidence::Verified,
            vec![FieldSchema::new("num_particles", "number|expression", true, "Number of particles spawned at once.").with_min(0.0)]),
        ComponentSchema::object("minecraft:emitter_rate_steady", CATEGORY_RATE, "rate",
            "Spawn particles continuously at a steady rate.", Confidence::Verified,
            vec![
                FieldSchema::new("spawn_rate", "number|expression", true, "Particles spawned per second.").with_min(0.0),
                FieldSchema::new("max_particles", "number", false, "Maximum concurrent particles (0 = no explicit cap).").with_min(0.0),
            ]),
        ComponentSchema::object("minecraft:emitter_rate_manual", CATEGORY_RATE, "rate",
            "Control the spawn rate through a Molang expression.", Confidence::BestEffort,
            vec![FieldSchema::new("spawn_rate_expression", "expression", true, "Molang expression returning particles per second.")]),
        ComponentSchema::object("minecraft:emitter_lifetime_once", CATEGORY_LIFETIME_EMITTER, "emitter_lifetime",
            "The emitter activates once and then stops.", Confidence::Verified,
            vec![FieldSchema::new("active_time", "number", false, "Time the emitter stays active (seconds).").with_min(0.0)]),
        ComponentSchema::object("minecraft:emitter_lifetime_looping", CATEGORY_LIFETIME_EMITTER, "emitter_lifetime",
            "The emitter activates repeatedly for a fixed active time.", Confidence::Verified,
            vec![
                FieldSchema::new("active_time", "number", true, "Duration of each active cycle (seconds).").with_min(0.0),
                FieldSchema::new("delay_time", "number", false, "Pause between cycles (seconds).").with_min(0.0),
            ]),
        ComponentSchema::object("minecraft:emitter_lifetime_expression", CATEGORY_LIFETIME_EMITTER, "emitter_lifetime",
            "The emitter activates based on a Molang expression.", Confidence::Verified,
            vec![FieldSchema::new("activation_expression", "expression", true, "Molang expression that returns the activation time in seconds.")]),
        ComponentSchema::object("minecraft:emitter_shape_point", CATEGORY_SHAPE, "shape",
            "Particles spawn from a single point.", Confidence::Verified,
            vec![
                FieldSchema::new("offset", "vec3", false, "Emitter offset [x, y, z] from entity position."),
                FieldSchema::new("surface_only", "boolean", false, "Only spawn on block surfaces."),
            ]),
        ComponentSchema::object("minecraft:emitter_shape_box", CATEGORY_SHAPE, "shape",
            "Particles spawn throughout a box volume.", Confidence::Verified,
            vec![
                FieldSchema::new("offset", "vec3", false, "Box center offset [x, y, z]."),
                FieldSchema::new("half_dimensions", "vec3", false, "Half extents [x, y, z] of the box."),
                FieldSchema::new("direction", "vec3", false, "Initial emission direction per particle [x, y, z]."),
                FieldSchema::new("surface_only", "boolean", false, "Only spawn on block surfaces."),
            ]),
        ComponentSchema::object("minecraft:emitter_shape_sphere", CATEGORY_SHAPE, "shape",
            "Particles spawn throughout a sphere volume.", Confidence::BestEffort,
            vec![
                FieldSchema::new("offset", "vec3", false, "Sphere center offset [x, y, z]."),
                FieldSchema::new("radius", "number", false, "Sphere radius in meters.").with_min(0.0),
                FieldSchema::new("direction", "vec3", false, "Initial emission direction [x, y, z]."),
                FieldSchema::new("surface_only", "boolean", false, "Only spawn on block surfaces."),
            ]),
        ComponentSchema::object("minecraft:emitter_shape_disc", CATEGORY_SHAPE, "shape",
            "Particles spawn on a disc (circle) region.", Confidence::Verified,
            vec![
                FieldSchema::new("offset", "vec3", false, "Disc center offset [x, y, z]."),
                FieldSchema::new("radius", "number", false, "Disc radius in meters.").with_min(0.0),
                FieldSchema::new("plane_normal", "vec3", false, "Normal vector of the disc plane [x, y, z]."),
                FieldSchema::new("surface_only", "boolean", false, "Only spawn on block surfaces."),
                FieldSchema::new("direction", "string", false, "Emission direction, e.g. \"outwards\"."),
            ]),
        ComponentSchema::object("minecraft:emitter_shape_custom", CATEGORY_SHAPE, "shape",
            "Custom emitter shape; fields are preserved generically.", Confidence::BestEffort, vec![]),
        ComponentSchema::plain("minecraft:emitter_local_space", CATEGORY_OTHER,
            "Position/rotation of the emitter is relative to the spawning entity.", Confidence::Verified,
            vec![
                FieldSchema::new("position", "boolean", false, ""),
                FieldSchema::new("rotation", "boolean", false, ""),
            ]),
        ComponentSchema::plain("minecraft:emitter_initialization", CATEGORY_OTHER,
            "Runs a Molang assignment block when the emitter is created.", Confidence::Verified,
            vec![FieldSchema::new("creation_expression", "expression", true, "Molang assignment expression.")]),
        ComponentSchema::object("minecraft:particle_lifetime_expression", CATEGORY_LIFETIME_PARTICLE, "particle_lifetime",
            "Particle lifetime is a Molang expression.", Confidence::Verified,
            vec![FieldSchema::new("max_lifetime", "number|expression", true, "Maximum particle lifetime in seconds.").with_min(0.0)]),
        ComponentSchema::object("minecraft:particle_lifetime_constant", CATEGORY_LIFETIME_PARTICLE, "particle_lifetime",
            "Particles live for a constant duration.", Confidence::Verified,
            vec![FieldSchema::new("lifetime", "number", true, "Constant particle lifetime in seconds.").with_min(0.0)]),
        ComponentSchema::object("minecraft:particle_lifetime_events", CATEGORY_LIFETIME_PARTICLE, "particle_lifetime",
            "Trigger an effect event when the particle expires.", Confidence::Verified,
            vec![FieldSchema::new("expiration_event", "string", true, "Name of the event defined in particle_effect.events.")]),
        ComponentSchema::plain("minecraft:particle_motion_dynamic", CATEGORY_MOTION,
            "Velocity changes over time via linear acceleration and drag.", Confidence::Verified,
            vec![
                FieldSchema::new("linear_acceleration", "vec3", false, "Acceleration [x, y, z] in m/s^2."),
                FieldSchema::new("linear_drag_coefficient", "number", false, "Drag coefficient slowing particles."),
            ]),
        ComponentSchema::plain("minecraft:particle_motion_linear", CATEGORY_MOTION,
            "Constant velocity motion.", Confidence::BestEffort,
            vec![FieldSchema::new("linear_velocity", "vec3", false, "Constant velocity [x, y, z] in m/s.")]),
        ComponentSchema::plain("minecraft:particle_motion_collision", CATEGORY_MOTION,
            "Particles collide with the world and can expire on contact.", Confidence::Verified,
            vec![
                FieldSchema::new("collision_drag", "number", false, "").with_min(0.0),
                FieldSchema::new("coefficient_of_restitution", "number", false, "").with_min(0.0),
                FieldSchema::new("collision_radius", "number", false, "").with_min(0.0),
                FieldSchema::new("expire_on_contact", "boolean", false, ""),
            ]),
        ComponentSchema::plain("minecraft:particle_appearance_billboard", CATEGORY_APPEARANCE,
            "Renders particles as billboards with size, facing mode and UV data.", Confidence::Verified,
            vec![
                FieldSchema::new("size", "vec2", true, "Particle size [width, height]."),
                FieldSchema::new("facing_camera_mode", "string", false, "How the particle faces the camera.")
                    .with_enum(vec!["rotate_xyz", "lookat_xyz", "lookat_y", "direction_x", "direction_y", "direction_z"]),
                FieldSchema::new("direction", "object", false, "Custom direction object {mode, custom_direction}."),
                FieldSchema::new("uv", "object", false, "UV data {texture_width, texture_height, uv, uv_size, flipbook}."),
            ]),
        ComponentSchema::plain("minecraft:particle_appearance_tinting", CATEGORY_APPEARANCE,
            "Tints particles with a color or a color gradient.", Confidence::Verified,
            vec![FieldSchema::new("color", "color", true, "[r, g, b, a] array or {interpolant, gradient} object.")]),
        ComponentSchema::plain("minecraft:particle_appearance_disc", CATEGORY_APPEARANCE,
            "Renders particles as discs.", Confidence::BestEffort,
            vec![
                FieldSchema::new("radius", "number", false, "").with_min(0.0),
                FieldSchema::new("thickness", "number", false, "").with_min(0.0),
            ]),
        ComponentSchema {
            id: "minecraft:particle_initial_speed",
            category: CATEGORY_OTHER,
            summary: "Initial particle speed in m/s. Bare value: number or Molang expression string.",
            confidence: Confidence::Verified,
            value_type: Some("number|expression"),
            conflict_group: None,
            fields: vec![],
        },
        ComponentSchema::plain("minecraft:particle_initial_spin", CATEGORY_OTHER,
            "Initial particle spin.", Confidence::Verified,
            vec![
                FieldSchema::new("rotation_rate", "number|expression", false, ""),
                FieldSchema::new("rotation", "number|expression", false, ""),
            ]),
        ComponentSchema {
            id: "minecraft:particle_expire_if_not_in_blocks",
            category: CATEGORY_OTHER,
            summary: "Particles expire when not inside one of the given block identifiers.",
            confidence: Confidence::Verified,
            value_type: Some("identifier[]"),
            conflict_group: None,
            fields: vec![],
        },
    ])
}

pub fn registry() -> Vec<ComponentSchema> {
    registry_ref().to_vec()
}

pub fn get_schema(id: &str) -> Option<&'static ComponentSchema> {
    registry_ref().iter().find(|c| c.id == id)
}

#[allow(dead_code)]
pub fn is_known(id: &str) -> bool {
    get_schema(id).is_some()
}

pub fn components_in_group(group: &str) -> Vec<&'static str> {
    registry_ref()
        .iter()
        .filter(|c| c.conflict_group == Some(group))
        .map(|c| c.id)
        .collect()
}

pub fn remove_components_in_group(effect: &mut Effect, group: &str) -> Vec<String> {
    let mut removed = Vec::new();
    let ids = components_in_group(group);
    if let Json::Obj(pairs) = &mut effect.components {
        let before = pairs.len();
        pairs.retain(|(k, _)| {
            if ids.contains(&k.as_str()) {
                removed.push(k.clone());
                false
            } else {
                true
            }
        });
        let _ = before;
    }
    removed
}

// --- vector coercion ------------------------------------------------------

pub fn coerce_vec(input: &str, length: usize, what: &str) -> Result<Vec<Json>, String> {
    let parts: Vec<&str> = input.split(',').map(|s| s.trim()).collect();
    if parts.len() != length {
        return Err(format!("{} must have exactly {} components, got {}", what, length, parts.len()));
    }
    Ok(parts
        .iter()
        .map(|p| {
            if !p.is_empty() && p.parse::<f64>().is_ok() {
                Json::Num(p.parse::<f64>().unwrap())
            } else {
                Json::Str(p.to_string())
            }
        })
        .collect())
}

// --- typed operations ------------------------------------------------------

pub struct RateInput {
    pub mode: String,
    pub num_particles: Option<Json>,
    pub spawn_rate: Option<Json>,
    pub max_particles: Option<Json>,
    pub spawn_rate_expression: Option<Json>,
}

pub fn set_emitter_rate(effect: &mut Effect, input: RateInput) -> Result<String, String> {
    remove_components_in_group(effect, "rate");
    let (id, mut value) = match input.mode.as_str() {
        "instant" => ("minecraft:emitter_rate_instant", Json::new_obj()),
        "steady" => ("minecraft:emitter_rate_steady", Json::new_obj()),
        "manual" => ("minecraft:emitter_rate_manual", Json::new_obj()),
        other => return Err(format!("invalid emitter rate mode {:?} (expected instant, steady or manual)", other)),
    };
    match input.mode.as_str() {
        "instant" => {
            let v = input.num_particles.ok_or("missing required value: num_particles")?;
            value.insert("num_particles".to_string(), v);
        }
        "steady" => {
            let v = input.spawn_rate.ok_or("missing required value: spawn_rate")?;
            value.insert("spawn_rate".to_string(), v);
            if let Some(max) = input.max_particles {
                value.insert("max_particles".to_string(), max);
            }
        }
        "manual" => {
            let v = input.spawn_rate_expression.ok_or("missing required value: spawn_rate_expression")?;
            value.insert("spawn_rate_expression".to_string(), v);
        }
        _ => unreachable!(),
    }
    effect.components.insert(id.to_string(), value);
    Ok(id.to_string())
}

pub struct LifetimeInput {
    pub mode: String,
    pub active_time: Option<Json>,
    pub delay_time: Option<Json>,
    pub activation_expression: Option<Json>,
}

pub fn set_emitter_lifetime(effect: &mut Effect, input: LifetimeInput) -> Result<String, String> {
    remove_components_in_group(effect, "emitter_lifetime");
    let (id, mut value) = match input.mode.as_str() {
        "once" => ("minecraft:emitter_lifetime_once", Json::new_obj()),
        "looping" => ("minecraft:emitter_lifetime_looping", Json::new_obj()),
        "expression" => ("minecraft:emitter_lifetime_expression", Json::new_obj()),
        other => return Err(format!("invalid emitter lifetime mode {:?} (expected once, looping or expression)", other)),
    };
    match input.mode.as_str() {
        "once" => {
            if let Some(t) = input.active_time {
                value.insert("active_time".to_string(), t);
            }
        }
        "looping" => {
            let t = input.active_time.ok_or("missing required value: active_time")?;
            value.insert("active_time".to_string(), t);
            if let Some(d) = input.delay_time {
                value.insert("delay_time".to_string(), d);
            }
        }
        "expression" => {
            let e = input.activation_expression.ok_or("missing required value: activation_expression")?;
            value.insert("activation_expression".to_string(), e);
        }
        _ => unreachable!(),
    }
    effect.components.insert(id.to_string(), value);
    Ok(id.to_string())
}

pub struct ShapeInput {
    pub shape: String,
    pub offset: Option<Json>,
    pub radius: Option<Json>,
    pub half_dimensions: Option<Json>,
    pub direction: Option<Json>,
    pub surface_only: Option<Json>,
    pub plane_normal: Option<Json>,
    pub custom: Option<Json>,
}

pub fn set_emitter_shape(effect: &mut Effect, input: ShapeInput) -> Result<String, String> {
    remove_components_in_group(effect, "shape");
    let id = match input.shape.as_str() {
        "point" => "minecraft:emitter_shape_point",
        "box" => "minecraft:emitter_shape_box",
        "sphere" => "minecraft:emitter_shape_sphere",
        "disc" => "minecraft:emitter_shape_disc",
        "custom" => "minecraft:emitter_shape_custom",
        other => return Err(format!("invalid emitter shape {:?} (expected point, sphere, box, disc or custom)", other)),
    };
    let mut value = input.custom.clone().unwrap_or_else(Json::new_obj);
    if let Some(offset) = &input.offset {
        let vec = offset
            .as_arr()
            .map(|a| a.clone())
            .ok_or("offset must be a vector")?;
        value.insert("offset".to_string(), Json::Arr(vec));
    }
    if let Some(radius) = &input.radius {
        value.insert("radius".to_string(), radius.clone());
    }
    if let Some(half) = &input.half_dimensions {
        let vec = half.as_arr().map(|a| a.clone()).ok_or("half_dimensions must be a vector")?;
        value.insert("half_dimensions".to_string(), Json::Arr(vec));
    }
    if let Some(dir) = &input.direction {
        value.insert("direction".to_string(), dir.clone());
    }
    if let Some(plane) = &input.plane_normal {
        let vec = plane.as_arr().map(|a| a.clone()).ok_or("plane_normal must be a vector")?;
        value.insert("plane_normal".to_string(), Json::Arr(vec));
    }
    if let Some(surface_only) = &input.surface_only {
        value.insert("surface_only".to_string(), surface_only.clone());
    }
    effect.components.insert(id.to_string(), value);
    Ok(id.to_string())
}

pub struct ParticleLifetimeInput {
    pub mode: String,
    pub max_lifetime: Option<Json>,
    pub lifetime: Option<Json>,
    pub expiration_event: Option<Json>,
}

pub fn set_particle_lifetime(effect: &mut Effect, input: ParticleLifetimeInput) -> Result<String, String> {
    remove_components_in_group(effect, "particle_lifetime");
    let (id, mut value) = match input.mode.as_str() {
        "expression" => ("minecraft:particle_lifetime_expression", Json::new_obj()),
        "constant" => ("minecraft:particle_lifetime_constant", Json::new_obj()),
        "events" => ("minecraft:particle_lifetime_events", Json::new_obj()),
        other => return Err(format!("invalid particle lifetime mode {:?} (expected expression, constant or events)", other)),
    };
    match input.mode.as_str() {
        "expression" => {
            let v = input.max_lifetime.ok_or("missing required value: max_lifetime")?;
            value.insert("max_lifetime".to_string(), v);
        }
        "constant" => {
            let v = input.lifetime.ok_or("missing required value: lifetime")?;
            value.insert("lifetime".to_string(), v);
        }
        "events" => {
            let v = input.expiration_event.ok_or("missing required value: expiration_event")?;
            value.insert("expiration_event".to_string(), v);
        }
        _ => unreachable!(),
    }
    effect.components.insert(id.to_string(), value);
    Ok(id.to_string())
}

pub fn set_initial_speed(effect: &mut Effect, value: Json) -> String {
    effect.components.insert("minecraft:particle_initial_speed".to_string(), value);
    "minecraft:particle_initial_speed".to_string()
}

pub fn set_dynamic_motion(effect: &mut Effect, linear_acceleration: Option<Json>, linear_drag_coefficient: Option<Json>) -> String {
    let existing = effect.components.obj_get("minecraft:particle_motion_dynamic").cloned().unwrap_or_else(Json::new_obj);
    let mut value = existing;
    if let Some(acc) = linear_acceleration {
        if let Some(vec) = acc.as_arr() {
            value.insert("linear_acceleration".to_string(), Json::Arr(vec.clone()));
        }
    }
    if let Some(drag) = linear_drag_coefficient {
        value.insert("linear_drag_coefficient".to_string(), drag);
    }
    effect.components.insert("minecraft:particle_motion_dynamic".to_string(), value);
    "minecraft:particle_motion_dynamic".to_string()
}

pub fn set_billboard_size(effect: &mut Effect, size: Json) -> String {
    let existing = effect.components.obj_get("minecraft:particle_appearance_billboard").cloned().unwrap_or_else(Json::new_obj);
    let mut value = existing;
    if let Some(vec) = size.as_arr() {
        value.insert("size".to_string(), Json::Arr(vec.clone()));
    }
    effect.components.insert("minecraft:particle_appearance_billboard".to_string(), value);
    "minecraft:particle_appearance_billboard".to_string()
}

fn continue_custom(dir: Json) -> Vec<Json> {
    // Non-array custom_direction: keep the raw value so validation can
    // report it; wrap in a single-element vector as a best-effort fallback.
    match dir {
        Json::Arr(v) => v,
        other => vec![other],
    }
}

pub fn set_billboard_facing(effect: &mut Effect, mode: Json, custom_direction: Option<Json>) -> String {
    let existing = effect.components.obj_get("minecraft:particle_appearance_billboard").cloned().unwrap_or_else(Json::new_obj);
    let mut value = existing;
    value.insert("facing_camera_mode".to_string(), mode);
    if let Some(dir) = custom_direction {
        let vec = match dir.as_arr() {
            Some(v) => v.clone(),
            None => continue_custom(dir),
        };
        let mut direction = Json::new_obj();
        direction.insert("mode".to_string(), Json::Str("custom".to_string()));
        direction.insert("custom_direction".to_string(), Json::Arr(vec));
        value.insert("direction".to_string(), direction);
    }
    effect.components.insert("minecraft:particle_appearance_billboard".to_string(), value);
    "minecraft:particle_appearance_billboard".to_string()
}

pub struct UvInput {
    pub texture_width: Option<Json>,
    pub texture_height: Option<Json>,
    pub uv: Option<Json>,
    pub uv_size: Option<Json>,
    pub flipbook: Option<Json>,
}

pub fn set_billboard_uv(effect: &mut Effect, input: UvInput) -> String {
    let existing = effect.components.obj_get("minecraft:particle_appearance_billboard").cloned().unwrap_or_else(Json::new_obj);
    let mut value = existing;
    let mut uv = value.obj_get("uv").cloned().unwrap_or_else(Json::new_obj);
    if let Some(w) = input.texture_width {
        uv.insert("texture_width".to_string(), w);
    }
    if let Some(h) = input.texture_height {
        uv.insert("texture_height".to_string(), h);
    }
    if let Some(u) = input.uv {
        if let Some(vec) = u.as_arr() {
            uv.insert("uv".to_string(), Json::Arr(vec.clone()));
        }
    }
    if let Some(s) = input.uv_size {
        if let Some(vec) = s.as_arr() {
            uv.insert("uv_size".to_string(), Json::Arr(vec.clone()));
        }
    }
    if let Some(f) = input.flipbook {
        uv.insert("flipbook".to_string(), f);
    }
    value.insert("uv".to_string(), uv);
    effect.components.insert("minecraft:particle_appearance_billboard".to_string(), value);
    "minecraft:particle_appearance_billboard".to_string()
}

pub fn set_tinting(effect: &mut Effect, color: Json) -> String {
    let mut value = Json::new_obj();
    value.insert("color".to_string(), color);
    effect.components.insert("minecraft:particle_appearance_tinting".to_string(), value);
    "minecraft:particle_appearance_tinting".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Effect, parse_effect_document, serialize_effect_document};

    fn bare_effect(identifier: &str) -> Effect {
        let doc = format!(r#"{{
            "format_version": "1.10.0",
            "particle_effect": {{
                "description": {{
                    "identifier": "{}",
                    "basic_render_parameters": {{
                        "material": "particles_add",
                        "texture": "textures/particle/tex.png"
                    }}
                }},
                "components": {{}}
            }}
        }}"#, identifier);
        parse_effect_document(&doc, "$").unwrap()
    }

    #[test]
    fn set_emitter_rate_replaces_previous_rate_components() {
        let mut e = bare_effect("a:b");
        set_emitter_rate(&mut e, RateInput {
            mode: "steady".into(),
            num_particles: None,
            spawn_rate: Some(Json::Num(12.0)),
            max_particles: Some(Json::Num(50.0)),
            spawn_rate_expression: None,
        })
        .unwrap();
        assert!(e.components.obj_has("minecraft:emitter_rate_steady"));
        assert!(!e.components.obj_has("minecraft:emitter_rate_instant"));
        set_emitter_rate(&mut e, RateInput {
            mode: "instant".into(),
            num_particles: Some(Json::Num(8.0)),
            spawn_rate: None,
            max_particles: None,
            spawn_rate_expression: None,
        })
        .unwrap();
        assert!(e.components.obj_has("minecraft:emitter_rate_instant"));
        assert!(!e.components.obj_has("minecraft:emitter_rate_steady"));
    }

    #[test]
    fn set_emitter_rate_supports_manual_mode_expressions() {
        let mut e = bare_effect("a:b");
        set_emitter_rate(&mut e, RateInput {
            mode: "manual".into(),
            num_particles: None,
            spawn_rate: None,
            max_particles: None,
            spawn_rate_expression: Some(Json::Str("q.rate".into())),
        })
        .unwrap();
        let v = e.components.obj_get("minecraft:emitter_rate_manual").unwrap();
        assert_eq!(v.obj_get("spawn_rate_expression").unwrap().as_str(), Some("q.rate"));
    }

    #[test]
    fn set_emitter_rate_rejects_unknown_modes() {
        let mut e = bare_effect("a:b");
        assert!(set_emitter_rate(&mut e, RateInput {
            mode: "bogus".into(),
            num_particles: None,
            spawn_rate: None,
            max_particles: None,
            spawn_rate_expression: None,
        })
        .is_err());
    }

    #[test]
    fn set_emitter_shape_replaces_previous_shape_components_and_coerces_vectors() {
        let mut e = bare_effect("a:b");
        set_emitter_shape(&mut e, ShapeInput {
            shape: "sphere".into(),
            offset: Some(Json::Arr(vec![Json::Num(0.0), Json::Num(1.0), Json::Num(0.0)])),
            radius: Some(Json::Num(2.5)),
            half_dimensions: None,
            direction: None,
            surface_only: None,
            plane_normal: None,
            custom: None,
        })
        .unwrap();
        assert!(e.components.obj_has("minecraft:emitter_shape_sphere"));
        set_emitter_shape(&mut e, ShapeInput {
            shape: "box".into(),
            offset: None,
            radius: None,
            half_dimensions: Some(Json::Arr(vec![Json::Num(1.0), Json::Num(1.0), Json::Num(1.0)])),
            direction: None,
            surface_only: None,
            plane_normal: None,
            custom: None,
        })
        .unwrap();
        assert!(e.components.obj_has("minecraft:emitter_shape_box"));
        assert!(!e.components.obj_has("minecraft:emitter_shape_sphere"));
    }

    #[test]
    fn set_emitter_shape_rejects_non_vector_offset() {
        let mut e = bare_effect("a:b");
        assert!(set_emitter_shape(&mut e, ShapeInput {
            shape: "sphere".into(),
            offset: Some(Json::Str("nope".into())),
            radius: None,
            half_dimensions: None,
            direction: None,
            surface_only: None,
            plane_normal: None,
            custom: None,
        })
        .is_err());
    }

    #[test]
    fn set_particle_lifetime_replaces_previous_lifetime_components() {
        let mut e = bare_effect("a:b");
        set_particle_lifetime(&mut e, ParticleLifetimeInput {
            mode: "expression".into(),
            max_lifetime: Some(Json::Num(1.5)),
            lifetime: None,
            expiration_event: None,
        })
        .unwrap();
        assert!(e.components.obj_has("minecraft:particle_lifetime_expression"));
        set_particle_lifetime(&mut e, ParticleLifetimeInput {
            mode: "constant".into(),
            max_lifetime: None,
            lifetime: Some(Json::Num(2.0)),
            expiration_event: None,
        })
        .unwrap();
        assert!(e.components.obj_has("minecraft:particle_lifetime_constant"));
        assert!(!e.components.obj_has("minecraft:particle_lifetime_expression"));
    }

    #[test]
    fn set_initial_speed_accepts_numbers_and_expressions() {
        let mut e = bare_effect("a:b");
        assert_eq!(set_initial_speed(&mut e, Json::Num(2.0)), "minecraft:particle_initial_speed");
        assert_eq!(set_initial_speed(&mut e, Json::Str("q.speed".into())), "minecraft:particle_initial_speed");
    }

    #[test]
    fn billboard_operations_build_on_existing_component_data() {
        let mut e = bare_effect("a:b");
        set_billboard_size(&mut e, Json::Arr(vec![Json::Num(0.1), Json::Num(0.2)]));
        set_billboard_uv(&mut e, UvInput {
            texture_width: Some(Json::Num(128.0)),
            texture_height: Some(Json::Num(128.0)),
            uv: Some(Json::Arr(vec![Json::Num(0.0), Json::Num(0.0)])),
            uv_size: Some(Json::Arr(vec![Json::Num(8.0), Json::Num(8.0)])),
            flipbook: None,
        });
        // Second call must merge, not drop existing keys.
        set_billboard_size(&mut e, Json::Arr(vec![Json::Num(0.5), Json::Num(0.5)]));
        let b = e.components.obj_get("minecraft:particle_appearance_billboard").unwrap();
        assert!(b.obj_has("size"));
        assert!(b.obj_has("uv"));
        assert_eq!(b.obj_get("size").unwrap().as_arr().unwrap()[0].as_f64(), Some(0.5));
    }

    #[test]
    fn unknown_components_survive_round_trips() {
        let mut e = bare_effect("a:b");
        e.components.insert("my_mod:unknown".into(), Json::new_obj());
        let out = serialize_effect_document(&e);
        assert!(out.contains("my_mod:unknown"));
    }

    #[test]
    fn registry_has_expected_groups() {
        let rate = components_in_group("rate");
        assert_eq!(rate, vec![
            "minecraft:emitter_rate_instant",
            "minecraft:emitter_rate_steady",
            "minecraft:emitter_rate_manual",
        ]);
        assert_eq!(components_in_group("shape").len(), 5);
        assert_eq!(components_in_group("particle_lifetime").len(), 3);
    }
}
