//! Validation of canonical particle documents and whole projects.
//! Mirrors the Node.js core's `validation.js`: stable machine-readable
//! findings with severity error/warning.

use std::path::Path;

use crate::components::{get_schema, registry, ComponentSchema};
use crate::json::Json;
use crate::model::{Effect, SUPPORTED_FORMAT_VERSIONS};
use crate::molang::validate as validate_molang;
use crate::util::assert_safe_relative_path;

#[derive(Debug, Clone)]
pub struct Finding {
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
    pub path: String,
}

impl Finding {
    fn error(code: &'static str, message: String, path: &str) -> Self {
        Finding { severity: "error", code, message, path: path.to_string() }
    }
    fn warning(code: &'static str, message: String, path: &str) -> Self {
        Finding { severity: "warning", code, message, path: path.to_string() }
    }
}

#[allow(dead_code)]
pub const KNOWN_MATERIALS: [&str; 4] = ["particles_add", "particles_alpha", "particles_blend", "particles_emissive"];

/// Matches the Node core's IDENTIFIER_RE: `^[a-z0-9_-]+:[a-z0-9_./-]+$`
fn is_valid_identifier(identifier: &str) -> bool {
    let mut it = identifier.split(':');
    let ns = it.next().unwrap_or("");
    let path = it.next().unwrap_or("");
    if it.next().is_some() || ns.is_empty() || path.is_empty() {
        return false;
    }
    let ok_seg = |s: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' || c == '/' || c == '.')
    };
    ok_seg(ns) && ok_seg(path)
}

fn is_plain_object(v: &Json) -> bool {
    matches!(v, Json::Obj(_))
}

#[derive(Debug, Clone, Default)]
pub struct ValidationResult {
    pub ok: bool,
    pub errors: Vec<Finding>,
    pub warnings: Vec<Finding>,
    #[allow(dead_code)]
    pub findings: Vec<Finding>,
}

fn check_number(
    out: &mut Vec<Finding>,
    value: &Json,
    field_path: &str,
    min: f64,
    max: f64,
    allow_expression: bool,
) {
    if allow_expression {
        if let Json::Str(s) = value {
            if !s.trim().is_empty() {
                let r = validate_molang(s);
                for e in &r.errors {
                    out.push(Finding::error("INVALID_MOLANG", format!("Molang syntax error in {}: {}", field_path, e.message), field_path));
                }
                for w in &r.warnings {
                    out.push(Finding::warning(w.code, format!("{} (in {})", w.message, field_path), field_path));
                }
                return;
            }
        }
    }
    match value {
        Json::Str(_) => out.push(Finding::error(
            "INVALID_NUMBER",
            format!("{} must be a number or Molang expression, got string {:?}", field_path, value),
            field_path,
        )),
        Json::Num(n) if n.is_finite() => {
            if *n < min || *n > max {
                out.push(Finding::error(
                    "INVALID_NUMBER_RANGE",
                    format!("{} must be within [{}, {}], got {}", field_path, min, max, n),
                    field_path,
                ));
            }
        }
        v => out.push(Finding::error(
            "INVALID_NUMBER",
            format!("{} must be a finite number, got {:?}", field_path, v),
            field_path,
        )),
    }
}

fn check_vec(out: &mut Vec<Finding>, value: &Json, field_path: &str, length: usize) {
    let arr = match value.as_arr() {
        Some(a) => a,
        None => {
            out.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be an array of {} values", field_path, length), field_path));
            return;
        }
    };
    if arr.len() != length {
        out.push(Finding::error(
            "INVALID_VECTOR_LENGTH",
            format!("{} must have exactly {} components, got {}", field_path, length, arr.len()),
            field_path,
        ));
        return;
    }
    for (i, item) in arr.iter().enumerate() {
        match item {
            Json::Num(n) if n.is_finite() => {}
            Json::Str(_) => {}
            _v => out.push(Finding::error(
                "INVALID_FIELD_TYPE",
                format!("{}[{}] must be a number or Molang expression", field_path, i),
                &format!("{}[{}]", field_path, i),
            )),
        }
    }
}

