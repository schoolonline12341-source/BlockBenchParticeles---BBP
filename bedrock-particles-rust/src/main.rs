//! bedrock-particles — headless, AI-oriented editor for Minecraft: Bedrock
//! Edition particle effects. See docs/AI_TOOLS.md for the full contract.
//! Mirrors the Node.js core's `main.js` CLI, envelope and exit codes.

mod blueprint;
mod components;
mod docs;
mod json;
mod model;
mod molang;
mod pack;
mod util;
mod validation;

use std::path::Path;
use std::process::ExitCode;

use json::{parse as json_parse, stringify as json_stringify, Json, Obj};
use model::{
    assert_effect_identifier, get_identifier, parse_effect_document,
    serialize_effect_document, Effect, ModelError, ProjectMeta,
    SUPPORTED_FORMAT_VERSIONS, DEFAULT_FORMAT_VERSION,
};
use molang::validate as validate_molang;
use validation::validate_effect;
use blueprint::build_from_blueprint;
use pack::{
    export_pack, export_pack_zip, init_project, list_particle_files, load_effect_from_project,
    load_project, remove_effect_from_project, save_effect_to_project, validate_project, PackError,
};
use util::{assert_safe_relative_path, read_text_file, write_file_atomic, IoError, Lock};

const VERSION: &str = env!("CARGO_PKG_VERSION");

// --- output helpers ------------------------------------------------------

struct Cli {
    json_mode: bool,
}

impl Cli {
    fn emit_envelope(&self, ok: bool, data: Json) {
        if ok {
            let mut env = Obj::new();
            env.insert("ok".into(), Json::Bool(true));
            env.insert("data".into(), data);
            print!("{}", json_stringify(&Json::Obj(env), 0));
        } else {
            let mut err = Obj::new();
            if let Json::Obj(pairs) = &data {
                for (k, v) in pairs.iter() {
                    err.insert(k.clone(), v.clone());
                }
            }
            let mut env = Obj::new();
            env.insert("ok".into(), Json::Bool(false));
            env.insert("error".into(), Json::Obj(err));
            print!("{}", json_stringify(&Json::Obj(env), 0));
        }
    }

    fn fail(&self, code: &str, message: &str, details: Json, exit_code: i32) -> ExitCode {
        if self.json_mode {
            let mut err = Obj::new();
            err.insert("code".into(), Json::Str(code.to_string()));
            err.insert("message".into(), Json::Str(message.to_string()));
            err.insert("details".into(), details);
            self.emit_envelope(false, Json::Obj(err));
        } else {
            eprintln!("error [{}]: {}", code, message);
        }
        ExitCode::from(exit_code as u8)
    }

    fn emit_warnings(&self, warnings: &[validation::Finding]) {
        for w in warnings {
            eprintln!("warning [{}]: {}", w.code, w.message);
        }
    }

    fn print_human(&self, text: &str) {
        if !self.json_mode {
            println!("{}", text);
        }
    }
}

// --- argument parsing ----------------------------------------------------

#[derive(Debug, Default)]
struct Opts {
    positional: Vec<String>,
    flags: Obj,
}

impl Opts {
    fn get(&self, key: &str) -> Option<&Json> {
        self.flags.obj_get(key)
    }
    fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| v.as_str())
    }
    fn get_flag(&self, key: &str) -> bool {
        match self.get(key) {
            Some(Json::Bool(true)) => true,
            Some(Json::Str(s)) => s == "true",
            _ => false,
        }
    }
}

fn parse_args(argv: &[String]) -> Opts {
    let mut opts = Opts::default();
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "--json" {
            // handled by caller via global; keep flag visible
            opts.flags.insert("json".into(), Json::Bool(true));
        } else if arg == "--help" || arg == "-h" {
            opts.flags.insert("help".into(), Json::Bool(true));
        } else if arg == "--version" || arg == "-v" {
            opts.flags.insert("version".into(), Json::Bool(true));
        } else if let Some(rest) = arg.strip_prefix("--") {
            let value = argv.get(i + 1);
            match value {
                Some(v) if !v.starts_with("--") => {
                    opts.flags.insert(rest.to_string(), Json::Str(v.clone()));
                    i += 1;
                }
                _ => {
                    opts.flags.insert(rest.to_string(), Json::Bool(true));
                }
            }
        } else {
            opts.positional.push(arg.clone());
        }
        i += 1;
    }
    opts
}

const USAGE: &str = r#"bedrock-particles 0.1.0 — headless Bedrock particle effect editor

Usage:
  bedrock-particles <command> [args] [--json] [--project <dir>]

Commands:
  pack init <dir> [--name N] [--description D] [--format-version V]
  pack show
  pack validate
  pack export --output <dir> [--mcpack]

  particle new <identifier> --material M --texture T
  particle show <identifier>
  particle remove <identifier>
  particle set-render <identifier> --material M --texture T
  particle validate [identifier]

  component add <identifier> <component-id> [--set <json>]
  component remove <identifier> <component-id>
  component set <identifier> <component-id> --set <json>
  component show <identifier> <component-id>

  emitter set-rate <identifier> --mode instant|steady|manual [...]
  emitter set-lifetime <identifier> --mode once|looping|expression [...]
  emitter set-shape <identifier> --shape point|sphere|box|disc|custom [...]
  emitter show <identifier>

  appearance set-size <identifier> --size w,h
  appearance set-billboard <identifier> --facing MODE [--custom-direction x,y,z]
  appearance set-uv <identifier> [--uv x,y] [--uv-size w,h] [--tex-width W] [--tex-height H] [--flipbook <json>]
  appearance set-color <identifier> --color <json>
  appearance show <identifier>

  molang validate <expression> [--file <path>]
  build --blueprint <file> [--project <dir> | --output <file>]
  import particle <file> [--identifier I]
  export particle <identifier> --output <file>
  capabilities
  schema <components|blueprint|envelope|cli>

Use --json for machine-readable output: {"ok":true,"data":...} or
{"ok":false,"error":{"code","message","details"}}.
Exit codes: 0 success, 1 usage/IO/internal error, 2 validation error."#;

fn cli_from_opts(opts: &Opts) -> Cli {
    Cli { json_mode: opts.get_flag("json") }
}

// --- effect helpers ------------------------------------------------------

fn must_parse_effect(text: &str, source: &str, cli: &Cli) -> Result<Effect, ExitCode> {
    match parse_effect_document(text, source) {
        Ok(e) => Ok(e),
        Err(err) => Err(cli.fail(
            err.code,
            &err.message,
            Json::Null,
            if err.code == "UNSUPPORTED_FORMAT_VERSION" { 2 } else { 1 },
        )),
    }
}

