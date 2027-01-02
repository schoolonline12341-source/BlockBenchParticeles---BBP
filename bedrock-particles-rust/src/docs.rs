//! Documentation payloads: component schema, blueprint schema, envelope
//! contract, capabilities. Mirrors the Node.js core's `docs.js`.

use crate::components::{components_in_group, registry};
use crate::json::{Json, Obj};

pub fn component_schema() -> Json {
    let mut out = Obj::new();
    out.insert("component_schemas".into(), Json::Arr(
        registry()
            .into_iter()
            .map(|c| {
                let mut item = Obj::new();
                item.insert("id".into(), Json::Str(c.id.into()));
                item.insert("category".into(), Json::Str(c.category.into()));
                item.insert("confidence".into(), Json::Str(match c.confidence {
                    crate::components::Confidence::Verified => "verified".to_string(),
                    crate::components::Confidence::BestEffort => "best-effort".to_string(),
                }));
                if let Some(group) = c.conflict_group {
                    item.insert("conflict_group".into(), Json::Str(group.into()));
                } else {
                    item.insert("conflict_group".into(), Json::Null);
                }
                let fields: Vec<Json> = c
                    .fields
                    .iter()
                    .map(|f| {
                        let mut f_obj = Obj::new();
                        f_obj.insert("name".into(), Json::Str(f.name.into()));
                        f_obj.insert("type".into(), Json::Str(f.type_.into()));
                        f_obj.insert("required".into(), Json::Bool(f.required));
                        if !f.description.is_empty() {
                            f_obj.insert("description".into(), Json::Str(f.description.into()));
                        }
                        if let Some(min) = f.min {
                            f_obj.insert("min".into(), Json::Num(min));
                        }
                        if !f.enum_values.is_empty() {
                            f_obj.insert("enum".into(), Json::Arr(f.enum_values.iter().map(|e| Json::Str((*e).into())).collect()));
                        }
                        Json::Obj(f_obj)
                    })
                    .collect();
                item.insert("fields".into(), Json::Arr(fields));
                Json::Obj(item)
            })
            .collect(),
    ));
    Json::Obj(out)
}

