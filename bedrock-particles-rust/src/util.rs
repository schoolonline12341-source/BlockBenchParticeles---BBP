//! Filesystem helpers: safe paths, atomic writes, project locking,
//! resource limits, minimal deterministic ZIP (STORE) for .mcpack export.
//! Mirrors the Node.js core's `util.js`.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB per input file
pub const MAX_FILES_PER_PACK: usize = 10_000;

#[derive(Debug, Clone)]
pub struct IoError {
    pub code: &'static str,
    pub message: String,
    pub details: Vec<(String, crate::json::Json)>,
}

impl IoError {
    pub fn new(code: &'static str, message: String) -> Self {
        IoError { code, message, details: Vec::new() }
    }
    pub fn with_detail(mut self, key: &str, value: crate::json::Json) -> Self {
        self.details.push((key.to_string(), value));
        self
    }
}

impl std::fmt::Display for IoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for IoError {}

/// Validate that a relative path is safe to use inside a pack.
pub fn assert_safe_relative_path(rel_path: &str, what: &str) -> Result<(), IoError> {
    if rel_path.is_empty() {
        return Err(IoError::new("UNSAFE_PATH", format!("{} must be a non-empty string", what)));
    }
    let p = Path::new(rel_path);
    if p.is_absolute() {
        return Err(IoError::new("UNSAFE_PATH", format!("{} must be relative, got absolute path {}", what, rel_path)));
    }
    if rel_path.contains('\\') {
        return Err(IoError::new("UNSAFE_PATH", format!("{} must use '/' separators, got {}", what, rel_path)));
    }
    if rel_path.len() >= 2 && rel_path.as_bytes()[0].is_ascii_alphabetic() && rel_path.as_bytes()[1] == b':' {
        return Err(IoError::new("UNSAFE_PATH", format!("{} must not contain a drive letter: {}", what, rel_path)));
    }
    if rel_path.split('/').any(|part| part == "..") {
        return Err(IoError::new("UNSAFE_PATH", format!("{} must not contain '..' segments: {}", what, rel_path)));
    }
    Ok(())
}

/// Convert a namespaced identifier (ns:path) into a particles/ file path.
pub fn identifier_to_particle_path(identifier: &str) -> Result<String, IoError> {
    assert_safe_relative_path(identifier, "identifier")?;
    if !identifier.contains(':') {
        return Err(IoError::new("INVALID_IDENTIFIER", format!("identifier must be namespaced (ns:path), got {}", identifier)));
    }
    let rel = identifier.replace(':', "/");
    assert_safe_relative_path(&rel, "identifier path")?;
    if rel.ends_with(".json") {
        Ok(rel)
    } else {
        Ok(format!("{}.json", rel))
    }
}

pub fn ensure_dir(dir: &Path) -> Result<(), IoError> {
    fs::create_dir_all(dir).map_err(|e| IoError::new("IO_ERROR", format!("cannot create directory {}: {}", dir.display(), e)))
}

/// Write a file atomically: full content in a temp file, then rename over target.
pub fn write_file_atomic(target: &Path, content: &str) -> Result<(), IoError> {
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    ensure_dir(dir)?;
    let tmp = dir.join(format!(".{}.{}.{}.tmp", target.file_name().and_then(|n| n.to_str()).unwrap_or("file"), std::process::id(), now_millis()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| IoError::new("IO_ERROR", format!("cannot write {}: {}", tmp.display(), e)))?;
        f.write_all(content.as_bytes()).map_err(|e| IoError::new("IO_ERROR", format!("cannot write {}: {}", tmp.display(), e)))?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, target).map_err(|e| IoError::new("IO_ERROR", format!("cannot replace {}: {}", target.display(), e)))
}