fn mutate_and_save(
    cli: &Cli,
    project_dir: &str,
    identifier: &str,
    mutate: impl FnOnce(&mut Effect) -> Result<(), ExitCode>,
) -> Result<(String, String, Vec<validation::Finding>), ExitCode> {
    let effect = match load_effect_from_project(project_dir, identifier) {
        Ok(e) => e,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    let mut effect = effect;
    mutate(&mut effect)?;
    let result = validate_effect(&effect, Some(Path::new(project_dir).join("textures").as_path()));
    if !result.ok {
        let findings = findings_json(&result.errors);
        return Err(cli.fail("VALIDATION_ERROR", "mutation produced an invalid effect; nothing was saved", findings, 2));
    }
    let saved = match save_effect_to_project(project_dir, &effect) {
        Ok(s) => s,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    Ok((saved.0, saved.1, result.warnings))
}

fn mutate_result_json(result: &(String, String, Vec<validation::Finding>)) -> Json {
    let mut data = Obj::new();
    data.insert("identifier".into(), Json::Str(result.0.clone()));
    data.insert("file".into(), Json::Str(result.1.clone()));
    data.insert("warnings".into(), findings_json(&result.2));
    Json::Obj(data)
}

fn with_project<T>(
    cli: &Cli,
    opts: &Opts,
    fn_: impl FnOnce(&str) -> Result<T, ExitCode>,
) -> Result<T, ExitCode> {
    let project_dir = opts.get_str("project").unwrap_or(".").to_string();
    let dir = std::path::Path::new(&project_dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&project_dir));
    let dir_str = dir.display().to_string();
    let _lock = match Lock::acquire(&dir) {
        Ok(l) => l,
        Err(e) => return Err(fail_io(cli, &e)),
    };
    if let Err(e) = load_project(&dir_str) {
        return Err(fail_pack(cli, &e));
    }
    fn_(&dir_str)
}

fn fail_pack(cli: &Cli, e: &PackError) -> ExitCode {
    let details = if e.details.is_empty() { Json::Null } else {
        let mut o = Obj::new();
        for (k, v) in &e.details {
            o.insert(k.clone(), v.clone());
        }
        Json::Obj(o)
    };
    cli.fail(e.code, &e.message, details, 2)
}

fn fail_io(cli: &Cli, e: &IoError) -> ExitCode {
    let details = if e.details.is_empty() { Json::Null } else {
        let mut o = Obj::new();
        for (k, v) in &e.details {
            o.insert(k.clone(), v.clone());
        }
        Json::Obj(o)
    };
    cli.fail(e.code, &e.message, details, 1)
}

fn fail_model(cli: &Cli, e: &ModelError) -> ExitCode {
    cli.fail(e.code, &e.message, Json::Null, 2)
}

fn parse_json_arg(cli: &Cli, raw: &str, flag: &str) -> Result<Json, ExitCode> {
    match json_parse(raw, flag) {
        Ok(v) => Ok(v),
        Err(e) => Err(cli.fail("INVALID_JSON", &format!("{} is not valid JSON: {}", flag, e.message), Json::Null, 1)),
    }
}

fn findings_json(findings: &[validation::Finding]) -> Json {
    Json::Arr(
        findings
            .iter()
            .map(|f| {
                let mut o = Obj::new();
                o.insert("severity".into(), Json::Str(f.severity.into()));
                o.insert("code".into(), Json::Str(f.code.into()));
                o.insert("message".into(), Json::Str(f.message.clone()));
                o.insert("path".into(), Json::Str(f.path.clone()));
                Json::Obj(o)
            })
            .collect(),
    )
}

fn number_arg(cli: &Cli, opts: &Opts, key: &str) -> Result<Option<Json>, ExitCode> {
    match opts.get(key) {
        None => Ok(None),
        Some(Json::Str(raw)) => {
            match raw.parse::<f64>() {
                Ok(n) if n.is_finite() => Ok(Some(Json::Num(n))),
                _ => Err(cli.fail("INVALID_NUMBER", &format!("option --{} must be a number, got {:?}", key, raw), Json::Null, 1)),
            }
        }
        Some(Json::Num(n)) => Ok(Some(Json::Num(*n))),
        Some(other) => Err(cli.fail("INVALID_NUMBER", &format!("option --{} must be a number, got {:?}", key, other), Json::Null, 1)),
    }
}

fn bool_arg(opts: &Opts, key: &str) -> bool {
    match opts.get(key) {
        Some(Json::Bool(true)) => true,
        Some(Json::Str(s)) => s == "true",
        _ => false,
    }
}

// --- command handlers ----------------------------------------------------

fn cmd_pack_init(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let dir = match opts.positional.first() {
        Some(d) => d.clone(),
        None => return Err(cli.fail("USAGE", "usage: pack init <dir> [--name N] [--description D] [--format-version V]", Json::Null, 1)),
    };
    let name = opts.get_str("name").map(|s| s.to_string()).unwrap_or_else(|| {
        std::path::Path::new(&dir)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("pack")
            .to_string()
    });
    let meta = match init_project(&dir, Some(&name), opts.get_str("description"), opts.get_str("format-version")) {
        Ok(m) => m,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("project".into(), Json::Str(dir));
        data.insert("pack".into(), project_meta_json(&meta));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Initialized particle project at {}", dir));
        cli.print_human(&format!("  pack name:    {}", meta.name));
        cli.print_human(&format!("  format_version: {}", meta.format_version));
    }
    Ok(())
}

fn project_meta_json(meta: &ProjectMeta) -> Json {
    let mut pack = Obj::new();
    pack.insert("name".into(), Json::Str(meta.name.clone()));
    pack.insert("description".into(), Json::Str(meta.description.clone()));
    pack.insert("format_version".into(), Json::Str(meta.format_version.clone()));
    let mut o = Obj::new();
    o.insert("schema_version".into(), Json::Num(meta.schema_version as f64));
    o.insert("pack".into(), Json::Obj(pack));
    Json::Obj(o)
}

fn cmd_pack_show(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    let meta = match load_project(&dir_str) {
        Ok(m) => m,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    let files = list_particle_files(&dir_str);
    let mut effects = Vec::new();
    for (file, rel_path) in files {
        let identifier = match read_text_file(&file, util::MAX_FILE_BYTES) {
            Ok(text) => must_parse_effect(&text, &file.display().to_string(), cli).ok().and_then(|e| get_identifier(&e)),
            Err(_) => None,
        };
        let mut o = Obj::new();
        o.insert("file".into(), Json::Str(rel_path));
        o.insert("identifier".into(), identifier.map(Json::Str).unwrap_or(Json::Null));
        effects.push(Json::Obj(o));
    }
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("pack".into(), project_meta_json(&meta));
        data.insert("particles".into(), Json::Arr(effects));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Project: {}", dir_str));
        cli.print_human(&format!("  pack name:    {}", meta.name));
        cli.print_human(&format!("  description:  {}", if meta.description.is_empty() { "(none)".to_string() } else { meta.description.clone() }));
        cli.print_human(&format!("  format_version: {}", meta.format_version));
        cli.print_human(&format!("  particle effects ({}):", effects.len()));
        for e in effects {
            let id = e.obj_get("identifier").and_then(|v| v.as_str()).unwrap_or("(unparseable)");
            let f = e.obj_get("file").and_then(|v| v.as_str()).unwrap_or("");
            cli.print_human(&format!("    {}  [{}]", id, f));
        }
    }
    Ok(())
}

fn cmd_pack_validate(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    let (ok, errors, warnings, effects) = match validate_project(&dir_str) {
        Ok(r) => r,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    cli.emit_warnings(&warnings);
    if !ok {
        if cli.json_mode {
            let mut details = Obj::new();
            details.insert("errors".into(), findings_json(&errors));
            details.insert("warnings".into(), findings_json(&warnings));
            details.insert("effects".into(), Json::Arr(effects));
            cli.emit_envelope(false, Json::Obj({
                let mut o = Obj::new();
                o.insert("code".into(), Json::Str("VALIDATION_ERROR".into()));
                o.insert("message".into(), Json::Str(format!("{} validation error(s) in {}", errors.len(), dir_str)));
                o.insert("details".into(), Json::Obj(details));
                o
            }));
        } else {
            for e in effects {
                let id = e.obj_get("identifier").and_then(|v| v.as_str()).unwrap_or("(unparseable)");
                let f = e.obj_get("file").and_then(|v| v.as_str()).unwrap_or("");
                let er = e.obj_get("errors").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let w = e.obj_get("warnings").and_then(|v| v.as_f64()).unwrap_or(0.0);
                cli.print_human(&format!("{}  {}  errors={} warnings={}", id, f, er as u64, w as u64));
            }
            for err in &errors {
                cli.print_human(&format!("error [{}]: {}", err.code, err.message));
            }
            cli.print_human(&format!("project has {} error(s)", errors.len()));
        }
        return Err(ExitCode::from(2));
    }
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("project".into(), Json::Str(dir_str));
        data.insert("ok".into(), Json::Bool(true));
        data.insert("errors".into(), Json::Arr(vec![]));
        data.insert("warnings".into(), findings_json(&warnings));
        data.insert("effects".into(), Json::Arr(effects));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        for e in effects {
            let id = e.obj_get("identifier").and_then(|v| v.as_str()).unwrap_or("(unparseable)");
            let f = e.obj_get("file").and_then(|v| v.as_str()).unwrap_or("");
            let er = e.obj_get("errors").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let w = e.obj_get("warnings").and_then(|v| v.as_f64()).unwrap_or(0.0);
            cli.print_human(&format!("{}  {}  errors={} warnings={}", id, f, er as u64, w as u64));
        }
        cli.print_human("project is valid");
    }
    Ok(())
}

fn cmd_pack_export(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let output = match opts.get_str("output") {
        Some(o) => o.to_string(),
        None => return Err(cli.fail("USAGE", "usage: pack export --output <dir> [--mcpack]", Json::Null, 1)),
    };
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    let result = if opts.get_flag("mcpack") {
        match export_pack_zip(&dir_str, &output) {
            Ok(r) => {
                let mut o = Obj::new();
                o.insert("archive".into(), Json::Str(r.0.clone()));
                o.insert("files".into(), Json::Arr(r.1.iter().map(|s| Json::Str(s.clone())).collect()));
                Json::Obj(o)
            }
            Err(e) => return Err(fail_pack(cli, &e)),
        }
    } else {
        match export_pack(&dir_str, &output) {
            Ok((written, _manifest)) => {
                let mut o = Obj::new();
                o.insert("files".into(), Json::Arr(written.iter().map(|s| Json::Str(s.clone())).collect()));
                Json::Obj(o)
            }
            Err(e) => return Err(fail_pack(cli, &e)),
        }
    };
    let (archive_or_output, files) = match result.obj_get("archive") {
        Some(Json::Str(a)) => (a.clone(), result.obj_get("files").and_then(|f| f.as_arr()).cloned().unwrap_or_default()),
        _ => (output.clone(), result.obj_get("files").and_then(|f| f.as_arr()).cloned().unwrap_or_default()),
    };
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("output".into(), Json::Str(archive_or_output));
        data.insert("files".into(), Json::Arr(files.iter().map(|s| Json::Str(s.as_str().unwrap_or("").to_string())).collect()));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Exported resource pack to {}", archive_or_output));
        for f in files {
            cli.print_human(&format!("  {}", f.as_str().unwrap_or("")));
        }
    }
    Ok(())
}