fn check_color(out: &mut Vec<Finding>, value: &Json, field_path: &str) {
    if let Some(arr) = value.as_arr() {
        if arr.len() != 3 && arr.len() != 4 {
            out.push(Finding::error(
                "INVALID_COLOR",
                format!("{} color array must have 3 or 4 components, got {}", field_path, arr.len()),
                field_path,
            ));
            return;
        }
        for (i, c) in arr.iter().enumerate() {
            match c {
                Json::Num(n) if n.is_finite() && (0.0..=1.0).contains(n) => {}
                _ => out.push(Finding::error(
                    "INVALID_NUMBER_RANGE",
                    format!("{}[{}] color components must be numbers in [0, 1]", field_path, i),
                    &format!("{}[{}]", field_path, i),
                )),
            }
        }
        return;
    }
    if is_plain_object(value) {
        if value.obj_get("interpolant").and_then(|v| v.as_str()).is_none() {
            out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.interpolant must be a string", field_path), &format!("{}.interpolant", field_path)));
        }
        if !matches!(value.obj_get("gradient"), Some(Json::Obj(_))) {
            out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.gradient must be an object mapping stops to colors", field_path), &format!("{}.gradient", field_path)));
        }
        return;
    }
    out.push(Finding::error(
        "INVALID_COLOR",
        format!("{} must be an [r,g,b,a] array or a {{interpolant, gradient}} object", field_path),
        field_path,
    ));
}

fn check_field(out: &mut Vec<Finding>, value: &Json, field: &crate::components::FieldSchema, field_path: &str) {
    let min = field.min.unwrap_or(f64::NEG_INFINITY);
    match field.type_ {
        "boolean" => {
            if !matches!(value, Json::Bool(_)) {
                out.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be a boolean", field_path), field_path));
            }
        }
        "string" | "identifier" => {
            let ok = matches!(value, Json::Str(s) if !s.is_empty());
            if !ok {
                out.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be a non-empty string", field_path), field_path));
            }
            if field.type_ == "identifier" && ok {
                if let Json::Str(s) = value {
                    if !is_valid_identifier(s) {
                        out.push(Finding::error("INVALID_IDENTIFIER", format!("{} is not a valid namespaced identifier: {}", field_path, s), field_path));
                    }
                }
            }
        }
        "expression" => {
            match value {
                Json::Str(s) => {
                    let r = validate_molang(s);
                    for e in &r.errors {
                        out.push(Finding::error("INVALID_MOLANG", format!("{}: {}", field_path, e.message), field_path));
                    }
                    for w in &r.warnings {
                        out.push(Finding::warning(w.code, format!("{} (in {})", w.message, field_path), field_path));
                    }
                }
                _ => out.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be a Molang expression string", field_path), field_path)),
            }
        }
        "vec3" => check_vec(out, value, field_path, 3),
        "vec2" => check_vec(out, value, field_path, 2),
        "color" => check_color(out, value, field_path),
        "number" => check_number(out, value, field_path, min, f64::INFINITY, false),
        "number|expression" => check_number(out, value, field_path, min, f64::INFINITY, true),
        "identifier[]" => {
            let arr = match value.as_arr() {
                Some(a) => a,
                None => {
                    out.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be an array of block identifiers", field_path), field_path));
                    return;
                }
            };
            for item in arr {
                if !item.as_str().map(|s| is_valid_identifier(s)).unwrap_or(false) {
                    out.push(Finding::error("INVALID_IDENTIFIER", format!("{} contains invalid block identifier {:?}", field_path, item), field_path));
                }
            }
        }
        _ => {}
    }
}