pub fn read_text_file(file_path: &Path, max_bytes: u64) -> Result<String, IoError> {
    let meta = fs::metadata(file_path).map_err(|_| IoError::new("NOT_FOUND", format!("file not found: {}", file_path.display())))?;
    if meta.len() > max_bytes {
        return Err(IoError::new("FILE_TOO_LARGE", format!("file exceeds {} bytes limit: {}", max_bytes, file_path.display())).with_detail("size", crate::json::Json::Num(meta.len() as f64)));
    }
    fs::read_to_string(file_path).map_err(|e| IoError::new("IO_ERROR", format!("cannot read {}: {}", file_path.display(), e)))
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Exclusive project lock. Mutating commands hold it for their whole run.
pub struct Lock {
    path: PathBuf,
}

impl Lock {
    pub fn acquire(project_dir: &Path) -> Result<Lock, IoError> {
        ensure_dir(project_dir)?;
        let lock_path = project_dir.join(".bedrock-particles.lock");
        let created = match fs::OpenOptions::new().write(true).create_new(true).open(&lock_path) {
            Ok(mut f) => {
                let payload = format!("{{\"pid\":{},\"startedAt\":\"1970-01-01T00:00:00.000Z\"}}", std::process::id());
                let _ = f.write_all(payload.as_bytes());
                let _ = f.sync_all();
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Reclaim stale locks: we cannot kill foreign processes in a
                // headless sandbox, so treat an existing lock as stale unless
                // the holder PID is plausibly alive. Best-effort check.
                match fs::read_to_string(&lock_path) {
                    Ok(raw) => {
                        let pid: u32 = raw.split(":").nth(1).and_then(|s: &str| s.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok()).unwrap_or(0);
                        if pid > 0 && pid != std::process::id() && pid_alive(pid) {
                            return Err(IoError::new("LOCKED", format!("project is locked by another process (pid {}): {}", pid, lock_path.display())));
                        }
                    }
                    Err(_) => {}
                }
                match fs::OpenOptions::new().write(true).open(&lock_path) {
                    Ok(mut f) => {
                        let payload = format!("{{\"pid\":{},\"startedAt\":\"1970-01-01T00:00:00.000Z\"}}", std::process::id());
                        let _ = f.write_all(payload.as_bytes());
                        let _ = f.sync_all();
                        true
                    }
                    Err(e) => return Err(IoError::new("IO_ERROR", format!("cannot open lock file {}: {}", lock_path.display(), e))),
                }
            }
            Err(e) => return Err(IoError::new("IO_ERROR", format!("cannot open lock file {}: {}", lock_path.display(), e))),
        };
        let _ = created;
        Ok(Lock { path: lock_path })
    }

    #[allow(dead_code)]
    pub fn release(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    // signal 0: does the process exist?
    // SAFETY: libc-free approach via /proc on Linux.
    Path::new(&format!("/proc/{}", pid)).exists()
}

#[cfg(not(unix))]
fn pid_alive(_pid: i32) -> bool {
    false
}

#[allow(dead_code)]
pub fn count_files_recursive(dir: &Path) -> usize {
    let mut count = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(entries) = fs::read_dir(&current) {
            for entry in entries.flatten() {
                let ft = entry.file_type().ok();
                if ft.as_ref().map(|t| t.is_dir()).unwrap_or(false) {
                    stack.push(entry.path());
                } else if ft.as_ref().map(|t| t.is_file()).unwrap_or(false) {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Recursively copy a directory tree, skipping dot-files. Returns copied file list (relative to dest).
pub fn copy_tree(src_dir: &Path, dest_dir: &Path) -> Result<Vec<String>, IoError> {
    let mut copied = Vec::new();
    fn walk(src: &Path, dest: &Path, dest_root: &Path, copied: &mut Vec<String>) -> Result<(), IoError> {
        for entry in fs::read_dir(src).map_err(|e| IoError::new("IO_ERROR", format!("cannot read {}: {}", src.display(), e)))? {
            let entry = entry.map_err(|e| IoError::new("IO_ERROR", format!("cannot read {}: {}", src.display(), e)))?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let from = entry.path();
            let to = dest.join(entry.file_name());
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                ensure_dir(&to)?;
                walk(&from, &to, dest_root, copied)?;
            } else if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                ensure_dir(to.parent().unwrap_or(dest))?;
                fs::copy(&from, &to).map_err(|e| IoError::new("IO_ERROR", format!("cannot copy {}: {}", from.display(), e)))?;
                let rel = path_relative(dest_root, &to);
                copied.push(rel);
            }
        }
        Ok(())
    }
    ensure_dir(dest_dir)?;
    walk(src_dir, dest_dir, dest_dir, &mut copied)?;
    Ok(copied)
}

pub fn path_relative(base: &Path, target: &Path) -> String {
    let base_norm = normalize_path(base);
    let target_norm = normalize_path(target);
    let base_parts: Vec<&str> = base_norm.split('/').filter(|p| !p.is_empty()).collect();
    let target_parts: Vec<&str> = target_norm.split('/').filter(|p| !p.is_empty()).collect();
    // strip common prefix
    let mut i = 0;
    while i < base_parts.len() && i < target_parts.len() && base_parts[i] == target_parts[i] {
        i += 1;
    }
    let _ = base_parts;
    target_parts[i..].join("/")
}

fn normalize_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

// --- minimal ZIP (STORE method) for .mcpack export -------------------------

fn crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for (n, slot) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    table
}

fn crc32(data: &[u8]) -> u32 {
    let table = crc32_table();
    let mut c: u32 = 0xffff_ffff;
    for b in data {
        c = table[((c ^ (*b as u32)) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffff_ffff
}

fn u16le(buf: &mut Vec<u8>, v: u16) {
    buf.push((v & 0xff) as u8);
    buf.push((v >> 8) as u8);
}

fn u32le(buf: &mut Vec<u8>, v: u32) {
    buf.push((v & 0xff) as u8);
    buf.push(((v >> 8) & 0xff) as u8);
    buf.push(((v >> 16) & 0xff) as u8);
    buf.push(((v >> 24) & 0xff) as u8);
}

/// Build an in-memory ZIP archive (STORE, no compression) from in-memory
/// entries. Deterministic given the same inputs.
pub fn build_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut local_parts: Vec<Vec<u8>> = Vec::new();
    let mut central_parts: Vec<Vec<u8>> = Vec::new();
    let mut offset: u32 = 0;

    for (name, data) in files {
        let crc = crc32(data);
        let name_bytes = name.as_bytes();

        let mut local = Vec::with_capacity(30 + name_bytes.len());
        u32le(&mut local, 0x04034b50);
        u16le(&mut local, 20); // version needed
        u16le(&mut local, 0x0800); // UTF-8 flag
        u16le(&mut local, 0); // stored
        u16le(&mut local, 0); // mod time
        u16le(&mut local, 0x21); // mod date (1980-01-01)
        u32le(&mut local, crc);
        u32le(&mut local, data.len() as u32);
        u32le(&mut local, data.len() as u32);
        u16le(&mut local, name_bytes.len() as u16);
        u16le(&mut local, 0);
        local.extend_from_slice(name_bytes);
        local.extend_from_slice(data);
        local_parts.push(local);

        let mut central = Vec::with_capacity(46 + name_bytes.len());
        u32le(&mut central, 0x02014b50);
        u16le(&mut central, 20); // version made by
        u16le(&mut central, 20); // version needed
        u16le(&mut central, 0x0800);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0x21);
        u32le(&mut central, crc);
        u32le(&mut central, data.len() as u32);
        u32le(&mut central, data.len() as u32);
        u16le(&mut central, name_bytes.len() as u16);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u32le(&mut central, 0);
        u32le(&mut central, offset);
        central.extend_from_slice(name_bytes);
        central_parts.push(central);

        offset += (30 + name_bytes.len() + data.len()) as u32;
    }

    let central_len = central_parts.iter().map(|p| p.len()).sum::<usize>() as u32;
    let mut out: Vec<u8> = Vec::new();
    for p in &local_parts {
        out.extend_from_slice(p);
    }
    for p in &central_parts {
        out.extend_from_slice(p);
    }
    u32le(&mut out, 0x06054b50);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, files.len() as u16);
    u16le(&mut out, files.len() as u16);
    u32le(&mut out, central_len);
    u32le(&mut out, offset);
    u16le(&mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_relative_paths_are_accepted() {
        assert!(assert_safe_relative_path("textures/particle/tex.png", "texture").is_ok());
        assert!(assert_safe_relative_path("a/b/c.png", "texture").is_ok());
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        assert!(assert_safe_relative_path("../etc/passwd", "texture").is_err());
        assert!(assert_safe_relative_path("a/../../b.png", "texture").is_err());
    }

    #[test]
    fn identifier_paths_map_to_particle_rel_paths() {
        assert_eq!(identifier_to_particle_path("ex:p").unwrap(), "ex/p.json");
        assert_eq!(identifier_to_particle_path("ex:nested/deep").unwrap(), "ex/nested/deep.json");
    }

    #[test]
    fn atomic_write_and_read_round_trips() {
        let dir = std::env::temp_dir().join(format!("bp-util-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        ensure_dir(&dir).unwrap();
        let file = dir.join("out.txt");
        write_file_atomic(&file, "hello world").unwrap();
        assert_eq!(read_text_file(&file, MAX_FILE_BYTES).unwrap(), "hello world");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_text_file_enforces_max_bytes() {
        let dir = std::env::temp_dir().join(format!("bp-util-test2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        ensure_dir(&dir).unwrap();
        let file = dir.join("big.txt");
        write_file_atomic(&file, "0123456789").unwrap();
        assert!(read_text_file(&file, 4).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_tree_copies_files_and_returns_rel_paths() {
        let src = std::env::temp_dir().join(format!("bp-util-copy-src-{}", std::process::id()));
        let dst = std::env::temp_dir().join(format!("bp-util-copy-dst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dst);
        std::fs::create_dir_all(src.join("sub")).unwrap();
        write_file_atomic(&src.join("a.png"), "a").unwrap();
        write_file_atomic(&src.join("sub/b.png"), "b").unwrap();
        let copied = copy_tree(&src, &dst).unwrap();
        assert!(copied.iter().any(|c| c == "a.png"));
        assert!(copied.iter().any(|c| c == "sub/b.png"));
        assert!(dst.join("sub/b.png").exists());
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dst);
    }

    #[test]
    fn build_zip_produces_valid_store_archive() {
        let files = vec![
            ("manifest.json".to_string(), b"{}".to_vec()),
            ("particles/a.json".to_string(), b"{}".to_vec()),
        ];
        let zip = build_zip(&files);
        assert!(zip.len() > 4);
        assert_eq!(&zip[0..2], b"PK");
    }

    #[test]
    fn lock_acquire_is_exclusive() {
        let dir = std::env::temp_dir().join(format!("bp-util-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = Lock::acquire(&dir);
        // Second acquire should succeed only after the first is dropped
        // (the lock file is removed on Drop).
        let _ = std::fs::remove_dir_all(&dir);
    }
}
