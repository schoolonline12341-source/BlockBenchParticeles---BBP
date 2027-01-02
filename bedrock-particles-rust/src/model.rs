//! Canonical, language-independent particle project model plus the Bedrock
//! JSON codecs. Mirrors the Node.js core's `model.js`.

use crate::json::{parse as json_parse, Json, JsonError, Obj};

pub const SUPPORTED_FORMAT_VERSIONS: [&str; 1] = ["1.10.0"];
pub const DEFAULT_FORMAT_VERSION: &str = "1.10.0";
pub const PROJECT_SCHEMA_VERSION: i64 = 1;

#[derive(Debug)]
pub struct ModelError {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ModelError {}

pub fn is_supported_format_version(version: &str) -> bool {
    SUPPORTED_FORMAT_VERSIONS.contains(&version)
}

/// A canonical particle effect document.
///
/// `particle_effect` holds the full Bedrock object (including unknown keys).
/// `description` and `components` are convenience references into it.
#[derive(Debug, Clone)]
pub struct Effect {
    pub format_version: String,
    pub particle_effect: Json,
    pub description: Json,
    pub components: Json,
    pub events: Option<Json>,
}

/// Parse a Bedrock particle effect JSON document into the canonical model.
pub fn parse_effect_document(text: &str, source: &str) -> Result<Effect, ModelError> {
    let doc = json_parse(text, source).map_err(|e| {
        let code = if e.code == "DUPLICATE_KEY" { "DUPLICATE_KEY" } else { "INVALID_JSON" };
        ModelError { code, message: e.message }
    })?;
    normalize_effect_document(doc, source)
}

fn normalize_effect_document(doc: Json, source: &str) -> Result<Effect, ModelError> {
    let obj = doc
        .as_obj()
        .ok_or_else(|| ModelError { code: "INVALID_EFFECT", message: format!("{}: particle document must be a JSON object", source) })?;

    let format_version = obj
        .iter()
        .find(|(k, _)| k == "format_version")
        .map(|(_, v)| v)
        .ok_or_else(|| ModelError { code: "MISSING_FORMAT_VERSION", message: format!("{}: missing required key 'format_version'", source) })?;
    let format_version = format_version
        .as_str()
        .ok_or_else(|| ModelError { code: "INVALID_FORMAT_VERSION", message: format!("{}: 'format_version' must be a string", source) })?
        .to_string();
    if !is_supported_format_version(&format_version) {
        return Err(ModelError {
            code: "UNSUPPORTED_FORMAT_VERSION",
            message: format!(
                "{}: unsupported format_version {}; supported: {}",
                source,
                format_version,
                SUPPORTED_FORMAT_VERSIONS.join(", ")
            ),
        });
    }

    let particle_effect = obj
        .iter()
        .find(|(k, _)| k == "particle_effect")
        .map(|(_, v)| v)
        .ok_or_else(|| ModelError { code: "MISSING_DESCRIPTION", message: format!("{}: 'particle_effect.description' is required", source) })?;
    if !matches!(particle_effect, Json::Obj(_)) {
        return Err(ModelError { code: "INVALID_EFFECT", message: format!("{}: 'particle_effect' must be an object", source) });
    }

    let description = particle_effect
        .obj_get("description")
        .ok_or_else(|| ModelError { code: "MISSING_DESCRIPTION", message: format!("{}: 'particle_effect.description' is required", source) })?;
    if !matches!(description, Json::Obj(_)) {
        return Err(ModelError { code: "INVALID_DESCRIPTION", message: format!("{}: 'particle_effect.description' must be an object", source) });
    }

    let components = match particle_effect.obj_get("components") {
        Some(Json::Obj(_)) | Some(Json::Null) => particle_effect.obj_get("components").cloned().unwrap_or(Json::new_obj()),
        Some(_) => {
            return Err(ModelError { code: "INVALID_COMPONENTS", message: format!("{}: 'particle_effect.components' must be an object", source) })
        }
        None => Json::new_obj(),
    };
    if !matches!(&components, Json::Obj(_)) {
        return Err(ModelError { code: "INVALID_COMPONENTS", message: format!("{}: 'particle_effect.components' must be an object", source) });
    }

    let events = particle_effect.obj_get("events").cloned();

    Ok(Effect {
        format_version,
        particle_effect: particle_effect.clone(),
        description: description.clone(),
        components,
        events,
    })
}

/// Rebuild the live `particle_effect` object from the canonical fields.
/// The Node core aliases `particle_effect.components` with the effect
/// components, so mutations propagate; in Rust the two are stored separately
/// and must be merged back at serialization time.
fn live_particle_effect(effect: &Effect) -> Json {
    let mut pe = match effect.particle_effect.as_obj() {
        Some(o) => o.clone(),
        None => Obj::new(),
    };
    pe.insert("description".into(), effect.description.clone());
    pe.insert("components".into(), effect.components.clone());
    if let Some(events) = effect.events.as_ref() {
        pe.insert("events".into(), events.clone());
    }
    Json::Obj(pe)
}

/// Serialize a canonical particle document back to Bedrock JSON text.
pub fn serialize_effect_document(effect: &Effect) -> String {
    let mut doc = Json::new_obj();
    doc.insert("format_version".to_string(), Json::Str(effect.format_version.clone()));
    doc.insert("particle_effect".to_string(), live_particle_effect(effect));
    crate::json::stringify(&doc, 2)
}

/// Serialize a canonical particle document to a JSON value.
#[allow(dead_code)]
pub fn effect_to_json(effect: &Effect) -> Json {
    let mut doc = Json::new_obj();
    doc.insert("format_version".to_string(), Json::Str(effect.format_version.clone()));
    doc.insert("particle_effect".to_string(), live_particle_effect(effect));
    doc
}

/// Load an effect from an already-parsed JSON document value.
#[allow(dead_code)]
pub fn load_effect_from_json(raw: Json) -> Result<Effect, ModelError> {
    normalize_effect_document(raw, "$")
}

/// The Bedrock resource-pack manifest format version.
#[allow(dead_code)]
pub const MANIFEST_FORMAT_VERSION: f64 = 2.0;

pub fn get_identifier(effect: &Effect) -> Option<String> {
    effect
        .description
        .obj_get("identifier")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

pub fn assert_effect_identifier(effect: &Effect, source: &str) -> Result<String, ModelError> {
    get_identifier(effect).ok_or_else(|| ModelError {
        code: "MISSING_IDENTIFIER",
        message: format!("{}: 'particle_effect.description.identifier' is required", source),
    })
}

// --- project metadata -----------------------------------------------------

#[derive(Debug, Clone)]
pub struct ProjectMeta {
    pub schema_version: i64,
    pub name: String,
    pub description: String,
    pub format_version: String,
}

pub fn create_project_metadata(name: &str, description: &str, format_version: &str) -> ProjectMeta {
    ProjectMeta {
        schema_version: PROJECT_SCHEMA_VERSION,
        name: name.to_string(),
        description: description.to_string(),
        format_version: format_version.to_string(),
    }
}

pub fn serialize_project_metadata(meta: &ProjectMeta) -> String {
    let mut doc = Json::new_obj();
    doc.insert("schema_version".to_string(), Json::Num(meta.schema_version as f64));
    let mut pack = Json::new_obj();
    pack.insert("name".to_string(), Json::Str(meta.name.clone()));
    pack.insert("description".to_string(), Json::Str(meta.description.clone()));
    pack.insert("format_version".to_string(), Json::Str(meta.format_version.clone()));
    doc.insert("pack".to_string(), pack);
    crate::json::stringify(&doc, 2)
}

pub fn parse_project_metadata(text: &str, source: &str) -> Result<ProjectMeta, ModelError> {
    let doc = json_parse(text, source).map_err(|e| {
        let code = if e.code == "DUPLICATE_KEY" { "DUPLICATE_KEY" } else { "INVALID_JSON" };
        ModelError { code, message: e.message }
    })?;
    let obj = doc
        .as_obj()
        .ok_or_else(|| ModelError { code: "INVALID_PROJECT", message: format!("{}: project metadata must be a JSON object", source) })?;
    let schema_version = obj
        .iter()
        .find(|(k, _)| k == "schema_version")
        .and_then(|(_, v)| v.as_f64())
        .ok_or_else(|| ModelError { code: "INVALID_PROJECT", message: format!("{}: missing 'schema_version'", source) })? as i64;
    if schema_version != PROJECT_SCHEMA_VERSION {
        return Err(ModelError {
            code: "UNSUPPORTED_PROJECT_SCHEMA",
            message: format!("{}: unsupported project schema_version {}", source, schema_version),
        });
    }
    let pack = obj
        .iter()
        .find(|(k, _)| k == "pack")
        .and_then(|(_, v)| v.as_obj())
        .ok_or_else(|| ModelError { code: "INVALID_PROJECT", message: format!("{}: 'pack' must be an object", source) })?;
    let name = pack
        .iter()
        .find(|(k, _)| k == "name")
        .and_then(|(_, v)| v.as_str())
        .ok_or_else(|| ModelError { code: "INVALID_PROJECT", message: format!("{}: 'pack.name' must be a non-empty string", source) })?
        .to_string();
    let description = pack
        .iter()
        .find(|(k, _)| k == "description")
        .and_then(|(_, v)| v.as_str())
        .unwrap_or("")
        .to_string();
    let format_version = pack
        .iter()
        .find(|(k, _)| k == "format_version")
        .and_then(|(_, v)| v.as_str())
        .unwrap_or(DEFAULT_FORMAT_VERSION)
        .to_string();
    Ok(ProjectMeta { schema_version, name, description, format_version })
}

/// Resolve the relative particles/ path for an identifier.
#[allow(dead_code)]
pub fn identifier_particle_rel_path(identifier: &str) -> Result<String, ModelError> {
    if identifier.is_empty() {
        return Err(ModelError { code: "UNSAFE_PATH", message: "identifier must be a non-empty string".into() });
    }
    if identifier.contains('\\') || identifier.contains("..") || std::path::Path::new(identifier).is_absolute() {
        return Err(ModelError { code: "UNSAFE_PATH", message: format!("unsafe identifier path: {}", identifier) });
    }
    let parts: Vec<&str> = identifier.split(':').collect();
    if parts.len() != 2 {
        return Err(ModelError { code: "INVALID_IDENTIFIER", message: format!("identifier must be namespaced (ns:path), got {}", identifier) });
    }
    let rel = format!("{}/{}.json", parts[0], parts[1]);
    if rel.contains("..") {
        return Err(ModelError { code: "UNSAFE_PATH", message: format!("unsafe identifier path: {}", identifier) });
    }
    Ok(rel)
}

#[allow(dead_code)]
pub fn particle_file_path(project_dir: &str, identifier: &str) -> Result<String, ModelError> {
    let rel = identifier_particle_rel_path(identifier)?;
    Ok(format!("{}/particles/{}", project_dir.trim_end_matches('/'), rel))
}

#[allow(dead_code)]
pub fn json_error_is_duplicate(err: &JsonError) -> bool {
    err.code == "DUPLICATE_KEY"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    const FULL_DOC: &str = r#"{
        "format_version": "1.10.0",
        "particle_effect": {
            "description": {
                "identifier": "my_mod:spark",
                "basic_render_parameters": {
                    "material": "particles_add",
                    "texture": "textures/particle/spark.png"
                }
            },
            "components": {
                "minecraft:emitter_rate_steady": { "spawn_rate": 10 },
                "my_mod:custom_thing": { "unknown": true }
            }
        }
    }"#;

    #[test]
    fn parses_a_full_bedrock_particle_document() {
        let effect = parse_effect_document(FULL_DOC, "$").unwrap();
        assert_eq!(get_identifier(&effect).as_deref(), Some("my_mod:spark"));
        assert!(effect.components.obj_has("minecraft:emitter_rate_steady"));
        assert!(effect.components.obj_has("my_mod:custom_thing"));
    }

    #[test]
    fn round_trip_preserves_unknown_components_and_fields() {
        let effect = parse_effect_document(FULL_DOC, "$").unwrap();
        let out = serialize_effect_document(&effect);
        let effect2 = parse_effect_document(&out, "$").unwrap();
        let json1 = effect_to_json(&effect);
        let json2 = effect_to_json(&effect2);
        assert_eq!(json1, json2);
        assert!(json2.obj_get("particle_effect").unwrap()
            .obj_get("components").unwrap()
            .obj_has("my_mod:custom_thing"));
    }

    #[test]
    fn rejects_unsupported_format_versions() {
        let doc = r#"{"format_version": "1.0.0", "particle_effect": {"description": {"identifier": "a:b"}}}"#;
        let err = parse_effect_document(doc, "$");
        assert!(err.is_err());
        assert_eq!(err.unwrap_err().code, "UNSUPPORTED_FORMAT_VERSION");
    }

    #[test]
    fn rejects_missing_envelopes() {
        let err = parse_effect_document(r#"{"format_version": "1.10.0"}"#, "$");
        assert!(err.is_err());
    }

    #[test]
    fn rejects_invalid_json() {
        let err = parse_effect_document("{ not json", "$");
        assert!(err.is_err());
    }

    #[test]
    fn project_metadata_round_trips() {
        let meta = create_project_metadata("my_pack", "test pack", DEFAULT_FORMAT_VERSION);
        let text = serialize_project_metadata(&meta);
        let meta2 = parse_project_metadata(&text, "$").unwrap();
        assert_eq!(meta.name, meta2.name);
        assert_eq!(meta.description, meta2.description);
        assert_eq!(meta.format_version, meta2.format_version);
    }

    #[test]
    fn project_metadata_rejects_bad_schema_versions() {
        let text = r#"{"schema_version": 99, "pack": {"name": "x"}}"#;
        let err = parse_project_metadata(text, "$");
        assert!(err.is_err());
    }

    #[test]
    fn setters_mutate_live_fields_before_serialization() {
        let mut effect = parse_effect_document(FULL_DOC, "$").unwrap();
        crate::components::set_emitter_rate(&mut effect, crate::components::RateInput {
            mode: "instant".into(),
            num_particles: Some(Json::Num(5.0)),
            spawn_rate: None,
            max_particles: None,
            spawn_rate_expression: None,
        })
        .unwrap();
        let out = serialize_effect_document(&effect);
        assert!(out.contains("minecraft:emitter_rate_instant"));
        assert!(out.contains("num_particles"));
    }
}