fn cmd_particle_new(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let identifier = match opts.positional.first() {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: particle new <identifier> --material M --texture T", Json::Null, 1)),
    };
    let material = match opts.get_str("material") {
        Some(m) => m.to_string(),
        None => return Err(cli.fail("MISSING_FIELD", "--material is required", Json::Null, 1)),
    };
    let texture = match opts.get_str("texture") {
        Some(t) => t.to_string(),
        None => return Err(cli.fail("MISSING_FIELD", "--texture is required", Json::Null, 1)),
    };
    if let Err(e) = assert_safe_relative_path(&texture, "texture") {
        return Err(cli.fail("UNSAFE_TEXTURE_PATH", &e.message, Json::Null, 1));
    }
    let mut description = Obj::new();
    description.insert("identifier".into(), Json::Str(identifier.clone()));
    let mut render = Obj::new();
    render.insert("material".into(), Json::Str(material));
    render.insert("texture".into(), Json::Str(texture));
    description.insert("basic_render_parameters".into(), Json::Obj(render));
    let mut particle_effect = Obj::new();
    particle_effect.insert("description".into(), Json::Obj(description.clone()));
    particle_effect.insert("components".into(), Json::Obj(Obj::new()));

    let mut effect = Effect {
        format_version: DEFAULT_FORMAT_VERSION.to_string(),
        particle_effect: Json::Obj(particle_effect),
        description: Json::Obj(description),
        components: Json::Obj(Obj::new()),
        events: None,
    };

    // default component set (same as Node core)
    let _ = components::set_emitter_rate(&mut effect, components::RateInput {
        mode: "steady".into(),
        num_particles: None,
        spawn_rate: Some(Json::Num(10.0)),
        max_particles: Some(Json::Num(100.0)),
        spawn_rate_expression: None,
    });
    let _ = components::set_emitter_lifetime(&mut effect, components::LifetimeInput {
        mode: "looping".into(),
        active_time: Some(Json::Num(1.0)),
        delay_time: None,
        activation_expression: None,
    });
    let _ = components::set_emitter_shape(&mut effect, components::ShapeInput {
        shape: "point".into(),
        offset: None,
        radius: None,
        half_dimensions: None,
        direction: None,
        surface_only: None,
        plane_normal: None,
        custom: None,
    });
    let _ = components::set_particle_lifetime(&mut effect, components::ParticleLifetimeInput {
        mode: "expression".into(),
        max_lifetime: Some(Json::Num(1.0)),
        lifetime: None,
        expiration_event: None,
    });
    components::set_initial_speed(&mut effect, Json::Num(0.0));
    components::set_dynamic_motion(&mut effect, None, None);
    components::set_billboard_size(&mut effect, Json::Arr(vec![Json::Num(0.1), Json::Num(0.1)]));
    components::set_billboard_uv(&mut effect, components::UvInput {
        texture_width: Some(Json::Num(128.0)),
        texture_height: Some(Json::Num(128.0)),
        uv: Some(Json::Arr(vec![Json::Num(0.0), Json::Num(0.0)])),
        uv_size: Some(Json::Arr(vec![Json::Num(8.0), Json::Num(8.0)])),
        flipbook: None,
    });

    let result = validate_effect(&effect, None);
    if !result.ok {
        return Err(cli.fail("VALIDATION_ERROR", "generated effect is invalid", findings_json(&result.errors), 2));
    }
    cli.emit_warnings(&result.warnings);
    let saved = match with_project(cli, opts, |dir| save_effect_to_project(dir, &effect).map_err(|e| fail_pack(cli, &e))) {
        Ok(s) => s,
        Err(code) => return Err(code),
    };
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("identifier".into(), Json::Str(saved.0));
        data.insert("file".into(), Json::Str(saved.1));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Created particle effect {}", saved.0));
        cli.print_human(&format!("  file: {}", saved.1));
    }
    Ok(())
}

