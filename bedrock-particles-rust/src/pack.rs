//! Project and resource-pack management: init, load, list, save, remove,
//! validate, and export resource-pack folders (or .mcpack ZIP archives).
//! Mirrors the Node.js core's `pack.js`.

use std::path::{Path, PathBuf};

use crate::json::{stringify as json_stringify, Json, Obj};
use crate::model::{
    assert_effect_identifier, create_project_metadata, get_identifier, parse_effect_document,
    parse_project_metadata, serialize_effect_document, serialize_project_metadata, Effect,
    ModelError, ProjectMeta, DEFAULT_FORMAT_VERSION,
};
use crate::util::{
    build_zip, copy_tree, ensure_dir, identifier_to_particle_path, read_text_file,
    write_file_atomic, IoError, MAX_FILES_PER_PACK,
};
use crate::validation::{findings_ok, validate_effect, validate_manifest, Finding};

#[derive(Debug, Clone)]
pub struct PackError {
    pub code: &'static str,
    pub message: String,
    pub details: Vec<(String, Json)>,
}

impl PackError {
    fn new(code: &'static str, message: String) -> Self {
        PackError { code, message, details: Vec::new() }
    }
    fn findings(code: &'static str, message: String, findings: &[Finding]) -> Self {
        let mut p = PackError::new(code, message);
        let arr: Vec<Json> = findings
            .iter()
            .map(|f| {
                let mut o = Obj::new();
                o.insert("severity".into(), Json::Str(f.severity.into()));
                o.insert("code".into(), Json::Str(f.code.into()));
                o.insert("message".into(), Json::Str(f.message.clone()));
                o.insert("path".into(), Json::Str(f.path.clone()));
                Json::Obj(o)
            })
            .collect();
        p.details.push(("findings".into(), Json::Arr(arr)));
        p
    }
}

impl From<IoError> for PackError {
    fn from(e: IoError) -> Self {
        PackError { code: e.code, message: e.message, details: e.details }
    }
}

impl From<ModelError> for PackError {
    fn from(e: ModelError) -> Self {
        PackError { code: e.code, message: e.message, details: Vec::new() }
    }
}

pub fn project_json_path(project_dir: &str) -> PathBuf {
    Path::new(project_dir).join("project.json")
}

pub fn particles_dir(project_dir: &str) -> PathBuf {
    Path::new(project_dir).join("particles")
}

pub fn textures_dir(project_dir: &str) -> PathBuf {
    Path::new(project_dir).join("textures")
}

#[allow(dead_code)]
pub fn exists(path: &Path) -> bool {
    path.exists()
}

pub fn init_project(project_dir: &str, name: Option<&str>, description: Option<&str>, format_version: Option<&str>) -> Result<ProjectMeta, PackError> {
    let dir = PathBuf::from(project_dir);
    if dir.exists() && dir.is_file() {
        return Err(PackError::new("INVALID_PROJECT_DIR", format!("{} exists and is not a directory", dir.display())));
    }
    let pj = project_json_path(project_dir);
    if pj.exists() {
        return Err(PackError::new("PROJECT_EXISTS", format!("{} already contains a project.json; refusing to overwrite", dir.display())));
    }
    ensure_dir(&dir)?;
    ensure_dir(&particles_dir(project_dir))?;
    let pack_name = name.map(|s| s.to_string()).unwrap_or_else(|| {
        dir.file_name().and_then(|n| n.to_str()).unwrap_or("pack").to_string()
    });
    let meta = create_project_metadata(&pack_name, description.unwrap_or(""), format_version.unwrap_or(DEFAULT_FORMAT_VERSION));
    write_file_atomic(&pj, &serialize_project_metadata(&meta))?;
    Ok(meta)
}

pub fn load_project(project_dir: &str) -> Result<ProjectMeta, PackError> {
    let pj = project_json_path(project_dir);
    let text = read_text_file(&pj, crate::util::MAX_FILE_BYTES).map_err(|e| match e.code {
        "NOT_FOUND" => PackError::new("PROJECT_NOT_FOUND", format!("no project.json found in {}; run 'pack init' first", project_dir)),
        _ => PackError::from(e),
    })?;
    parse_project_metadata(&text, &pj.display().to_string()).map_err(PackError::from)
}