fn check_component_deep(out: &mut Vec<Finding>, id: &str, value: &Json, field_path: &str) {
    if !is_plain_object(value) {
        if id == "minecraft:particle_initial_speed" {
            check_number(out, value, field_path, 0.0, f64::INFINITY, false);
            return;
        }
        out.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be an object", field_path), field_path));
        return;
    }
    if id == "minecraft:particle_appearance_billboard" {
        if let Some(uv) = value.obj_get("uv") {
            if !is_plain_object(uv) {
                out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.uv must be an object", field_path), &format!("{}.uv", field_path)));
            } else {
                let uv_path = format!("{}.uv", field_path);
                if let Some(w) = uv.obj_get("texture_width") {
                    check_number(out, w, &format!("{}.texture_width", uv_path), 1.0, f64::INFINITY, false);
                }
                if let Some(h) = uv.obj_get("texture_height") {
                    check_number(out, h, &format!("{}.texture_height", uv_path), 1.0, f64::INFINITY, false);
                }
                if let Some(u) = uv.obj_get("uv") {
                    check_vec(out, u, &format!("{}.uv", uv_path), 2);
                }
                if let Some(s) = uv.obj_get("uv_size") {
                    check_vec(out, s, &format!("{}.uv_size", uv_path), 2);
                }
                if let Some(flip) = uv.obj_get("flipbook") {
                    if !is_plain_object(flip) {
                        out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.flipbook must be an object", uv_path), &format!("{}.flipbook", uv_path)));
                    } else {
                        let fp = format!("{}.flipbook", uv_path);
                        for key in ["base_UV", "size_UV", "step_UV"] {
                            if let Some(v) = flip.obj_get(key) {
                                check_vec(out, v, &format!("{}.{}", fp, key), 2);
                            }
                        }
                        if let Some(m) = flip.obj_get("max_frame") {
                            check_number(out, m, &format!("{}.max_frame", fp), 0.0, f64::INFINITY, false);
                        }
                        if let Some(s) = flip.obj_get("stretch_to_lifetime") {
                            if !matches!(s, Json::Bool(_)) {
                                out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.stretch_to_lifetime must be a boolean", fp), &format!("{}.stretch_to_lifetime", fp)));
                            }
                        }
                    }
                }
            }
        }
        if let Some(dir) = value.obj_get("direction") {
            if !is_plain_object(dir) {
                out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.direction must be an object", field_path), &format!("{}.direction", field_path)));
            } else {
                if let Some(m) = dir.obj_get("mode") {
                    if !m.as_str().is_some() {
                        out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.direction.mode must be a string", field_path), &format!("{}.direction.mode", field_path)));
                    }
                }
                if let Some(c) = dir.obj_get("custom_direction") {
                    check_vec(out, c, &format!("{}.direction.custom_direction", field_path), 3);
                }
            }
        }
    } else if id == "minecraft:particle_appearance_tinting" {
        match value.obj_get("color") {
            None => out.push(Finding::error("INVALID_FIELD_TYPE", format!("{}.color is required", field_path), &format!("{}.color", field_path))),
            Some(c) => check_color(out, c, &format!("{}.color", field_path)),
        }
    } else if id == "minecraft:particle_initial_spin" {
        if value.obj_get("rotation_rate").is_none() && value.obj_get("rotation").is_none() {
            out.push(Finding::warning("MISSING_FIELD", format!("{} should set at least one of rotation_rate or rotation", field_path), field_path));
        }
        if let Some(v) = value.obj_get("rotation_rate") {
            check_number(out, v, &format!("{}.rotation_rate", field_path), f64::NEG_INFINITY, f64::INFINITY, true);
        }
        if let Some(v) = value.obj_get("rotation") {
            check_number(out, v, &format!("{}.rotation", field_path), f64::NEG_INFINITY, f64::INFINITY, true);
        }
    }
}

fn check_texture_path(out: &mut Vec<Finding>, texture: &str, field_path: &str) {
    if let Err(e) = assert_safe_relative_path(texture, "texture path") {
        out.push(Finding::error("UNSAFE_TEXTURE_PATH", e.message.clone(), field_path));
        return;
    }
    if !texture.starts_with("textures/") {
        out.push(Finding::warning("TEXTURE_PATH_CONVENTION", format!("texture {:?} does not start with 'textures/' (Bedrock convention)", texture), field_path));
    }
}