fn cmd_particle_show(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let identifier = match opts.positional.first() {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: particle show <identifier>", Json::Null, 1)),
    };
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    let effect = match load_effect_from_project(&dir_str, &identifier) {
        Ok(e) => e,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("identifier".into(), Json::Str(identifier));
        let mut eff = Obj::new();
        eff.insert("format_version".into(), Json::Str(effect.format_version.clone()));
        eff.insert("particle_effect".into(), effect.particle_effect.clone());
        data.insert("effect".into(), Json::Obj(eff));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Particle effect: {}", get_identifier(&effect).unwrap_or_else(|| "(missing identifier)".to_string())));
        cli.print_human(&json_stringify(&effect.particle_effect, 2));
    }
    Ok(())
}

fn cmd_particle_remove(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let identifier = match opts.positional.first() {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: particle remove <identifier>", Json::Null, 1)),
    };
    let result = with_project(cli, opts, |dir| {
        remove_effect_from_project(dir, &identifier).map_err(|e| fail_pack(cli, &e))
    })?;
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("identifier".into(), Json::Str(result.0));
        data.insert("removed".into(), Json::Bool(true));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Removed particle effect {}", result.0));
    }
    Ok(())
}

fn cmd_particle_set_render(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let identifier = match opts.positional.first() {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: particle set-render <identifier> --material M --texture T", Json::Null, 1)),
    };
    let material = match opts.get_str("material") {
        Some(m) => m.to_string(),
        None => return Err(cli.fail("MISSING_FIELD", "--material is required", Json::Null, 1)),
    };
    let texture = match opts.get_str("texture") {
        Some(t) => t.to_string(),
        None => return Err(cli.fail("MISSING_FIELD", "--texture is required", Json::Null, 1)),
    };
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    let result = mutate_and_save(cli, &dir_str, &identifier, |effect| {
        let mut render = Obj::new();
        render.insert("material".into(), Json::Str(material));
        render.insert("texture".into(), Json::Str(texture));
        if let Json::Obj(desc) = &mut effect.description {
            desc.insert("basic_render_parameters".into(), Json::Obj(render.clone()));
        }
        if let Json::Obj(pe) = &mut effect.particle_effect {
            let mut desc = Obj::new();
            desc.insert("identifier".into(), Json::Str(identifier.clone()));
            desc.insert("basic_render_parameters".into(), Json::Obj(render));
            pe.insert("description".into(), Json::Obj(desc));
        }
        Ok(())
    })?;
    cli.emit_warnings(&result.2);
    if cli.json_mode {
        cli.emit_envelope(true, mutate_result_json(&result));
    } else {
        cli.print_human(&format!("Updated render parameters for {}", identifier));
    }
    Ok(())
}

fn cmd_particle_validate(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    if let Some(identifier) = &opts.positional.first() {
        let effect = match load_effect_from_project(&dir_str, identifier) {
            Ok(e) => e,
            Err(e) => return Err(fail_pack(cli, &e)),
        };
        let result = validate_effect(&effect, Some(Path::new(&dir_str).join("textures").as_path()));
        cli.emit_warnings(&result.warnings);
        if !result.ok {
            if cli.json_mode {
                let mut details = Obj::new();
                details.insert("identifier".into(), Json::Str(identifier.to_string()));
                details.insert("errors".into(), findings_json(&result.errors));
                details.insert("warnings".into(), findings_json(&result.warnings));
                cli.emit_envelope(false, Json::Obj({
                    let mut o = Obj::new();
                    o.insert("code".into(), Json::Str("VALIDATION_ERROR".into()));
                    o.insert("message".into(), Json::Str(format!("{}: {} validation error(s)", identifier, result.errors.len())));
                    o.insert("details".into(), Json::Obj(details));
                    o
                }));
            } else {
                cli.print_human(&format!("{}: errors={} warnings={}", identifier, result.errors.len(), result.warnings.len()));
                for err in &result.errors {
                    cli.print_human(&format!("  error [{}]: {}", err.code, err.message));
                }
            }
            return Err(ExitCode::from(2));
        }
        if cli.json_mode {
            let mut data = Obj::new();
            data.insert("identifier".into(), Json::Str(identifier.to_string()));
            data.insert("ok".into(), Json::Bool(true));
            data.insert("errors".into(), Json::Arr(vec![]));
            data.insert("warnings".into(), findings_json(&result.warnings));
            cli.emit_envelope(true, Json::Obj(data));
        } else {
            cli.print_human(&format!("{}: valid ({} warning(s))", identifier, result.warnings.len()));
        }
        return Ok(());
    }
    cmd_pack_validate(cli, opts)
}

fn get_component<'a>(effect: &'a Effect, name: &str) -> Option<&'a Json> {
    effect.components.obj_get(name)
}