/// Recursively list .json files under the particles/ directory.
pub fn list_particle_files(project_dir: &str) -> Vec<(PathBuf, String)> {
    let dir = particles_dir(project_dir);
    let mut out = Vec::new();
    fn walk(current: &Path, rel: &str, out: &mut Vec<(PathBuf, String)>) {
        if let Ok(entries) = std::fs::read_dir(current) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let abs = entry.path();
                let rel_path = if rel.is_empty() { name.clone() } else { format!("{}/{}", rel, name) };
                let ft = entry.file_type().ok();
                if ft.as_ref().map(|t| t.is_dir()).unwrap_or(false) {
                    walk(&abs, &rel_path, out);
                } else if ft.as_ref().map(|t| t.is_file()).unwrap_or(false) && name.ends_with(".json") {
                    out.push((abs, rel_path));
                }
            }
        }
    }
    walk(&dir, "", &mut out);
    out
}

pub fn load_effect_from_project(project_dir: &str, identifier: &str) -> Result<Effect, PackError> {
    let rel = identifier_to_particle_path(identifier)
        .map_err(|e| PackError::new(e.code, e.message))?;
    let file = Path::new(project_dir).join("particles").join(rel);
    let text = read_text_file(&file, crate::util::MAX_FILE_BYTES)?;
    parse_effect_document(&text, &file.display().to_string()).map_err(PackError::from)
}

/// Save (add or update) a canonical particle effect inside a project.
pub fn save_effect_to_project(project_dir: &str, effect: &Effect) -> Result<(String, String), PackError> {
    let identifier = assert_effect_identifier(effect, "<particle>").map_err(PackError::from)?;
    ensure_dir(&particles_dir(project_dir))?;
    let rel = identifier_to_particle_path(&identifier).map_err(|e| PackError::new(e.code, e.message))?;
    let file = Path::new(project_dir).join("particles").join(rel);
    write_file_atomic(&file, &serialize_effect_document(effect))?;
    Ok((identifier, file.display().to_string()))
}

