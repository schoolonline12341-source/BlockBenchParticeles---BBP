//! Deterministic blueprint building: a documented JSON blueprint constructs
//! a complete particle effect without manual editing. Mirrors the Node.js
//! core's `blueprint.js` (`buildFromBlueprint` + `blueprintToDocument`).
//! The same blueprint always produces byte-identical output.

use crate::components::{
    coerce_vec, set_billboard_facing, set_billboard_size, set_billboard_uv, set_dynamic_motion,
    set_emitter_lifetime, set_emitter_rate, set_emitter_shape, set_initial_speed,
    set_particle_lifetime, set_tinting, LifetimeInput, ParticleLifetimeInput, RateInput, ShapeInput,
    UvInput,
};
use crate::json::{Json, Obj};
use crate::model::{Effect, DEFAULT_FORMAT_VERSION};

#[derive(Debug, Clone)]
pub struct BlueprintError {
    pub code: &'static str,
    pub message: String,
    pub details: Vec<(String, Json)>,
}

impl BlueprintError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        BlueprintError { code, message: message.into(), details: Vec::new() }
    }
}

fn require_field<'a>(bp: &'a Obj, key: &str, what: &str) -> Result<&'a Json, BlueprintError> {
    let v = bp
        .get(key)
        .ok_or_else(|| BlueprintError::new("MISSING_FIELD", format!("blueprint is missing required field '{}'", key)))?;
    if v.is_null() {
        return Err(BlueprintError::new("MISSING_FIELD", format!("blueprint is missing required field '{}'", key)));
    }
    let _ = what;
    Ok(v)
}

fn as_obj(bp: &Json) -> Result<&Obj, BlueprintError> {
    bp.as_obj().ok_or_else(|| BlueprintError::new("INVALID_BLUEPRINT", "blueprint must be a JSON object"))
}

fn obj_field<'a>(bp: &'a Json, key: &str) -> Option<&'a Obj> {
    bp.obj_get(key).and_then(|v| v.as_obj())
}

fn obj_field_o<'a>(bp: &'a Obj, key: &str) -> Option<&'a Obj> {
    bp.get(key).and_then(|v| v.as_obj())
}

fn str_field<'a>(bp: &'a Json, key: &str) -> Option<&'a str> {
    bp.obj_get(key).and_then(|v| v.as_str())
}

fn str_field_o<'a>(bp: &'a Obj, key: &str) -> Option<&'a str> {
    bp.get(key).and_then(|v| v.as_str())
}

#[allow(dead_code)]
fn num_field<'a>(bp: &'a Json, key: &str) -> Option<Json> {
    bp.obj_get(key).cloned()
}

fn num_field_o<'a>(bp: &'a Obj, key: &str) -> Option<Json> {
    bp.get(key).cloned()
}