fn cmd_component(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let sub = match opts.positional.first() {
        Some(s) => s.clone(),
        None => return Err(cli.fail("USAGE", "usage: component add|remove|set|show <identifier> <component-id> [--set <json>]", Json::Null, 1)),
    };
    let identifier = match opts.positional.get(1) {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: component add|remove|set|show <identifier> <component-id> [--set <json>]", Json::Null, 1)),
    };
    let component_id = match opts.positional.get(2) {
        Some(c) => c.clone(),
        None => return Err(cli.fail("USAGE", "usage: component add|remove|set|show <identifier> <component-id> [--set <json>]", Json::Null, 1)),
    };

    if sub == "show" {
        let dir = opts.get_str("project").unwrap_or(".").to_string();
        let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
        let dir_str = resolved.display().to_string();
        let effect = match load_effect_from_project(&dir_str, &identifier) {
            Ok(e) => e,
            Err(e) => return Err(fail_pack(cli, &e)),
        };
        let value = match get_component(&effect, &component_id) {
            Some(v) => v.clone(),
            None => return Err(cli.fail("NOT_FOUND", &format!("component {} not present on {}", component_id, identifier), Json::Null, 1)),
        };
        if cli.json_mode {
            let mut data = Obj::new();
            data.insert("identifier".into(), Json::Str(identifier));
            data.insert("component".into(), Json::Str(component_id));
            data.insert("value".into(), value);
            cli.emit_envelope(true, Json::Obj(data));
        } else {
            let mut o = Obj::new();
            o.insert("component".into(), Json::Str(component_id));
            o.insert("value".into(), value);
            cli.print_human(&json_stringify(&Json::Obj(o), 2));
        }
        return Ok(());
    }

    if sub == "remove" {
        let result = with_project(cli, opts, |dir| {
            mutate_and_save(cli, dir, &identifier, |effect| {
                if !model_remove_component(effect, &component_id) {
                    return Err(cli.fail("NOT_FOUND", &format!("component {} not present on {}", component_id, identifier), Json::Null, 1));
                }
                Ok(())
            })
        })
        .map_err(|code| code)?;
        cli.emit_warnings(&result.2);
        if cli.json_mode {
            cli.emit_envelope(true, mutate_result_json(&result));
        } else {
            cli.print_human(&format!("Removed component {} from {}", component_id, identifier));
        }
        return Ok(());
    }

    // add / set
    let value = if let Some(raw) = opts.get_str("set") {
        match parse_json_arg(cli, raw, "--set") {
            Ok(v) => v,
            Err(code) => return Err(code),
        }
    } else if sub == "set" {
        return Err(cli.fail("MISSING_FIELD", "component set requires --set <json>", Json::Null, 1));
    } else {
        Json::Obj(Obj::new())
    };
    if !matches!(value, Json::Obj(_)) {
        return Err(cli.fail("INVALID_FIELD_TYPE", "component value must be a JSON object", Json::Null, 1));
    }
    let result = with_project(cli, opts, |dir| {
        mutate_and_save(cli, dir, &identifier, |effect| {
            model_set_component(effect, &component_id, &value);
            Ok(())
        })
    })?;
    cli.emit_warnings(&result.2);
    if cli.json_mode {
        cli.emit_envelope(true, mutate_result_json(&result));
    } else {
        cli.print_human(&format!("{} component {} on {}", if sub == "add" { "Added" } else { "Set" }, component_id, identifier));
    }
    Ok(())
}

fn model_remove_component(effect: &mut Effect, name: &str) -> bool {
    effect.components.remove(name)
}

fn model_set_component(effect: &mut Effect, name: &str, value: &Json) {
    effect.components.insert(name.to_string(), value.clone());
}

fn cmd_emitter(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let sub = match opts.positional.first() {
        Some(s) => s.clone(),
        None => return Err(cli.fail("USAGE", "usage: emitter set-rate|set-lifetime|set-shape|show <identifier> ...", Json::Null, 1)),
    };
    let identifier = match opts.positional.get(1) {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: emitter set-rate|set-lifetime|set-shape|show <identifier> ...", Json::Null, 1)),
    };
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();

    if sub == "show" {
        let effect = match load_effect_from_project(&dir_str, &identifier) {
            Ok(e) => e,
            Err(e) => return Err(fail_pack(cli, &e)),
        };
        let emitter_ids = [
            "minecraft:emitter_rate_instant", "minecraft:emitter_rate_steady", "minecraft:emitter_rate_manual",
            "minecraft:emitter_lifetime_once", "minecraft:emitter_lifetime_looping", "minecraft:emitter_lifetime_expression",
            "minecraft:emitter_shape_point", "minecraft:emitter_shape_box", "minecraft:emitter_shape_sphere",
            "minecraft:emitter_shape_disc", "minecraft:emitter_shape_custom",
            "minecraft:emitter_local_space", "minecraft:emitter_initialization",
        ];
        let mut picked = Obj::new();
        for id in emitter_ids {
            if let Some(v) = get_component(&effect, id) {
                picked.insert(id.to_string(), v.clone());
            }
        }
        if cli.json_mode {
            let mut data = Obj::new();
            data.insert("identifier".into(), Json::Str(identifier));
            data.insert("emitter".into(), Json::Obj(picked));
            cli.emit_envelope(true, Json::Obj(data));
        } else {
            let mut o = Obj::new();
            o.insert("identifier".into(), Json::Str(identifier));
            o.insert("emitter".into(), Json::Obj(picked));
            cli.print_human(&json_stringify(&Json::Obj(o), 2));
        }
        return Ok(());
    }

    let result = with_project(cli, opts, |d| {
        mutate_and_save(cli, d, &identifier, |effect| {
            match sub.as_str() {
                "set-rate" => {
                    components::set_emitter_rate(effect, components::RateInput {
                        mode: opts.get_str("mode").unwrap_or("").to_string(),
                        num_particles: opts.get("num-particles").cloned(),
                        spawn_rate: number_arg(cli, opts, "spawn-rate").unwrap_or(opts.get("spawn-rate").cloned()),
                        max_particles: number_arg(cli, opts, "max-particles").unwrap_or(None),
                        spawn_rate_expression: opts.get("spawn-rate-expression").cloned(),
                    })
                    .map_err(|m| cli.fail("INVALID_FIELD_TYPE", &m, Json::Null, 2))?;
                }
                "set-lifetime" => {
                    components::set_emitter_lifetime(effect, components::LifetimeInput {
                        mode: opts.get_str("mode").unwrap_or("").to_string(),
                        active_time: number_arg(cli, opts, "active-time").unwrap_or(None),
                        delay_time: number_arg(cli, opts, "delay-time").unwrap_or(None),
                        activation_expression: opts.get("activation").cloned(),
                    })
                    .map_err(|m| cli.fail("INVALID_FIELD_TYPE", &m, Json::Null, 2))?;
                }
                "set-shape" => {
                    let custom = if let Some(raw) = opts.get_str("custom") {
                        match parse_json_arg(cli, raw, "--custom") {
                            Ok(v) => Some(v),
                            Err(code) => return Err(code),
                        }
                    } else {
                        None
                    };
                    let offset = match opts.get("offset") {
                        Some(Json::Str(s)) => {
                            match components::coerce_vec(s, 3, "offset") {
                                Ok(v) => Some(Json::Arr(v)),
                                Err(m) => return Err(cli.fail("INVALID_FIELD_TYPE", &m, Json::Null, 2)),
                            }
                        }
                        other => other.cloned(),
                    };
                    let half_dimensions = match opts.get("half-dims") {
                        Some(Json::Str(s)) => {
                            match components::coerce_vec(s, 3, "half_dimensions") {
                                Ok(v) => Some(Json::Arr(v)),
                                Err(m) => return Err(cli.fail("INVALID_FIELD_TYPE", &m, Json::Null, 2)),
                            }
                        }
                        other => other.cloned(),
                    };
                    components::set_emitter_shape(effect, components::ShapeInput {
                        shape: opts.get_str("shape").unwrap_or("").to_string(),
                        offset,
                        radius: number_arg(cli, opts, "radius").unwrap_or(None),
                        half_dimensions,
                        direction: opts.get("direction").cloned(),
                        plane_normal: opts.get("plane-normal").cloned(),
                        surface_only: if opts.get("surface-only").is_none() { None } else { Some(Json::Bool(bool_arg(opts, "surface-only"))) },
                        custom,
                    })
                    .map_err(|m| cli.fail("INVALID_FIELD_TYPE", &m, Json::Null, 2))?;
                }
                _ => return Err(cli.fail("USAGE", "usage: emitter set-rate|set-lifetime|set-shape|show <identifier> ...", Json::Null, 1)),
            }
            Ok(())
        })
    })?;
    cli.emit_warnings(&result.2);
    if cli.json_mode {
        cli.emit_envelope(true, mutate_result_json(&result));
    } else {
        cli.print_human(&format!("Updated emitter ({}) for {}", sub, identifier));
    }
    Ok(())
}