pub fn blueprint_schema() -> Json {
    let mut properties = Obj::new();

    let mut identifier = Obj::new();
    identifier.insert("type".into(), Json::Str("string".into()));
    identifier.insert("description".into(), Json::Str("Namespaced identifier, e.g. my_mod:magic_spark".into()));
    properties.insert("identifier".into(), Json::Obj(identifier));

    let mut material = Obj::new();
    material.insert("type".into(), Json::Str("string".into()));
    material.insert("enum".into(), Json::Arr(
        ["particles_add", "particles_alpha", "particles_blend", "particles_emissive"]
            .iter()
            .map(|m| Json::Str((*m).into()))
            .collect(),
    ));
    properties.insert("material".into(), Json::Obj(material));

    let mut texture = Obj::new();
    texture.insert("type".into(), Json::Str("string".into()));
    texture.insert("description".into(), Json::Str("Pack-relative texture path without .png suffix".into()));
    properties.insert("texture".into(), Json::Obj(texture));

    // emitter
    let mut rate_props = Obj::new();
    let mut mode = Obj::new();
    mode.insert("type".into(), Json::Str("string".into()));
    mode.insert("enum".into(), Json::Arr(["instant", "steady", "manual"].iter().map(|s| Json::Str((*s).into())).collect()));
    rate_props.insert("mode".into(), Json::Obj(mode));
    for key in ["num_particles", "spawn_rate", "max_particles", "spawn_rate_expression"] {
        rate_props.insert(key.into(), Json::Obj(Obj::new()));
    }
    let mut rate = Obj::new();
    rate.insert("type".into(), Json::Str("object".into()));
    rate.insert("properties".into(), Json::Obj(rate_props));

    let mut lifetime_props = Obj::new();
    let mut lt_mode = Obj::new();
    lt_mode.insert("type".into(), Json::Str("string".into()));
    lt_mode.insert("enum".into(), Json::Arr(["once", "looping", "expression"].iter().map(|s| Json::Str((*s).into())).collect()));
    lifetime_props.insert("mode".into(), Json::Obj(lt_mode));
    let mut active_time = Obj::new();
    active_time.insert("type".into(), Json::Str("number".into()));
    lifetime_props.insert("active_time".into(), Json::Obj(active_time));
    let mut delay_time = Obj::new();
    delay_time.insert("type".into(), Json::Str("number".into()));
    lifetime_props.insert("delay_time".into(), Json::Obj(delay_time));
    let mut act_expr = Obj::new();
    act_expr.insert("type".into(), Json::Str("string".into()));
    lifetime_props.insert("activation_expression".into(), Json::Obj(act_expr));
    let mut lifetime = Obj::new();
    lifetime.insert("type".into(), Json::Str("object".into()));
    lifetime.insert("properties".into(), Json::Obj(lifetime_props));

    let mut shape_props = Obj::new();
    let mut sh_mode = Obj::new();
    sh_mode.insert("type".into(), Json::Str("string".into()));
    sh_mode.insert("enum".into(), Json::Arr(["point", "sphere", "box", "disc", "custom"].iter().map(|s| Json::Str((*s).into())).collect()));
    shape_props.insert("shape".into(), Json::Obj(sh_mode));
    shape_props.insert("offset".into(), Json::Obj(Obj::new()));
    let mut sh_radius = Obj::new();
    sh_radius.insert("type".into(), Json::Str("number".into()));
    shape_props.insert("radius".into(), Json::Obj(sh_radius));
    shape_props.insert("half_dimensions".into(), Json::Obj(Obj::new()));
    shape_props.insert("direction".into(), Json::Obj(Obj::new()));
    let mut sh_surface = Obj::new();
    sh_surface.insert("type".into(), Json::Str("boolean".into()));
    shape_props.insert("surface_only".into(), Json::Obj(sh_surface));
    shape_props.insert("plane_normal".into(), Json::Obj(Obj::new()));
    let mut custom = Obj::new();
    custom.insert("type".into(), Json::Str("object".into()));
    shape_props.insert("custom".into(), Json::Obj(custom));
    let mut shape = Obj::new();
    shape.insert("type".into(), Json::Str("object".into()));
    shape.insert("properties".into(), Json::Obj(shape_props));

    let mut emitter_props = Obj::new();
    emitter_props.insert("rate".into(), Json::Obj(rate));
    emitter_props.insert("lifetime".into(), Json::Obj(lifetime));
    emitter_props.insert("shape".into(), Json::Obj(shape));
    let mut local_space = Obj::new();
    local_space.insert("type".into(), Json::Str("object".into()));
    emitter_props.insert("local_space".into(), Json::Obj(local_space));
    let mut initialization = Obj::new();
    initialization.insert("type".into(), Json::Str("object".into()));
    emitter_props.insert("initialization".into(), Json::Obj(initialization));
    let mut emitter = Obj::new();
    emitter.insert("type".into(), Json::Str("object".into()));
    emitter.insert("properties".into(), Json::Obj(emitter_props));

    // particle
    let mut p_lifetime_props = Obj::new();
    let mut p_mode = Obj::new();
    p_mode.insert("type".into(), Json::Str("string".into()));
    p_mode.insert("enum".into(), Json::Arr(["expression", "constant", "events"].iter().map(|s| Json::Str((*s).into())).collect()));
    p_lifetime_props.insert("mode".into(), Json::Obj(p_mode));
    p_lifetime_props.insert("max_lifetime".into(), Json::Obj(Obj::new()));
    let mut p_lifetime_const = Obj::new();
    p_lifetime_const.insert("type".into(), Json::Str("number".into()));
    p_lifetime_props.insert("lifetime".into(), Json::Obj(p_lifetime_const));
    let mut p_lifetime_event = Obj::new();
    p_lifetime_event.insert("type".into(), Json::Str("string".into()));
    p_lifetime_props.insert("expiration_event".into(), Json::Obj(p_lifetime_event));
    let mut p_lifetime = Obj::new();
    p_lifetime.insert("type".into(), Json::Str("object".into()));
    p_lifetime.insert("properties".into(), Json::Obj(p_lifetime_props));
    let mut speed = Obj::new();
    speed.insert("description".into(), Json::Str("number or Molang expression".into()));
    let mut motion_props = Obj::new();
    motion_props.insert("linear_acceleration".into(), Json::Obj(Obj::new()));
    let mut drag = Obj::new();
    drag.insert("type".into(), Json::Str("number".into()));
    motion_props.insert("linear_drag_coefficient".into(), Json::Obj(drag));
    let mut motion = Obj::new();
    motion.insert("type".into(), Json::Str("object".into()));
    motion.insert("properties".into(), Json::Obj(motion_props));
    let mut spin_props = Obj::new();
    spin_props.insert("rotation_rate".into(), Json::Obj(Obj::new()));
    spin_props.insert("rotation".into(), Json::Obj(Obj::new()));
    let mut spin = Obj::new();
    spin.insert("type".into(), Json::Str("object".into()));
    spin.insert("properties".into(), Json::Obj(spin_props));
    let mut particle_props = Obj::new();
    particle_props.insert("lifetime".into(), Json::Obj(p_lifetime));
    particle_props.insert("speed".into(), Json::Obj(speed));
    particle_props.insert("motion".into(), Json::Obj(motion));
    particle_props.insert("spin".into(), Json::Obj(spin));
    let mut particle = Obj::new();
    particle.insert("type".into(), Json::Str("object".into()));
    particle.insert("properties".into(), Json::Obj(particle_props));

    // appearance
    let mut fcm = Obj::new();
    fcm.insert("type".into(), Json::Str("string".into()));
    fcm.insert("enum".into(), Json::Arr(
        ["rotate_xyz", "lookat_xyz", "lookat_y", "direction_x", "direction_y", "direction_z"]
            .iter()
            .map(|s| Json::Str((*s).into()))
            .collect(),
    ));
    let mut uv_props = Obj::new();
    let mut tw = Obj::new();
    tw.insert("type".into(), Json::Str("number".into()));
    uv_props.insert("texture_width".into(), Json::Obj(tw));
    let mut th = Obj::new();
    th.insert("type".into(), Json::Str("number".into()));
    uv_props.insert("texture_height".into(), Json::Obj(th));
    uv_props.insert("uv".into(), Json::Obj(Obj::new()));
    uv_props.insert("uv_size".into(), Json::Obj(Obj::new()));
    let custom_direction = Obj::new();
    let mut flipbook = Obj::new();
    flipbook.insert("type".into(), Json::Str("object".into()));
    uv_props.insert("flipbook".into(), Json::Obj(flipbook));
    let mut uv = Obj::new();
    uv.insert("type".into(), Json::Str("object".into()));
    uv.insert("properties".into(), Json::Obj(uv_props));
    let mut disc = Obj::new();
    disc.insert("type".into(), Json::Str("object".into()));
    let mut appearance_props = Obj::new();
    appearance_props.insert("size".into(), Json::Obj(Obj::new()));
    appearance_props.insert("facing_camera_mode".into(), Json::Obj(fcm));
    appearance_props.insert("custom_direction".into(), Json::Obj(custom_direction));
    appearance_props.insert("uv".into(), Json::Obj(uv));
    appearance_props.insert("color".into(), Json::Obj(Obj::new()));
    appearance_props.insert("disc".into(), Json::Obj(disc));
    let mut appearance = Obj::new();
    appearance.insert("type".into(), Json::Str("object".into()));
    appearance.insert("properties".into(), Json::Obj(appearance_props));

    let mut extra_components = Obj::new();
    extra_components.insert("type".into(), Json::Str("object".into()));
    extra_components.insert("description".into(), Json::Str("extra components added verbatim".into()));

    let mut events = Obj::new();
    events.insert("type".into(), Json::Str("object".into()));
    events.insert("description".into(), Json::Str("particle_effect.events definitions".into()));

    properties.insert("emitter".into(), Json::Obj(emitter));
    properties.insert("particle".into(), Json::Obj(particle));
    properties.insert("appearance".into(), Json::Obj(appearance));
    properties.insert("components".into(), Json::Obj(extra_components));
    properties.insert("events".into(), Json::Obj(events));

    let mut schema = Obj::new();
    schema.insert("type".into(), Json::Str("object".into()));
    schema.insert("required".into(), Json::Arr(vec![Json::Str("identifier".into()), Json::Str("material".into()), Json::Str("texture".into())]));
    schema.insert("properties".into(), Json::Obj(properties));

    let mut out = Obj::new();
    out.insert("blueprint_schema".into(), Json::Obj(schema));
    Json::Obj(out)
}