pub fn remove_effect_from_project(project_dir: &str, identifier: &str) -> Result<(String, String), PackError> {
    let rel = identifier_to_particle_path(identifier).map_err(|e| PackError::new(e.code, e.message))?;
    let file = Path::new(project_dir).join("particles").join(rel);
    match std::fs::remove_file(&file) {
        Ok(()) => Ok((identifier.to_string(), file.display().to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(PackError::new("NOT_FOUND", format!("particle effect not found in project: {}", identifier)))
        }
        Err(e) => Err(PackError::new("IO_ERROR", format!("cannot remove {}: {}", file.display(), e))),
    }
}

/// Build the resource-pack manifest for a project.
pub fn build_manifest(meta: &ProjectMeta) -> Json {
    let mut header = Obj::new();
    header.insert("name".into(), Json::Str(meta.name.clone()));
    header.insert("description".into(), Json::Str(meta.description.clone()));
    header.insert("type".into(), Json::Str("client_resource".into()));
    header.insert("image".into(), Json::Null);
    header.insert("version".into(), Json::Arr(vec![Json::Num(1.0), Json::Num(0.0), Json::Num(0.0)]));
    let mut manifest = Obj::new();
    manifest.insert("format_version".into(), Json::Num(4.0));
    manifest.insert("header".into(), Json::Obj(header));
    Json::Obj(manifest)
}

/// Export a complete Bedrock resource-pack folder.
/// Returns { written, manifest }.
pub fn export_pack(project_dir: &str, out_dir: &str) -> Result<(Vec<String>, Json), PackError> {
    let meta = load_project(project_dir)?;
    let out = PathBuf::from(out_dir);
    ensure_dir(&out)?;

    let particle_files = list_particle_files(project_dir);
    let texture_dir = textures_dir(project_dir);
    let texture_count = if texture_dir.exists() { 1 } else { 0 };
    let total = particle_files.len() + texture_count;
    if total > MAX_FILES_PER_PACK {
        return Err(PackError::new("TOO_MANY_FILES", format!("resource pack would contain more than {} files", MAX_FILES_PER_PACK)));
    }

    let manifest = build_manifest(&meta);
    let findings = validate_manifest(&manifest, "manifest.json");
    if !findings_ok(&findings) {
        return Err(PackError::findings("INVALID_MANIFEST", "generated manifest failed validation".into(), &findings));
    }
    write_file_atomic(&out.join("manifest.json"), &format!("{}\n", json_stringify(&manifest, 2)))?;

    let mut written = vec!["manifest.json".to_string()];
    for (file, rel_path) in particle_files {
        let dest = out.join("particles").join(&rel_path);
        ensure_dir(dest.parent().unwrap_or(Path::new(".")))?;
        std::fs::copy(&file, &dest).map_err(|e| PackError::new("IO_ERROR", format!("cannot copy {}: {}", file.display(), e)))?;
        written.push(format!("particles/{}", rel_path));
    }

    if texture_dir.exists() {
        let copied = copy_tree(&texture_dir, &out.join("textures"))?;
        for c in copied {
            written.push(format!("textures/{}", c));
        }
    }
    Ok((written, manifest))
}

/// Export a resource pack as a .mcpack ZIP archive.
pub fn export_pack_zip(project_dir: &str, out_path: &str) -> Result<(String, Vec<String>), PackError> {
    let out = PathBuf::from(out_path);
    let tmp_root = std::env::temp_dir();
    let tmp = tmp_root.join(format!(".bp-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let result = export_pack(project_dir, &tmp.display().to_string())?;
    let files: Vec<(String, Vec<u8>)> = result
        .0
        .iter()
        .map(|rel| {
            let data = std::fs::read(tmp.join(rel)).unwrap_or_default();
            (rel.clone(), data)
        })
        .collect();
    let zip = build_zip(&files);
    write_file_atomic(&out, &String::from_utf8_lossy(&zip))?;
    let _ = std::fs::remove_dir_all(&tmp);
    Ok((out_path.to_string(), result.0))
}

/// Validate every particle file in a project.
pub fn validate_project(project_dir: &str) -> Result<(bool, Vec<Finding>, Vec<Finding>, Vec<Json>), PackError> {
    load_project(project_dir)?;
    let dir = particles_dir(project_dir);
    let texture_root = if textures_dir(project_dir).exists() { Some(textures_dir(project_dir)) } else { None };

    let mut errors: Vec<Finding> = Vec::new();
    let mut warnings: Vec<Finding> = Vec::new();
    let mut effects: Vec<Json> = Vec::new();

    let files = list_particle_files(project_dir);
    let mut seen: Vec<(String, String)> = Vec::new();

    let file_count = files.len();
    for (file, rel_path) in files.iter() {
        let text = match read_text_file(file, crate::util::MAX_FILE_BYTES) {
            Ok(t) => t,
            Err(e) => {
                errors.push(Finding {
                    severity: "error",
                    code: if e.code == "NOT_FOUND" { "INVALID_JSON" } else { e.code },
                    message: e.message,
                    path: rel_path.clone(),
                });
                continue;
            }
        };
        let effect = match parse_effect_document(&text, &file.display().to_string()) {
            Ok(e) => e,
            Err(e) => {
                errors.push(Finding { severity: "error", code: e.code, message: e.message, path: rel_path.clone() });
                continue;
            }
        };
        let identifier = get_identifier(&effect);
        if let Some(id) = &identifier {
            if seen.iter().any(|(s, _)| s == id) {
                errors.push(Finding {
                    severity: "error",
                    code: "DUPLICATE_IDENTIFIER",
                    message: format!("identifier {} is declared in both {} and {}", id, seen.iter().find(|(s, _)| s == id).unwrap().1, rel_path),
                    path: rel_path.clone(),
                });
            } else {
                seen.push((id.clone(), rel_path.clone()));
            }
        }
        let result = validate_effect(&effect, texture_root.as_deref());
        for f in &result.errors {
            errors.push(Finding { severity: f.severity, code: f.code, message: f.message.clone(), path: f.path.clone() });
        }
        for f in &result.warnings {
            warnings.push(Finding { severity: f.severity, code: f.code, message: f.message.clone(), path: f.path.clone() });
        }
        if let Some(root) = &texture_root {
            check_texture_existence(&effect, root, &mut errors, &rel_path);
        }
        let mut entry = Obj::new();
        entry.insert("identifier".into(), identifier.clone().map(Json::Str).unwrap_or(Json::Null));
        entry.insert("file".into(), Json::Str(rel_path.clone()));
        entry.insert("errors".into(), Json::Num(result.errors.len() as f64));
        entry.insert("warnings".into(), Json::Num(result.warnings.len() as f64));
        effects.push(Json::Obj(entry));
    }

    if file_count == 0 {
        warnings.push(Finding {
            severity: "warning",
            code: "EMPTY_PROJECT",
            message: format!("no particle files found under {}", dir.display()),
            path: "particles/".into(),
        });
    }

    let ok = errors.is_empty();
    Ok((ok, errors, warnings, effects))
}

fn check_texture_existence(effect: &Effect, texture_root: &Path, errors: &mut Vec<Finding>, rel_path: &str) {
    let texture = effect
        .description
        .obj_get("basic_render_parameters")
        .and_then(|r| r.obj_get("texture"))
        .and_then(|t| t.as_str());
    if let Some(texture) = texture {
        let abs = texture_root.join(texture);
        if !abs.exists() {
            errors.push(Finding {
                severity: "error",
                code: "MISSING_TEXTURE_FILE",
                message: format!("texture file not found: {}", texture),
                path: "$.particle_effect.description.basic_render_parameters.texture".into(),
            });
        }
    }
    let _ = rel_path;
}

/// Validate one effect and return findings grouped by severity.
#[allow(dead_code)]
pub fn validate_effect_result(effect: &Effect) -> (bool, Vec<Finding>, Vec<Finding>) {
    let result = validate_effect(effect, None);
    (result.ok, result.errors, result.warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{set_billboard_size, set_billboard_uv, set_emitter_lifetime, set_emitter_rate, set_emitter_shape, set_particle_lifetime, LifetimeInput, ParticleLifetimeInput, RateInput, ShapeInput, UvInput};
    use crate::model::parse_effect_document;

    fn tmpdir(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("bp-pack-test-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.to_string_lossy().to_string()
    }

    #[test]
    fn init_project_creates_manifest() {
        let dir = tmpdir("init");
        let meta = init_project(&dir, Some("test"), Some("desc"), None).unwrap();
        assert_eq!(meta.name, "test");
        let loaded = load_project(&dir).unwrap();
        assert_eq!(loaded.name, "test");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_and_load_effect_round_trips() {
        let dir = tmpdir("save");
        init_project(&dir, Some("p"), None, None).unwrap();
        let doc = r#"{
            "format_version": "1.10.0",
            "particle_effect": {
                "description": {
                    "identifier": "ex:p",
                    "basic_render_parameters": {
                        "material": "particles_add",
                        "texture": "textures/particle/tex.png"
                    }
                },
                "components": {
                    "minecraft:emitter_rate_steady": { "spawn_rate": 10 }
                }
            }
        }"#;
        let effect = parse_effect_document(doc, "$").unwrap();
        let (id, file) = save_effect_to_project(&dir, &effect).unwrap();
        assert_eq!(id, "ex:p");
        assert!(file.ends_with("particles/ex/p.json"));
        let loaded = load_effect_from_project(&dir, "ex:p").unwrap();
        assert_eq!(get_identifier(&loaded).as_deref(), Some("ex:p"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_effect_round_trips() {
        let dir = tmpdir("remove");
        init_project(&dir, Some("p"), None, None).unwrap();
        let doc = r#"{
            "format_version": "1.10.0",
            "particle_effect": {
                "description": {
                    "identifier": "ex:p",
                    "basic_render_parameters": {
                        "material": "particles_add",
                        "texture": "textures/particle/tex.png"
                    }
                },
                "components": {}
            }
        }"#;
        let effect = parse_effect_document(doc, "$").unwrap();
        save_effect_to_project(&dir, &effect).unwrap();
        let (id, _) = remove_effect_from_project(&dir, "ex:p").unwrap();
        assert_eq!(id, "ex:p");
        assert!(list_particle_files(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_pack_writes_files() {
        let dir = tmpdir("export");
        let out = tmpdir("export-out");
        init_project(&dir, Some("p"), None, None).unwrap();
        let doc = r#"{
            "format_version": "1.10.0",
            "particle_effect": {
                "description": {
                    "identifier": "ex:p",
                    "basic_render_parameters": {
                        "material": "particles_add",
                        "texture": "textures/particle/tex.png"
                    }
                },
                "components": {}
            }
        }"#;
        let effect = parse_effect_document(doc, "$").unwrap();
        save_effect_to_project(&dir, &effect).unwrap();
        let (files, _manifest) = export_pack(&dir, &out).unwrap();
        assert!(files.iter().any(|f| f == "manifest.json"));
        assert!(files.iter().any(|f| f == "particles/ex/p.json"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn export_pack_zip_produces_archive() {
        let dir = tmpdir("zip");
        init_project(&dir, Some("p"), None, None).unwrap();
        let out_zip = tmpdir("zip-out") + ".mcpack";
        let (archive, files) = export_pack_zip(&dir, &out_zip).unwrap();
        assert!(Path::new(&archive).exists());
        assert!(!files.is_empty());
        let bytes = std::fs::read(&out_zip).unwrap();
        // ZIP magic number
        assert_eq!(&bytes[0..2], b"PK");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&out_zip);
    }

    #[test]
    fn build_manifest_produces_valid_json() {
        let meta = create_project_metadata("my_pack", "d", DEFAULT_FORMAT_VERSION);
        let manifest = build_manifest(&meta);
        let findings = validate_manifest(&manifest, "manifest.json");
        assert!(findings_ok(&findings), "manifest findings: {:?}", findings);
    }

    #[test]
    fn typed_ops_save_valid_effects() {
        let dir = tmpdir("typed");
        init_project(&dir, Some("p"), None, None).unwrap();
        let doc = r#"{
            "format_version": "1.10.0",
            "particle_effect": {
                "description": {
                    "identifier": "ex:p",
                    "basic_render_parameters": {
                        "material": "particles_add",
                        "texture": "textures/particle/tex.png"
                    }
                },
                "components": {}
            }
        }"#;
        let mut effect = parse_effect_document(doc, "$").unwrap();
        set_emitter_rate(&mut effect, RateInput {
            mode: "steady".into(), num_particles: None,
            spawn_rate: Some(Json::Num(10.0)), max_particles: Some(Json::Num(100.0)),
            spawn_rate_expression: None,
        }).unwrap();
        set_emitter_lifetime(&mut effect, LifetimeInput {
            mode: "looping".into(), active_time: Some(Json::Num(1.0)),
            delay_time: None, activation_expression: None,
        }).unwrap();
        set_emitter_shape(&mut effect, ShapeInput {
            shape: "point".into(), offset: None, radius: None, half_dimensions: None,
            direction: None, surface_only: None, plane_normal: None, custom: None,
        }).unwrap();
        set_particle_lifetime(&mut effect, ParticleLifetimeInput {
            mode: "expression".into(), max_lifetime: Some(Json::Num(1.0)),
            lifetime: None, expiration_event: None,
        }).unwrap();
        set_billboard_size(&mut effect, Json::Arr(vec![Json::Num(0.1), Json::Num(0.1)]));
        set_billboard_uv(&mut effect, UvInput {
            texture_width: Some(Json::Num(128.0)), texture_height: Some(Json::Num(128.0)),
            uv: Some(Json::Arr(vec![Json::Num(0.0), Json::Num(0.0)])),
            uv_size: Some(Json::Arr(vec![Json::Num(8.0), Json::Num(8.0)])),
            flipbook: None,
        });
        save_effect_to_project(&dir, &effect).unwrap();
        // The saved file must validate when loaded back.
        let loaded = load_effect_from_project(&dir, "ex:p").unwrap();
        let result = validate_effect(&loaded, None);
        assert!(result.ok, "errors: {:?}", result.errors);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