fn cmd_appearance(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let sub = match opts.positional.first() {
        Some(s) => s.clone(),
        None => return Err(cli.fail("USAGE", "usage: appearance set-size|set-billboard|set-uv|set-color|show <identifier> ...", Json::Null, 1)),
    };
    let identifier = match opts.positional.get(1) {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: appearance set-size|set-billboard|set-uv|set-color|show <identifier> ...", Json::Null, 1)),
    };
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();

    if sub == "show" {
        let effect = match load_effect_from_project(&dir_str, &identifier) {
            Ok(e) => e,
            Err(e) => return Err(fail_pack(cli, &e)),
        };
        let ids = [
            "minecraft:particle_appearance_billboard",
            "minecraft:particle_appearance_tinting",
            "minecraft:particle_appearance_disc",
            "minecraft:particle_initial_speed",
            "minecraft:particle_initial_spin",
        ];
        let mut picked = Obj::new();
        for id in ids {
            if let Some(v) = get_component(&effect, id) {
                picked.insert(id.to_string(), v.clone());
            }
        }
        if cli.json_mode {
            let mut data = Obj::new();
            data.insert("identifier".into(), Json::Str(identifier));
            data.insert("appearance".into(), Json::Obj(picked));
            cli.emit_envelope(true, Json::Obj(data));
        } else {
            let mut o = Obj::new();
            o.insert("identifier".into(), Json::Str(identifier));
            o.insert("appearance".into(), Json::Obj(picked));
            cli.print_human(&json_stringify(&Json::Obj(o), 2));
        }
        return Ok(());
    }

    let result = with_project(cli, opts, |d| {
        mutate_and_save(cli, d, &identifier, |effect| {
            match sub.as_str() {
                "set-size" => {
                    let raw = match opts.get_str("size") {
                        Some(s) => s.to_string(),
                        None => return Err(cli.fail("MISSING_FIELD", "--size w,h is required", Json::Null, 1)),
                    };
                    let vec = match components::coerce_vec(&raw, 2, "size") {
                        Ok(v) => v,
                        Err(_) => return Err(cli.fail("INVALID_FIELD_TYPE", "--size must be two comma-separated numbers", Json::Null, 1)),
                    };
                    components::set_billboard_size(effect, Json::Arr(vec));
                }
                "set-billboard" => {
                    let facing = match opts.get_str("facing") {
                        Some(f) => f.to_string(),
                        None => return Err(cli.fail("MISSING_FIELD", "--facing MODE is required", Json::Null, 1)),
                    };
                    let custom_direction = match opts.get_str("custom-direction") {
                        Some(raw) => match components::coerce_vec(raw, 3, "custom_direction") {
                            Ok(v) => Some(Json::Arr(v)),
                            Err(_) => return Err(cli.fail("INVALID_FIELD_TYPE", "--custom-direction must be three comma-separated numbers", Json::Null, 1)),
                        },
                        None => None,
                    };
                    components::set_billboard_facing(effect, Json::Str(facing), custom_direction);
                }
                "set-uv" => {
                    let flipbook = if let Some(raw) = opts.get_str("flipbook") {
                        match parse_json_arg(cli, raw, "--flipbook") {
                            Ok(v) => Some(v),
                            Err(code) => return Err(code),
                        }
                    } else {
                        None
                    };
                    components::set_billboard_uv(effect, components::UvInput {
                        texture_width: number_arg(cli, opts, "tex-width").unwrap_or(None),
                        texture_height: number_arg(cli, opts, "tex-height").unwrap_or(None),
                        uv: opts.get("uv").cloned(),
                        uv_size: opts.get("uv-size").cloned(),
                        flipbook,
                    });
                }
                "set-color" => {
                    let raw = match opts.get_str("color") {
                        Some(c) => c.to_string(),
                        None => return Err(cli.fail("MISSING_FIELD", "--color <json> is required", Json::Null, 1)),
                    };
                    let v = match parse_json_arg(cli, &raw, "--color") {
                        Ok(v) => v,
                        Err(code) => return Err(code),
                    };
                    components::set_tinting(effect, v);
                }
                _ => return Err(cli.fail("USAGE", "usage: appearance set-size|set-billboard|set-uv|set-color|show <identifier> ...", Json::Null, 1)),
            }
            Ok(())
        })
    });
    match result {
        Ok(r) => {
            cli.emit_warnings(&r.2);
            if cli.json_mode {
                cli.emit_envelope(true, mutate_result_json(&r));
            } else {
                cli.print_human(&format!("Updated appearance ({}) for {}", sub, identifier));
            }
            Ok(())
        }
        Err(code) => Err(code),
    }
}