/// Build a complete canonical particle effect document from a blueprint object.
/// Returns BlueprintError on malformed blueprints.
pub fn build_from_blueprint(bp: &Json) -> Result<Effect, BlueprintError> {
    let bp_obj = as_obj(bp)?;

    let identifier = require_field(bp_obj, "identifier", "blueprint")?.as_str()
        .ok_or_else(|| BlueprintError::new("INVALID_BLUEPRINT", "blueprint.identifier must be a string"))?;
    let material = require_field(bp_obj, "material", "blueprint")?.as_str()
        .ok_or_else(|| BlueprintError::new("INVALID_BLUEPRINT", "blueprint.material must be a string"))?;
    let texture = require_field(bp_obj, "texture", "blueprint")?.as_str()
        .ok_or_else(|| BlueprintError::new("INVALID_BLUEPRINT", "blueprint.texture must be a string"))?;

    let mut particle_effect = Obj::new();
    let mut description = Obj::new();
    description.insert("identifier".to_string(), Json::Str(identifier.to_string()));
    let mut render = Obj::new();
    render.insert("material".to_string(), Json::Str(material.to_string()));
    render.insert("texture".to_string(), Json::Str(texture.to_string()));
    description.insert("basic_render_parameters".to_string(), Json::Obj(render));
    particle_effect.insert("description".to_string(), Json::Obj(description.clone()));
    particle_effect.insert("components".to_string(), Json::Obj(Obj::new()));
    let events = bp_obj.get("events").filter(|v| !v.is_null());
    if let Some(e) = events {
        particle_effect.insert("events".to_string(), e.clone());
    }

    let format_version = str_field(bp, "format_version").unwrap_or(DEFAULT_FORMAT_VERSION).to_string();
    let mut effect = Effect {
        format_version,
        particle_effect: Json::Obj(particle_effect),
        description: Json::Obj(description),
        components: Json::Obj(Obj::new()),
        events: events.cloned(),
    };

    // --- emitter ---
    let emitter = obj_field(bp, "emitter").cloned();
    let emitter = emitter.unwrap_or_else(Obj::new);
    let rate_obj = obj_field_o(&emitter, "rate").cloned().unwrap_or_else(|| {
        let mut o = Obj::new();
        o.insert("mode".into(), Json::Str("steady".into()));
        o.insert("spawn_rate".into(), Json::Num(10.0));
        o
    });
    set_emitter_rate(&mut effect, RateInput {
        mode: str_field_o(&rate_obj, "mode").unwrap_or("steady").to_string(),
        num_particles: num_field_o(&rate_obj, "num_particles"),
        spawn_rate: num_field_o(&rate_obj, "spawn_rate"),
        max_particles: num_field_o(&rate_obj, "max_particles"),
        spawn_rate_expression: num_field_o(&rate_obj, "spawn_rate_expression"),
    })
    .map_err(|m| BlueprintError::new("INVALID_BLUEPRINT", format!("invalid emitter rate: {}", m)))?;

    let lifetime_obj = obj_field_o(&emitter, "lifetime").cloned().unwrap_or_else(|| {
        let mut o = Obj::new();
        o.insert("mode".into(), Json::Str("looping".into()));
        o.insert("active_time".into(), Json::Num(1.0));
        o
    });
    set_emitter_lifetime(&mut effect, LifetimeInput {
        mode: str_field_o(&lifetime_obj, "mode").unwrap_or("looping").to_string(),
        active_time: num_field_o(&lifetime_obj, "active_time"),
        delay_time: num_field_o(&lifetime_obj, "delay_time"),
        activation_expression: num_field_o(&lifetime_obj, "activation_expression"),
    })
    .map_err(|m| BlueprintError::new("INVALID_BLUEPRINT", format!("invalid emitter lifetime: {}", m)))?;

    let shape_obj = obj_field_o(&emitter, "shape").cloned().unwrap_or_else(|| {
        let mut o = Obj::new();
        o.insert("shape".into(), Json::Str("point".into()));
        o
    });
    set_emitter_shape(&mut effect, ShapeInput {
        shape: str_field_o(&shape_obj, "shape").unwrap_or("point").to_string(),
        offset: num_field_o(&shape_obj, "offset"),
        radius: num_field_o(&shape_obj, "radius"),
        half_dimensions: num_field_o(&shape_obj, "half_dimensions"),
        direction: num_field_o(&shape_obj, "direction"),
        surface_only: num_field_o(&shape_obj, "surface_only"),
        plane_normal: num_field_o(&shape_obj, "plane_normal"),
        custom: num_field_o(&shape_obj, "custom"),
    })
    .map_err(|m| BlueprintError::new("INVALID_BLUEPRINT", format!("invalid emitter shape: {}", m)))?;

    if let Some(local_space) = emitter.obj_get("local_space") {
        effect.components.insert("minecraft:emitter_local_space".to_string(), local_space.clone());
    }
    if let Some(init) = emitter.obj_get("initialization") {
        effect.components.insert("minecraft:emitter_initialization".to_string(), init.clone());
    }

    // --- particle ---
    let particle = obj_field(bp, "particle").cloned().unwrap_or_else(Obj::new);
    let particle_lifetime_obj = obj_field_o(&particle, "lifetime").cloned().unwrap_or_else(|| {
        let mut o = Obj::new();
        o.insert("mode".into(), Json::Str("expression".into()));
        o.insert("max_lifetime".into(), Json::Num(1.0));
        o
    });
    set_particle_lifetime(&mut effect, ParticleLifetimeInput {
        mode: str_field_o(&particle_lifetime_obj, "mode").unwrap_or("expression").to_string(),
        max_lifetime: num_field_o(&particle_lifetime_obj, "max_lifetime"),
        lifetime: num_field_o(&particle_lifetime_obj, "lifetime"),
        expiration_event: num_field_o(&particle_lifetime_obj, "expiration_event"),
    })
    .map_err(|m| BlueprintError::new("INVALID_BLUEPRINT", format!("invalid particle lifetime: {}", m)))?;

    if let Some(speed) = particle.obj_get("speed") {
        set_initial_speed(&mut effect, speed.clone());
    }
    if let Some(motion) = obj_field_o(&particle, "motion") {
        set_dynamic_motion(
            &mut effect,
            motion.obj_get("linear_acceleration").cloned(),
            motion.obj_get("linear_drag_coefficient").cloned(),
        );
    }
    if let Some(spin) = obj_field_o(&particle, "spin") {
        let mut spin_obj = Obj::new();
        if let Some(v) = spin.obj_get("rotation_rate") {
            spin_obj.insert("rotation_rate".to_string(), v.clone());
        }
        if let Some(v) = spin.obj_get("rotation") {
            spin_obj.insert("rotation".to_string(), v.clone());
        }
        effect.components.insert("minecraft:particle_initial_spin".to_string(), Json::Obj(spin_obj));
    }

    // --- appearance ---
    let appearance = obj_field(bp, "appearance").cloned().unwrap_or_else(Obj::new);
    if let Some(size) = appearance.obj_get("size") {
        let vec = match size {
            Json::Arr(arr) => arr.clone(),
            Json::Str(s) => coerce_vec(s, 2, "appearance.size").map_err(|m| BlueprintError::new("INVALID_BLUEPRINT", format!("invalid appearance.size: {}", m)))?,
            other => {
                return Err(BlueprintError::new("INVALID_BLUEPRINT", format!("appearance.size must be a vector, got {:?}", other)));
            }
        };
        set_billboard_size(&mut effect, Json::Arr(vec));
    }
    if appearance.obj_get("facing_camera_mode").is_some() || appearance.obj_get("custom_direction").is_some() {
        let mode = appearance.obj_get("facing_camera_mode").and_then(|v| v.as_str()).unwrap_or("rotate_xyz");
        let custom_direction = appearance.obj_get("custom_direction").cloned();
        set_billboard_facing(&mut effect, Json::Str(mode.to_string()), custom_direction);
    }
    if let Some(uv) = obj_field_o(&appearance, "uv") {
        set_billboard_uv(
            &mut effect,
            UvInput {
                texture_width: uv.obj_get("texture_width").cloned(),
                texture_height: uv.obj_get("texture_height").cloned(),
                uv: uv.obj_get("uv").cloned(),
                uv_size: uv.obj_get("uv_size").cloned(),
                flipbook: uv.obj_get("flipbook").cloned(),
            },
        );
    }
    if let Some(color) = appearance.obj_get("color") {
        set_tinting(&mut effect, color.clone());
    }
    if let Some(disc) = appearance.obj_get("disc") {
        effect.components.insert("minecraft:particle_appearance_disc".to_string(), disc.clone());
    }

    // --- extra components and events pass through untouched ---
    if let Some(components) = bp_obj.get("components") {
        if !matches!(components, Json::Obj(_)) {
            return Err(BlueprintError::new("INVALID_BLUEPRINT", "blueprint.components must be an object"));
        }
        if let Json::Obj(pairs) = components {
            for (id, value) in pairs.iter() {
                effect.components.insert(id.clone(), value.clone());
            }
        }
    }

    Ok(effect)
}