pub fn envelope_schema() -> Json {
    let mut out = Obj::new();
    let mut envelope = Obj::new();
    let mut success = Obj::new();
    success.insert("ok".into(), Json::Bool(true));
    success.insert("data".into(), Json::Str("any".into()));
    let mut error = Obj::new();
    error.insert("ok".into(), Json::Bool(false));
    let mut err_obj = Obj::new();
    err_obj.insert("code".into(), Json::Str("string".into()));
    err_obj.insert("message".into(), Json::Str("string".into()));
    err_obj.insert("details".into(), Json::Str("object".into()));
    error.insert("error".into(), Json::Obj(err_obj));
    envelope.insert("success".into(), Json::Obj(success));
    envelope.insert("error".into(), Json::Obj(error));
    envelope.insert(
        "error_codes".into(),
        Json::Arr(
            ["INVALID_JSON", "DUPLICATE_KEY", "UNSUPPORTED_FORMAT_VERSION", "MISSING_IDENTIFIER", "INVALID_IDENTIFIER", "UNKNOWN_COMPONENT", "MISSING_COMPONENT_GROUP", "INVALID_MOLANG", "UNSAFE_PATH", "VALIDATION_ERROR", "NOT_FOUND", "LOCKED", "FILE_TOO_LARGE"]
                .iter()
                .map(|s| Json::Str((*s).into()))
                .collect(),
        ),
    );
    out.insert("envelope".into(), Json::Obj(envelope));
    Json::Obj(out)
}