fn cmd_molang_validate(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let expression = if let Some(file) = opts.get_str("file") {
        match read_text_file(Path::new(file), util::MAX_FILE_BYTES) {
            Ok(t) => t,
            Err(e) => return Err(fail_io(cli, &e)),
        }
    } else {
        opts.positional.join(" ")
    };
    if expression.trim().is_empty() {
        return Err(cli.fail("USAGE", "usage: molang validate <expression> [--file <path>]", Json::Null, 1));
    }
    let result = validate_molang(&expression);
    cli.emit_warnings(&result.warnings.iter().map(|w| validation::Finding {
        severity: "warning",
        code: w.code,
        message: w.message.clone(),
        path: "$".into(),
    }).collect::<Vec<_>>());
    if !result.ok {
        if cli.json_mode {
            let errs = Json::Arr(result.errors.iter().map(|e| {
                let mut o = Obj::new();
                o.insert("code".into(), Json::Str(e.code.into()));
                o.insert("message".into(), Json::Str(e.message.clone()));
                o.insert("at".into(), Json::Num(e.at as f64));
                Json::Obj(o)
            }).collect());
            let warns = Json::Arr(result.warnings.iter().map(|w| {
                let mut o = Obj::new();
                o.insert("code".into(), Json::Str(w.code.into()));
                o.insert("message".into(), Json::Str(w.message.clone()));
                o.insert("at".into(), Json::Num(w.at as f64));
                Json::Obj(o)
            }).collect());
            let mut details = Obj::new();
            details.insert("expression".into(), Json::Str(expression));
            details.insert("errors".into(), errs);
            details.insert("warnings".into(), warns);
            cli.emit_envelope(false, Json::Obj({
                let mut o = Obj::new();
                o.insert("code".into(), Json::Str("INVALID_MOLANG".into()));
                o.insert("message".into(), Json::Str(format!("{} Molang syntax error(s)", result.errors.len())));
                o.insert("details".into(), Json::Obj(details));
                o
            }));
        } else {
            for err in &result.errors {
                cli.print_human(&format!("error [{}]: {}", err.code, err.message));
            }
        }
        return Err(ExitCode::from(2));
    }
    if cli.json_mode {
        let warns = Json::Arr(result.warnings.iter().map(|w| {
            let mut o = Obj::new();
            o.insert("code".into(), Json::Str(w.code.into()));
            o.insert("message".into(), Json::Str(w.message.clone()));
            o.insert("at".into(), Json::Num(w.at as f64));
            Json::Obj(o)
        }).collect());
        let mut data = Obj::new();
        data.insert("expression".into(), Json::Str(expression));
        data.insert("ok".into(), Json::Bool(true));
        data.insert("errors".into(), Json::Arr(vec![]));
        data.insert("warnings".into(), warns);
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("expression is syntactically valid ({} warning(s))", result.warnings.len()));
    }
    Ok(())
}

fn cmd_build(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let blueprint_path = match opts.get_str("blueprint") {
        Some(b) => b.to_string(),
        None => return Err(cli.fail("USAGE", "usage: build --blueprint <file> [--project <dir> | --output <file>]", Json::Null, 1)),
    };
    let text = match read_text_file(Path::new(&blueprint_path), util::MAX_FILE_BYTES) {
        Ok(t) => t,
        Err(e) => return Err(fail_io(cli, &e)),
    };
    let bp = match json_parse(&text, &blueprint_path) {
        Ok(v) => v,
        Err(e) => return Err(cli.fail("INVALID_JSON", &format!("blueprint file is not valid JSON: {}", e.message), Json::Null, 1)),
    };
    let effect = match build_from_blueprint(&bp) {
        Ok(e) => e,
        Err(err) => {
            let details = if err.details.is_empty() { Json::Null } else {
                let mut o = Obj::new();
                for (k, v) in &err.details {
                    o.insert(k.clone(), v.clone());
                }
                Json::Obj(o)
            };
            return Err(cli.fail(err.code, &err.message, details, 2));
        }
    };
    let identifier = match assert_effect_identifier(&effect, "<blueprint>") {
        Ok(i) => i,
        Err(e) => return Err(fail_model(cli, &e)),
    };
    let result = validate_effect(&effect, None);
    if !result.ok {
        return Err(cli.fail("VALIDATION_ERROR", &format!("blueprint produced an invalid effect for {}", identifier), findings_json(&result.errors), 2));
    }
    cli.emit_warnings(&result.warnings);

    if let Some(project) = opts.get_str("project") {
        let resolved = std::path::Path::new(project).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(project));
        let dir_str = resolved.display().to_string();
        let saved = with_project(cli, &Opts { positional: vec![], flags: {
            let mut f = Obj::new();
            f.insert("project".into(), Json::Str(dir_str.clone()));
            f
        } }, |dir| {
            // reject duplicates inside the lock
            let files = list_particle_files(dir);
            for (file, _rel) in files {
                if let Ok(text2) = read_text_file(&file, util::MAX_FILE_BYTES) {
                    if let Ok(existing) = parse_effect_document(&text2, &file.display().to_string()) {
                        if get_identifier(&existing).as_deref() == Some(identifier.as_str()) {
                            return Err(cli.fail("DUPLICATE_IDENTIFIER", &format!("effect {} already exists in project; remove it first", identifier), Json::Null, 2));
                        }
                    }
                }
            }
            save_effect_to_project(dir, &effect).map_err(|e| fail_pack(cli, &e))
        })?;
        if cli.json_mode {
            let mut data = Obj::new();
            data.insert("identifier".into(), Json::Str(saved.0));
            data.insert("file".into(), Json::Str(saved.1));
            cli.emit_envelope(true, Json::Obj(data));
        } else {
            cli.print_human(&format!("Built particle effect {} into project", saved.0));
        }
        return Ok(());
    }
    let output = match opts.get_str("output") {
        Some(o) => o.to_string(),
        None => return Err(cli.fail("USAGE", "provide --project <dir> or --output <file>", Json::Null, 1)),
    };
    if let Err(e) = write_file_atomic(Path::new(&output), &serialize_effect_document(&effect)) {
        return Err(fail_io(cli, &e));
    }
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("identifier".into(), Json::Str(identifier));
        data.insert("file".into(), Json::Str(output));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Wrote particle effect {} to {}", identifier, output));
    }
    Ok(())
}

fn cmd_import_particle(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let file_arg = match opts.positional.first() {
        Some(f) => f.clone(),
        None => return Err(cli.fail("USAGE", "usage: import particle <file.json> [--identifier I]", Json::Null, 1)),
    };
    let text = match read_text_file(Path::new(&file_arg), util::MAX_FILE_BYTES) {
        Ok(t) => t,
        Err(e) => return Err(fail_io(cli, &e)),
    };
    let mut effect = match must_parse_effect(&text, &file_arg, cli) {
        Ok(e) => e,
        Err(code) => return Err(code),
    };
    let identifier = match opts.get_str("identifier") {
        Some(i) => i.to_string(),
        None => match get_identifier(&effect) {
            Some(i) => i,
            None => return Err(cli.fail("MISSING_IDENTIFIER", "particle document has no identifier and --identifier was not provided", Json::Null, 1)),
        },
    };
    set_identifier(&mut effect, &identifier);
    let result = validate_effect(&effect, None);
    if !result.ok {
        return Err(cli.fail("VALIDATION_ERROR", &format!("imported effect {} is invalid", identifier), findings_json(&result.errors), 2));
    }
    cli.emit_warnings(&result.warnings);
    let saved = with_project(cli, opts, |dir| save_effect_to_project(dir, &effect).map_err(|e| fail_pack(cli, &e)))?;
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("identifier".into(), Json::Str(saved.0));
        data.insert("file".into(), Json::Str(saved.1));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Imported particle effect {}", saved.0));
    }
    Ok(())
}