/// Serialize a built effect deterministically (canonical key order).
#[allow(dead_code)]
pub fn blueprint_to_document(bp: &Json) -> Result<Json, BlueprintError> {
    let effect = build_from_blueprint(bp)?;
    Ok(crate::model::effect_to_json(&effect))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::serialize_effect_document;

    fn full_blueprint() -> Json {
        let text = r#"{
            "identifier": "example:built",
            "material": "particles_add",
            "texture": "textures/particle/texture.png",
            "emitter": {
                "rate": { "mode": "steady", "spawn_rate": 12, "max_particles": 50 },
                "lifetime": { "mode": "looping", "active_time": 2, "delay_time": 1 },
                "shape": { "shape": "box", "offset": [0, 0, 0], "half_dimensions": [1, 1, 1] }
            },
            "particle": {
                "lifetime": { "mode": "expression", "max_lifetime": 1.5 },
                "speed": 2.0,
                "motion": { "linear_acceleration": [0, -0.5, 0], "linear_drag_coefficient": 0.1 },
                "spin": { "rotation_rate": 45 }
            },
            "appearance": {
                "size": "0.2,0.2",
                "facing_camera_mode": "lookat_xyz",
                "uv": { "texture_width": 64, "texture_height": 64, "uv": [0, 0], "uv_size": [4, 4] },
                "color": [1, 0.5, 0.25, 1]
            }
        }"#;
        crate::json::parse(text, "blueprint").unwrap()
    }

    #[test]
    fn a_full_blueprint_builds_a_complete_valid_effect() {
        let bp = full_blueprint();
        let effect = build_from_blueprint(&bp).unwrap();
        assert_eq!(crate::model::get_identifier(&effect).as_deref(), Some("example:built"));
        assert!(effect.components.obj_has("minecraft:emitter_rate_steady"));
        assert!(effect.components.obj_has("minecraft:emitter_shape_box"));
        assert!(effect.components.obj_has("minecraft:particle_appearance_billboard"));
    }

    #[test]
    fn blueprint_output_is_deterministic() {
        let bp = full_blueprint();
        let e1 = build_from_blueprint(&bp).unwrap();
        let e2 = build_from_blueprint(&bp).unwrap();
        assert_eq!(serialize_effect_document(&e1), serialize_effect_document(&e2));
    }

    #[test]
    fn minimal_blueprint_applies_documented_defaults() {
        let text = r#"{
            "identifier": "example:min",
            "material": "particles_add",
            "texture": "textures/particle/texture.png"
        }"#;
        let bp = crate::json::parse(text, "bp").unwrap();
        let effect = build_from_blueprint(&bp).unwrap();
        assert!(effect.components.obj_has("minecraft:emitter_rate_steady"));
        assert!(effect.components.obj_has("minecraft:emitter_shape_point"));
        assert!(effect.components.obj_has("minecraft:particle_lifetime_expression"));
    }

    #[test]
    fn missing_required_blueprint_fields_are_errors() {
        let bp = crate::json::parse(r#"{"identifier": "a:b"}"#, "bp").unwrap();
        let err = build_from_blueprint(&bp);
        assert!(err.is_err());
    }

    #[test]
    fn extra_components_and_events_pass_through_the_blueprint() {
        let bp = crate::json::parse(r#"{
            "identifier": "a:b",
            "material": "particles_add",
            "texture": "textures/particle/tex.png",
            "components": { "my_mod:extra": { "x": 1 } },
            "events": { "on_expire": { "sequence": [] } }
        }"#, "bp").unwrap();
        let effect = build_from_blueprint(&bp).unwrap();
        assert!(effect.components.obj_has("my_mod:extra"));
        assert!(effect.particle_effect.as_obj().unwrap().has("events"));
        let doc = serialize_effect_document(&effect);
        assert!(doc.contains("on_expire"));
    }

    #[test]
    fn instant_once_blueprint_variants_validate() {
        let text = r#"{
            "identifier": "example:inst",
            "material": "particles_add",
            "texture": "textures/particle/tex.png",
            "emitter": {
                "rate": { "mode": "instant", "num_particles": 8 },
                "lifetime": { "mode": "once", "active_time": 0.5 }
            }
        }"#;
        let bp = crate::json::parse(text, "bp").unwrap();
        let effect = build_from_blueprint(&bp).unwrap();
        assert!(effect.components.obj_has("minecraft:emitter_rate_instant"));
        assert!(effect.components.obj_has("minecraft:emitter_lifetime_once"));
    }
}