pub fn validate_effect(effect: &Effect, texture_root: Option<&Path>) -> ValidationResult {
    let mut items: Vec<Finding> = Vec::new();

    if !SUPPORTED_FORMAT_VERSIONS.contains(&effect.format_version.as_str()) {
        items.push(Finding::error("UNSUPPORTED_FORMAT_VERSION", format!("unsupported format_version {}", effect.format_version), "$.format_version"));
    }

    // --- description ---
    let identifier_path = "$.particle_effect.description.identifier";
    match effect.description.obj_get("identifier") {
        None => items.push(Finding::error("MISSING_IDENTIFIER", "'particle_effect.description.identifier' is required".into(), identifier_path)),
        Some(Json::Str(s)) => {
            if !is_valid_identifier(s) {
                items.push(Finding::error("INVALID_IDENTIFIER", format!("identifier {:?} is not a valid namespaced identifier (ns:path)", s), identifier_path));
            } else if s.split(':').next() == Some("minecraft") {
                items.push(Finding::warning("RESERVED_NAMESPACE", "identifier uses the reserved 'minecraft:' namespace; custom effects should use a custom namespace".into(), identifier_path));
            }
        }
        Some(_) => items.push(Finding::error("INVALID_IDENTIFIER", "identifier must be a string".into(), identifier_path)),
    }

    let render_path = "$.particle_effect.description.basic_render_parameters";
    match effect.description.obj_get("basic_render_parameters") {
        None | Some(Json::Null) => items.push(Finding::error("MISSING_RENDER_PARAMETERS", "'particle_effect.description.basic_render_parameters' is required".into(), render_path)),
        Some(render) => {
            if !is_plain_object(render) {
                items.push(Finding::error("INVALID_FIELD_TYPE", "'basic_render_parameters' must be an object".into(), render_path));
            } else {
                let mat_path = "$.particle_effect.description.basic_render_parameters.material";
                match render.obj_get("material") {
                    Some(Json::Str(m)) if !m.is_empty() => {
                        if !KNOWN_MATERIALS.contains(&m.as_str()) {
                            items.push(Finding::warning("UNKNOWN_MATERIAL", format!("material {:?} is not in the known material list", m), mat_path));
                        }
                    }
                    _ => items.push(Finding::error("INVALID_FIELD_TYPE", "'basic_render_parameters.material' must be a non-empty string".into(), mat_path)),
                }
                let tex_path = "$.particle_effect.description.basic_render_parameters.texture";
                match render.obj_get("texture") {
                    Some(Json::Str(t)) if !t.is_empty() => check_texture_path(&mut items, t, tex_path),
                    _ => items.push(Finding::error("INVALID_FIELD_TYPE", "'basic_render_parameters.texture' must be a non-empty string".into(), tex_path)),
                }
            }
        }
    }

    // --- components ---
    let mut present_groups: Vec<&str> = Vec::new();
    if let Json::Obj(pairs) = &effect.components {
        for (id, value) in pairs.iter() {
            let comp_path = format!("$.particle_effect.components.{}", id);
            if !is_valid_identifier(id) {
                items.push(Finding::error("INVALID_COMPONENT_ID", format!("component key {:?} is not a valid namespaced identifier", id), &comp_path));
                continue;
            }
            let schema: Option<&'static ComponentSchema> = get_schema(id);
            match schema {
                None => {
                    items.push(Finding::warning("UNKNOWN_COMPONENT", format!("component {} is not in the registry; it will be preserved as-is", id), &comp_path));
                    continue;
                }
                Some(schema) => {
                    if let Some(group) = schema.conflict_group {
                        if !present_groups.contains(&group) {
                            present_groups.push(group);
                        }
                    }
                    if schema.value_type == Some("number|expression") {
                        check_number(&mut items, value, &comp_path, 0.0, f64::INFINITY, false);
                        continue;
                    }
                    if schema.value_type == Some("identifier[]") {
                        match value.as_arr() {
                            Some(arr) => {
                                for item in arr {
                                    if !item.as_str().map(|s| is_valid_identifier(s)).unwrap_or(false) {
                                        items.push(Finding::error("INVALID_IDENTIFIER", format!("{} contains invalid block identifier {:?}", comp_path, item), &comp_path));
                                    }
                                }
                            }
                            None => items.push(Finding::error("INVALID_FIELD_TYPE", format!("{} must be an array of block identifiers", comp_path), &comp_path)),
                        }
                        continue;
                    }
                    if !is_plain_object(value) {
                        items.push(Finding::error("INVALID_FIELD_TYPE", format!("component {} must be an object", id), &comp_path));
                        continue;
                    }
                    for field in &schema.fields {
                        let field_path = format!("{}.{}", comp_path, field.name);
                        match value.obj_get(field.name) {
                            None => {
                                if field.required {
                                    items.push(Finding::error("MISSING_FIELD", format!("component {} requires field '{}'", id, field.name), &field_path));
                                }
                            }
                            Some(v) => {
                                if !field.enum_values.is_empty() {
                                    let is_enum = field.enum_values.iter().any(|e| v.as_str() == Some(*e));
                                    if !is_enum {
                                        items.push(Finding::error(
                                            "INVALID_ENUM",
                                            format!("{} must be one of {}, got {:?}", field_path, field.enum_values.join(", "), v),
                                            &field_path,
                                        ));
                                    }
                                }
                                check_field(&mut items, v, field, &field_path);
                            }
                        }
                    }
                    check_component_deep(&mut items, id, value, &comp_path);
                }
            }
        }
    }

    for group in ["rate", "emitter_lifetime", "particle_lifetime", "shape"] {
        if present_groups.contains(&group) {
            continue;
        }
        let members = registry()
            .into_iter()
            .filter(|c| c.conflict_group == Some(group))
            .map(|c| c.id)
            .collect::<Vec<_>>();
        items.push(Finding::error(
            "MISSING_COMPONENT_GROUP",
            format!("no {} component present; add one of: {}", group, members.join(", ")),
            "$.particle_effect.components",
        ));
    }

    // events shape (best-effort)
    if let Some(events) = &effect.events {
        if !is_plain_object(events) {
            items.push(Finding::error("INVALID_EVENTS", "'particle_effect.events' must be an object".into(), "$.particle_effect.events"));
        } else if let Json::Obj(pairs) = events {
            for (name, def) in pairs.iter() {
                if !is_plain_object(def) {
                    items.push(Finding::error("INVALID_EVENTS", format!("event {} must be an object", name), &format!("$.particle_effect.events.{}", name)));
                } else if let Some(randomize) = def.obj_get("randomize") {
                    if randomize.as_arr().is_none() {
                        items.push(Finding::error("INVALID_EVENTS", format!("event {}.randomize must be an array", name), &format!("$.particle_effect.events.{}.randomize", name)));
                    }
                }
            }
        }
    }

    // Texture existence is checked by `validate_project` (pack.js), not by
    // `validate_effect` itself — parity with the Node core.
    let _ = texture_root;

    let errors: Vec<Finding> = items.iter().filter(|f| f.severity == "error").cloned().collect();
    let warnings: Vec<Finding> = items.iter().filter(|f| f.severity == "warning").cloned().collect();
    ValidationResult { ok: errors.is_empty(), errors, warnings, findings: items }
}