fn set_identifier(effect: &mut Effect, identifier: &str) {
    if let Json::Obj(desc) = &mut effect.description {
        desc.insert("identifier".into(), Json::Str(identifier.to_string()));
    }
    if let Json::Obj(pe) = &mut effect.particle_effect {
        if let Some(Json::Obj(desc)) = pe.obj_get_mut("description") {
            desc.insert("identifier".into(), Json::Str(identifier.to_string()));
        }
    }
}

fn cmd_export_particle(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let identifier = match opts.positional.first() {
        Some(i) => i.clone(),
        None => return Err(cli.fail("USAGE", "usage: export particle <identifier> --output <file>", Json::Null, 1)),
    };
    let output = match opts.get_str("output") {
        Some(o) => o.to_string(),
        None => return Err(cli.fail("MISSING_FIELD", "--output <file> is required", Json::Null, 1)),
    };
    let dir = opts.get_str("project").unwrap_or(".").to_string();
    let resolved = std::path::Path::new(&dir).canonicalize().unwrap_or_else(|_| std::path::PathBuf::from(&dir));
    let dir_str = resolved.display().to_string();
    let effect = match load_effect_from_project(&dir_str, &identifier) {
        Ok(e) => e,
        Err(e) => return Err(fail_pack(cli, &e)),
    };
    if let Err(e) = write_file_atomic(Path::new(&output), &serialize_effect_document(&effect)) {
        return Err(fail_io(cli, &e));
    }
    if cli.json_mode {
        let mut data = Obj::new();
        data.insert("identifier".into(), Json::Str(identifier));
        data.insert("file".into(), Json::Str(output));
        cli.emit_envelope(true, Json::Obj(data));
    } else {
        cli.print_human(&format!("Exported particle effect {} to {}", identifier, output));
    }
    Ok(())
}

fn cmd_capabilities(cli: &Cli) {
    let data = docs::capabilities();
    if cli.json_mode {
        cli.emit_envelope(true, data);
    } else {
        cli.print_human(&format!("bedrock-particles {}", VERSION));
        cli.print_human(&format!("  format versions:    {}", SUPPORTED_FORMAT_VERSIONS.join(", ")));
        let count = data.obj_get("components").and_then(|c| c.as_arr()).map(|a| a.len()).unwrap_or(0);
        cli.print_human(&format!("  components:         {} registered", count));
        let materials = data.obj_get("materials").and_then(|m| m.as_arr()).map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        cli.print_human(&format!("  materials:          {}", materials));
        cli.print_human("  commands:           11 command groups");
        cli.print_human("  use --json for the full machine-readable capabilities document");
    }
}

fn cmd_schema(cli: &Cli, opts: &Opts) -> Result<(), ExitCode> {
    let topic = match opts.positional.first() {
        Some(t) => t.clone(),
        None => return Err(cli.fail("USAGE", "usage: schema <components|blueprint|envelope|cli>", Json::Null, 1)),
    };
    match topic.as_str() {
        "components" => cli.emit_envelope(true, docs::component_schema()),
        "blueprint" => cli.emit_envelope(true, docs::blueprint_schema()),
        "envelope" => cli.emit_envelope(true, docs::envelope_schema()),
        "cli" => {
            let mut data = Obj::new();
            let mut flags = Obj::new();
            flags.insert("--json".into(), Json::Str("machine-readable envelope on stdout".into()));
            flags.insert("--project".into(), Json::Str("project directory (default .)".into()));
            flags.insert("--output".into(), Json::Str("output path for export/build".into()));
            flags.insert("--set".into(), Json::Str("JSON value for component ops".into()));
            data.insert("commands".into(), Json::Arr(vec![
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
            data.insert("flags".into(), Json::Obj(flags));
            let mut exit_codes = Obj::new();
            exit_codes.insert("0".into(), Json::Str("success".into()));
            exit_codes.insert("1".into(), Json::Str("usage/IO/internal error".into()));
            exit_codes.insert("2".into(), Json::Str("validation error".into()));
            data.insert("exit_codes".into(), Json::Obj(exit_codes));
            cli.emit_envelope(true, Json::Obj(data));
        }
        other => return Err(cli.fail("USAGE", &format!("unknown schema topic {:?}; expected components|blueprint|envelope|cli", other), Json::Null, 1)),
    }
    Ok(())
}

// --- dispatch ------------------------------------------------------------

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        eprintln!("{}", USAGE);
        return ExitCode::from(1);
    }
    if argv[0] == "--version" || argv[0] == "-v" {
        println!("bedrock-particles {}", VERSION);
        return ExitCode::SUCCESS;
    }
    if argv[0] == "--help" || argv[0] == "-h" {
        println!("{}", USAGE);
        return ExitCode::SUCCESS;
    }
    let opts = parse_args(&argv);
    let cli = cli_from_opts(&opts);

    let routes: [(&[&str], fn(&Cli, &Opts) -> Result<(), ExitCode>); 18] = [
        (&["pack", "init"], cmd_pack_init),
        (&["pack", "show"], cmd_pack_show),
        (&["pack", "validate"], cmd_pack_validate),
        (&["pack", "export"], cmd_pack_export),
        (&["particle", "new"], cmd_particle_new),
        (&["particle", "show"], cmd_particle_show),
        (&["particle", "remove"], cmd_particle_remove),
        (&["particle", "set-render"], cmd_particle_set_render),
        (&["particle", "validate"], cmd_particle_validate),
        (&["component"], cmd_component),
        (&["emitter"], cmd_emitter),
        (&["appearance"], cmd_appearance),
        (&["molang", "validate"], cmd_molang_validate),
        (&["build"], cmd_build),
        (&["import", "particle"], cmd_import_particle),
        (&["export", "particle"], cmd_export_particle),
        (&["capabilities"], |c, _| { cmd_capabilities(c); Ok(()) }),
        (&["schema"], cmd_schema),
    ];

    for (prefix, handler) in routes {
        let matched = prefix.iter().enumerate().all(|(i, p)| opts.positional.get(i).map(|a| a.as_str()) == Some(*p));
        if matched {
            let user_opts = Opts { positional: opts.positional[prefix.len()..].to_vec(), flags: opts.flags.clone() };
            match handler(&cli, &user_opts) {
                Ok(()) => return ExitCode::SUCCESS,
                Err(code) => return code,
            }
        }
    }

    cli.fail("USAGE", &format!("unknown command {:?}\n\n{}", opts.positional.first().map(|s| s.as_str()).unwrap_or(""), USAGE), Json::Null, 1)
}