pub fn capabilities() -> Json {
    let mut out = Obj::new();
    out.insert("tool".into(), Json::Str("bedrock-particles".into()));
    out.insert("version".into(), Json::Str(env!("CARGO_PKG_VERSION").into()));
    out.insert("format_versions".into(), Json::Arr(vec![Json::Str("1.10.0".into())]));
    out.insert("default_format_version".into(), Json::Str("1.10.0".into()));

    let mut units = Obj::new();
    for (k, v) in [
        ("time", "seconds"),
        ("position", "meters/blocks"),
        ("velocity", "meters per second"),
        ("acceleration", "meters per second squared"),
        ("rotation", "degrees"),
        ("size", "meters"),
        ("color", "0..1 per channel"),
    ] {
        units.insert(k.to_string(), Json::Str(v.to_string()));
    }
    out.insert("units".into(), Json::Obj(units));

    out.insert("materials".into(), Json::Arr(
        ["particles_add", "particles_alpha", "particles_blend", "particles_emissive"]
            .iter()
            .map(|m| Json::Str((*m).into()))
            .collect(),
    ));
    out.insert("facing_camera_modes".into(), Json::Arr(
        ["rotate_xyz", "lookat_xyz", "lookat_y", "direction_x", "direction_y", "direction_z"]
            .iter()
            .map(|s| Json::Str((*s).into()))
            .collect(),
    ));
    out.insert("direction_modes".into(), Json::Arr(["custom", "velocity", "emitter_direction"].iter().map(|s| Json::Str((*s).into())).collect()));
    out.insert("known_molang_variable_roots".into(), Json::Arr(["this", "q", "variable"].iter().map(|s| Json::Str((*s).into())).collect()));
    out.insert("known_molang_functions".into(), Json::Arr(
        crate::molang::KNOWN_MOLANG_FUNCTIONS.iter().map(|f| Json::Str((*f).into())).collect(),
    ));
    out.insert("commands".into(), Json::Arr(vec![
        Json::Str("pack init|show|validate|export".into()),
        Json::Str("particle new|show|remove|set-render|validate".into()),
        Json::Str("component add|remove|set|show".into()),
        Json::Str("emitter set-rate|set-lifetime|set-shape|show".into()),
        Json::Str("appearance set-size|set-billboard|set-uv|set-color|show".into()),
        Json::Str("molang validate".into()),
        Json::Str("build".into()),
        Json::Str("import particle".into()),
        Json::Str("export particle".into()),
        Json::Str("capabilities".into()),
        Json::Str("schema components|blueprint|envelope|cli".into()),
    ]));

    let mut components = Vec::new();
    for c in registry() {
        let mut item = Obj::new();
        item.insert("id".into(), Json::Str(c.id.into()));
        item.insert("category".into(), Json::Str(c.category.into()));
        item.insert("summary".into(), Json::Str(c.summary.into()));
        item.insert("confidence".into(), Json::Str(match c.confidence {
            crate::components::Confidence::Verified => "verified".to_string(),
            crate::components::Confidence::BestEffort => "best-effort".to_string(),
        }));
        if let Some(vt) = c.value_type {
            item.insert("value_type".into(), Json::Str(vt.into()));
        } else {
            item.insert("value_type".into(), Json::Str("object".into()));
        }
        if let Some(group) = c.conflict_group {
            item.insert("conflict_group".into(), Json::Str(group.into()));
        } else {
            item.insert("conflict_group".into(), Json::Null);
        }
        let fields: Vec<Json> = c
            .fields
            .iter()
            .map(|f| {
                let mut f_obj = Obj::new();
                f_obj.insert("name".into(), Json::Str(f.name.into()));
                f_obj.insert("type".into(), Json::Str(f.type_.into()));
                f_obj.insert("required".into(), Json::Bool(f.required));
                if !f.description.is_empty() {
                    f_obj.insert("description".into(), Json::Str(f.description.into()));
                }
                if let Some(min) = f.min {
                    f_obj.insert("min".into(), Json::Num(min));
                }
                if !f.enum_values.is_empty() {
                    f_obj.insert("enum".into(), Json::Arr(f.enum_values.iter().map(|e| Json::Str((*e).into())).collect()));
                }
                Json::Obj(f_obj)
            })
            .collect();
        item.insert("fields".into(), Json::Arr(fields));
        components.push(Json::Obj(item));
    }
    out.insert("components".into(), Json::Arr(components));

    let mut typed = Obj::new();
    typed.insert("emitter_rate_modes".into(), Json::Arr(components_in_group("rate").iter().map(|s| Json::Str((*s).into())).collect()));
    typed.insert("emitter_lifetime_modes".into(), Json::Arr(components_in_group("emitter_lifetime").iter().map(|s| Json::Str((*s).into())).collect()));
    typed.insert("particle_lifetime_modes".into(), Json::Arr(components_in_group("particle_lifetime").iter().map(|s| Json::Str((*s).into())).collect()));
    typed.insert("emitter_shapes".into(), Json::Arr(components_in_group("shape").iter().map(|s| Json::Str((*s).into())).collect()));
    out.insert("typed_operations".into(), Json::Obj(typed));

    let mut exit_codes = Obj::new();
    exit_codes.insert("0".into(), Json::Str("success".into()));
    exit_codes.insert("1".into(), Json::Str("usage/IO/internal error".into()));
    exit_codes.insert("2".into(), Json::Str("validation error".into()));
    out.insert("exit_codes".into(), Json::Obj(exit_codes));

    let mut envelope = Obj::new();
    envelope.insert("success".into(), Json::Str("{\"ok\":true,\"data\":...}".into()));
    envelope.insert("error".into(), Json::Str("{\"ok\":false,\"error\":{\"code\",\"message\",\"details\"}}".into()));
    out.insert("output_envelope".into(), Json::Obj(envelope));

    Json::Obj(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_schema_has_all_components() {
        let schema = component_schema();
        let list = schema.obj_get("component_schemas").unwrap().as_arr().unwrap();
        assert_eq!(list.len(), 25);
        assert!(list.iter().any(|c| c.obj_get("id").unwrap().as_str() == Some("minecraft:emitter_rate_steady")));
    }

    #[test]
    fn component_schema_field_shape_is_stable() {
        let schema = component_schema();
        let list = schema.obj_get("component_schemas").unwrap().as_arr().unwrap();
        let first = list[0].obj_get("fields").unwrap().as_arr().unwrap();
        // field objects: name, type, required, min, description (no enum when empty)
        assert!(first[0].obj_has("name"));
        assert!(first[0].obj_has("type"));
        assert!(first[0].obj_has("required"));
        assert!(first[0].obj_has("min"));
        assert!(first[0].obj_has("description"));
        assert!(!first[0].obj_has("enum"));
    }

    #[test]
    fn blueprint_schema_shape_is_stable() {
        let schema = blueprint_schema();
        let bp = schema.obj_get("blueprint_schema").unwrap();
        assert!(bp.obj_has("required"));
        assert!(bp.obj_has("properties"));
        let props = bp.obj_get("properties").unwrap();
        assert!(props.obj_has("identifier"));
        assert!(props.obj_has("material"));
        assert!(props.obj_has("texture"));
        assert!(props.obj_has("emitter"));
        assert!(props.obj_has("particle"));
        assert!(props.obj_has("appearance"));
    }

    #[test]
    fn envelope_schema_shape_is_stable() {
        let schema = envelope_schema();
        let env = schema.obj_get("envelope").unwrap();
        assert!(env.obj_has("success"));
        assert!(env.obj_has("error"));
        assert!(env.obj_has("error_codes"));
    }

    #[test]
    fn capabilities_shape_is_stable() {
        let cap = capabilities();
        assert!(cap.obj_has("tool"));
        assert!(cap.obj_has("version"));
        assert!(cap.obj_has("format_versions"));
        assert!(cap.obj_has("materials"));
        assert!(cap.obj_has("commands"));
        assert!(cap.obj_has("known_molang_functions"));
        assert!(cap.obj_has("known_molang_variable_roots"));
        assert!(cap.obj_has("components"));
        assert!(cap.obj_has("typed_operations"));
    }
}