pub fn findings_ok(findings: &[Finding]) -> bool {
    !findings.iter().any(|f| f.severity == "error")
}

/// Validate a resource-pack manifest object (best-effort schema check).
pub fn validate_manifest(manifest: &Json, source: &str) -> Vec<Finding> {
    let mut items: Vec<Finding> = Vec::new();
    let obj = match manifest.as_obj() {
        Some(o) => o,
        None => {
            items.push(Finding::error("INVALID_MANIFEST", format!("{} must be a JSON object", source), "$"));
            return items;
        }
    };
    if obj.iter().find(|(k, _)| k == "format_version").and_then(|(_, v)| v.as_f64()).is_none() {
        items.push(Finding::error("INVALID_MANIFEST", format!("{}.format_version must be a number", source), "$.format_version"));
    }
    match manifest.obj_get("header") {
        None => items.push(Finding::error("INVALID_MANIFEST", format!("{}.header must be an object", source), "$.header")),
        Some(header) => {
            if !is_plain_object(header) {
                items.push(Finding::error("INVALID_MANIFEST", format!("{}.header must be an object", source), "$.header"));
            } else {
                if header.obj_get("name").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) {
                    items.push(Finding::error("INVALID_MANIFEST", format!("{}.header.name must be a non-empty string", source), "$.header.name"));
                }
                if header.obj_get("type").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) {
                    items.push(Finding::error("INVALID_MANIFEST", format!("{}.header.type must be a non-empty string", source), "$.header.type"));
                }
                if let Some(v) = header.obj_get("version") {
                    if v.as_arr().is_none() {
                        items.push(Finding::error("INVALID_MANIFEST", format!("{}.header.version must be an array", source), "$.header.version"));
                    }
                }
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parse_effect_document;

    fn doc(body: &str) -> Effect {
        // body is the full particle_effect object (already wrapped in braces)
        let text = format!(r#"{{"format_version": "1.10.0", "particle_effect": {}}}"#, body);
        parse_effect_document(&text, "$").unwrap()
    }

    fn minimal_effect() -> Effect {
        doc(r#"{
            "description": {
                "identifier": "my_mod:spark",
                "basic_render_parameters": {
                    "material": "particles_add",
                    "texture": "textures/particle/spark.png"
                }
            },
            "components": {
                "minecraft:emitter_rate_steady": { "spawn_rate": 10 },
                "minecraft:emitter_lifetime_looping": { "active_time": 1 },
                "minecraft:emitter_shape_point": {},
                "minecraft:particle_lifetime_expression": { "max_lifetime": 1 }
            }
        }"#)
    }

    #[test]
    fn a_minimal_valid_effect_passes() {
        let r = validate_effect(&minimal_effect(), None);
        assert!(r.ok);
        assert!(r.errors.is_empty());
    }

    #[test]
    fn invalid_identifiers_are_errors() {
        let mut e = minimal_effect();
        e.description.insert("identifier".into(), Json::Str("Bad:Identifier".into()));
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn missing_identifier_is_an_error() {
        let mut e = minimal_effect();
        e.description.remove("identifier");
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn missing_basic_render_parameters_is_an_error() {
        let mut e = minimal_effect();
        e.description.remove("basic_render_parameters");
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn unsafe_texture_paths_are_errors() {
        let mut e = minimal_effect();
        e.description
            .obj_get_mut("basic_render_parameters")
            .unwrap()
            .obj_get_mut("texture")
            .map(|v| *v = Json::Str("../etc/passwd".into()));
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn unknown_materials_warn_but_pass() {
        let mut e = minimal_effect();
        e.description
            .obj_get_mut("basic_render_parameters")
            .unwrap()
            .obj_get_mut("material")
            .map(|v| *v = Json::Str("weird_material".into()));
        let r = validate_effect(&e, None);
        assert!(r.ok);
        assert!(r.warnings.iter().any(|w| w.code == "UNKNOWN_MATERIAL"));
    }

    #[test]
    fn missing_emitter_rate_component_is_an_error() {
        let mut e = minimal_effect();
        e.components.remove("minecraft:emitter_rate_steady");
        let r = validate_effect(&e, None);
        assert!(!r.ok);
        assert!(r.errors.iter().any(|f| f.code == "MISSING_COMPONENT_GROUP"));
    }

    #[test]
    fn unknown_components_warn_but_pass() {
        let mut e = minimal_effect();
        e.components.insert("my_mod:custom".into(), Json::new_obj());
        let r = validate_effect(&e, None);
        assert!(r.ok);
        assert!(r.warnings.iter().any(|w| w.code == "UNKNOWN_COMPONENT"));
    }

    #[test]
    fn negative_spawn_rate_is_an_error() {
        let mut e = minimal_effect();
        e.components
            .obj_get_mut("minecraft:emitter_rate_steady")
            .unwrap()
            .obj_get_mut("spawn_rate")
            .map(|v| *v = Json::Num(-5.0));
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn molang_syntax_errors_in_fields_are_errors() {
        let mut e = minimal_effect();
        e.components
            .obj_get_mut("minecraft:emitter_rate_steady")
            .unwrap()
            .obj_get_mut("spawn_rate")
            .map(|v| *v = Json::Str("this.age +".into()));
        let r = validate_effect(&e, None);
        assert!(!r.ok);
        assert!(r.errors.iter().any(|f| f.code == "INVALID_MOLANG"));
    }

    #[test]
    fn invalid_billboard_size_is_an_error() {
        let mut e = minimal_effect();
        e.components.insert(
            "minecraft:particle_appearance_billboard".into(),
            Json::Obj({
                let mut o = crate::json::Obj::new();
                o.insert("size".into(), Json::Arr(vec![Json::Num(0.1)]));
                o
            }),
        );
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn invalid_color_ranges_are_errors() {
        let mut e = minimal_effect();
        e.components.insert(
            "minecraft:particle_appearance_tinting".into(),
            Json::Arr(vec![Json::Num(2.0), Json::Num(0.5), Json::Num(0.25), Json::Num(1.0)]),
        );
        let r = validate_effect(&e, None);
        assert!(!r.ok);
    }

    #[test]
    fn manifest_validation_checks_required_shape() {
        let mut manifest = crate::json::Json::new_obj();
        manifest.insert("format_version".into(), Json::Num(1.0));
        manifest.insert("header".into(), Json::new_obj());
        manifest.insert("modules".into(), Json::Arr(vec![]));
        let findings = validate_manifest(&manifest, "manifest.json");
        assert!(findings.iter().any(|f| f.severity == "error"));
    }

    #[test]
    fn findings_ok_detects_errors() {
        let errs = vec![Finding { severity: "error", code: "X", message: "m".into(), path: "$".into() }];
        assert!(!findings_ok(&errs));
        let warns = vec![Finding { severity: "warning", code: "X", message: "m".into(), path: "$".into() }];
        assert!(findings_ok(&warns));
    }
}
