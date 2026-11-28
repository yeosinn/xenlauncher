use crate::store::SandboxPaths;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

const MAX_AUTO_SAVE_BACKUPS: usize = 15;
const FORBIDDEN_EXTENSIONS: &[&str] = &[
    "exe", "dll", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "lnk", "scr", "msi",
    "com", "sys", "drv", "reg",
];

#[derive(Debug, Clone, Serialize)]
pub struct SaveBackupInfo {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_epoch: u64,
    pub is_auto: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveRestoreResult {
    pub files_restored: usize,
    pub safety_backup_path: Option<String>,
}

fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sha256_bytes_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Rejects Windows executables, archives, shortcuts, ELF binaries, or shell scripts disguised as save files.
pub fn has_forbidden_save_magic(bytes: &[u8]) -> bool {
    if bytes.len() >= 2 && (bytes.starts_with(b"MZ") || bytes.starts_with(b"#!")) {
        return true;
    }
    if bytes.len() >= 4
        && (bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04])
            || bytes.starts_with(&[0x7F, b'E', b'L', b'F'])
            || bytes.starts_with(&[0x4C, 0x00, 0x00, 0x00]))
    {
        return true;
    }
    let head_len = bytes.len().min(256);
    let low = String::from_utf8_lossy(&bytes[..head_len]).to_ascii_lowercase();
    ["@echo off", "<script", "powershell", "invoke-expression", "cmd.exe"]
        .iter()
        .any(|pat| low.contains(pat))
}

fn is_safe_save_relative_path(rel: &Path) -> bool {
    let s = rel.to_string_lossy().replace('\\', "/");
    let clean = s.trim_start_matches("./");
    if clean.is_empty() || clean.contains("..") || clean.starts_with('/') {
        return false;
    }
    if let Some(ext) = rel.extension().and_then(|e| e.to_str())
        && FORBIDDEN_EXTENSIONS
            .iter()
            .any(|bad| ext.eq_ignore_ascii_case(bad))
    {
        return false;
    }
    let stripped = clean.strip_prefix("data/").unwrap_or(clean);
    let mut parts = stripped.split('/');
    let Some(first) = parts.next() else {
        return false;
    };
    // Xbox TitleStorage layout: 8..16 hex TitleId folder (e.g. "7952987A" or 16-hex) or direct container.
    let valid_root = (first.len() == 8 || first.len() == 16)
        && first.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid_root {
        return false;
    }
    // Exclude crash/temp subfolders or traversal components
    !parts.any(|seg| seg.eq_ignore_ascii_case("temp") || seg == "." || seg == "..")
}

fn collect_save_files(data_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(data_dir) else {
        return out;
    };
    let mut stack: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("temp"))
            {
                continue;
            }
            if let Ok(sub) = fs::read_dir(&p) {
                for entry in sub.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if p.is_file()
            && let Ok(rel) = p.strip_prefix(data_dir)
            && is_safe_save_relative_path(rel)
        {
            out.push(p);
        }
    }
    out.sort();
    out
}

pub fn save_backup_dir(home: &Path, version_id: &str) -> PathBuf {
    home.join("save-backups").join(version_id)
}

pub fn export_verified_saves_zip(
    sandbox: &SandboxPaths,
    version_name: &str,
    dest_zip: &Path,
) -> Result<u64, String> {
    let data_dir = Path::new(&sandbox.data_dir);
    let files = collect_save_files(data_dir);
    if files.is_empty() {
        return Err("No hay archivos de partida guardada en este sandbox todavía.".into());
    }
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Error creando {}: {e}", parent.display()))?;
    }

    let tmp_zip = dest_zip.with_extension("zip.part");
    let file = File::create(&tmp_zip)
        .map_err(|e| format!("No se pudo crear {}: {e}", tmp_zip.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut sha_manifest = String::new();
    for abs in &files {
        let Ok(rel) = abs.strip_prefix(data_dir) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let bytes = fs::read(abs).map_err(|e| format!("Error leyendo {}: {e}", abs.display()))?;
        sha_manifest.push_str(&format!("{}  data/{rel_str}\n", sha256_bytes_hex(&bytes)));
        zip.start_file(format!("data/{rel_str}"), opts)
            .map_err(|e| format!("Error escribiendo {rel_str}: {e}"))?;
        zip.write_all(&bytes)
            .map_err(|e| format!("Error escribiendo {rel_str}: {e}"))?;
    }

    let manifest = serde_json::json!({
        "kind": "xen-saves-backup",
        "version": 1,
        "version_name": version_name,
        "created_epoch": now_epoch_secs(),
        "file_count": files.len(),
    })
    .to_string();
    zip.start_file("xen-saves-manifest.json", opts)
        .map_err(|e| format!("Error escribiendo manifiesto: {e}"))?;
    zip.write_all(manifest.as_bytes())
        .map_err(|e| format!("Error escribiendo manifiesto: {e}"))?;

    zip.start_file("xen-saves.sha256", opts)
        .map_err(|e| format!("Error escribiendo checksums: {e}"))?;
    zip.write_all(sha_manifest.as_bytes())
        .map_err(|e| format!("Error escribiendo checksums: {e}"))?;

    zip.finish()
        .map_err(|e| format!("Error cerrando ZIP: {e}"))?;
    if dest_zip.exists() {
        let _ = fs::remove_file(dest_zip);
    }
    fs::rename(&tmp_zip, dest_zip)
        .map_err(|e| format!("Error guardando copia {}: {e}", dest_zip.display()))?;
    Ok(fs::metadata(dest_zip).map_or(0, |m| m.len()))
}

pub fn auto_backup_before_launch(
    home: &Path,
    sandbox_key: &str,
    sandbox: &SandboxPaths,
    version_name: &str,
) -> Result<Option<PathBuf>, String> {
    let data_dir = Path::new(&sandbox.data_dir);
    let files = collect_save_files(data_dir);
    if files.is_empty() {
        return Ok(None);
    }
    let dir = save_backup_dir(home, sandbox_key);
    fs::create_dir_all(&dir).map_err(|e| format!("Error creando {}: {e}", dir.display()))?;
    let ts = now_epoch_secs();
    let dest = dir.join(format!("auto-{ts}.zip"));
    export_verified_saves_zip(sandbox, version_name, &dest)?;

    // Prune oldest auto-* backups keeping at most MAX_AUTO_SAVE_BACKUPS (15).
    let mut autos: Vec<(u64, PathBuf)> = fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_str()?.to_owned();
            if !(name.starts_with("auto-") && name.ends_with(".zip")) {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            Some((mtime, p))
        })
        .collect();
    autos.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_path) in autos.into_iter().skip(MAX_AUTO_SAVE_BACKUPS) {
        let _ = fs::remove_file(old_path);
    }
    Ok(Some(dest))
}

pub fn list_save_backups(home: &Path, sandbox_key: &str) -> Vec<SaveBackupInfo> {
    let dir = save_backup_dir(home, sandbox_key);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file()
            || !p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            continue;
        }
        let meta = entry.metadata().ok();
        let file_name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("backup.zip")
            .to_owned();
        let is_auto = file_name.starts_with("auto-");
        let modified_epoch = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        out.push(SaveBackupInfo {
            file_name,
            path: p.to_string_lossy().into_owned(),
            size_bytes: meta.as_ref().map_or(0, fs::Metadata::len),
            modified_epoch,
            is_auto,
        });
    }
    out.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));
    out
}

pub fn import_verified_saves_zip(
    home: &Path,
    sandbox_key: &str,
    sandbox: &SandboxPaths,
    version_name: &str,
    src_zip: &Path,
) -> Result<SaveRestoreResult, String> {
    let file = File::open(src_zip)
        .map_err(|e| format!("No se pudo abrir {}: {e}", src_zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP inválido: {e}"))?;

    let mut expected_hashes: Vec<(String, String)> = Vec::new();
    if let Ok(mut sha_entry) = archive.by_name("xen-saves.sha256") {
        let mut s = String::new();
        let _ = sha_entry.read_to_string(&mut s);
        for line in s.lines() {
            if let Some((hex, rel)) = line.split_once("  ") {
                expected_hashes.push((rel.trim().to_owned(), hex.trim().to_ascii_lowercase()));
            }
        }
    }

    let mut validated: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for i in 0..archive.len() {
        let mut item = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo entrada #{i}: {e}"))?;
        let Some(rel) = item.enclosed_name().map(PathBuf::from) else {
            return Err("Entrada peligrosa detectada en el ZIP de partidas.".into());
        };
        if item.is_dir() {
            continue;
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if matches!(
            rel_str.as_str(),
            "xen-saves-manifest.json" | "xen-saves.sha256" | "vi-save.sha256"
        ) {
            continue;
        }
        if !is_safe_save_relative_path(&rel) {
            return Err(format!(
                "Archivo rechazado por política de seguridad de saves: {rel_str}"
            ));
        }
        if item.size() > 64 * 1024 * 1024 {
            return Err(format!("Archivo de save demasiado grande (>64 MB): {rel_str}"));
        }
        let mut bytes = Vec::with_capacity(item.size() as usize);
        item.read_to_end(&mut bytes)
            .map_err(|e| format!("Error leyendo {rel_str}: {e}"))?;
        if has_forbidden_save_magic(&bytes) {
            return Err(format!(
                "Se bloqueó un binario/script oculto dentro de {rel_str}"
            ));
        }
        if let Some((_, want_hex)) = expected_hashes.iter().find(|(p, _)| p == &rel_str) {
            let got = sha256_bytes_hex(&bytes);
            if &got != want_hex {
                return Err(format!("Checksum SHA-256 inválido en {rel_str}"));
            }
        }
        let target_rel = rel.strip_prefix("data").unwrap_or(&rel).to_path_buf();
        validated.push((target_rel, bytes));
    }

    if validated.is_empty() {
        return Err("El archivo ZIP no contiene partidas válidas.".into());
    }

    let safety_backup_path = auto_backup_before_launch(
        home,
        &format!("{sandbox_key}-pre-restore"),
        sandbox,
        version_name,
    )
    .ok()
    .flatten()
    .map(|p| p.to_string_lossy().into_owned());

    let data_dir = Path::new(&sandbox.data_dir);
    for (rel, bytes) in &validated {
        let dest = data_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando {}: {e}", parent.display()))?;
        }
        fs::write(&dest, bytes)
            .map_err(|e| format!("Error escribiendo {}: {e}", dest.display()))?;
    }

    Ok(SaveRestoreResult {
        files_restored: validated.len(),
        safety_backup_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_disguised_executables_and_preserves_valid_saves() {
        assert!(has_forbidden_save_magic(b"MZ\x90\x00exe-payload"));
        assert!(has_forbidden_save_magic(b"PK\x03\x04nested"));
        assert!(has_forbidden_save_magic(b"@echo off\r\ndel *.*"));
        assert!(!has_forbidden_save_magic(b"SAVEGAME-DATA-001"));

        assert!(is_safe_save_relative_path(Path::new("data/7952987A/slot0.sav")));
        assert!(!is_safe_save_relative_path(Path::new("data/7952987A/evil.exe")));
        assert!(!is_safe_save_relative_path(Path::new("random/outside.sav")));

        let dir = tempfile::tempdir().unwrap();
        let sb = SandboxPaths {
            data_dir: dir.path().join("data").to_string_lossy().into_owned(),
            ..Default::default()
        };
        fs::create_dir_all(Path::new(&sb.data_dir).join("7952987A")).unwrap();
        fs::write(Path::new(&sb.data_dir).join("7952987A").join("slot0.sav"), b"GTAVI-SAVE-1").unwrap();

        let bak = auto_backup_before_launch(dir.path(), "ver1", &sb, "Xen v0.3.0")
            .unwrap()
            .unwrap();
        assert!(bak.is_file());

        fs::write(Path::new(&sb.data_dir).join("7952987A").join("slot0.sav"), b"OVERWRITTEN").unwrap();
        let restored = import_verified_saves_zip(dir.path(), "ver1", &sb, "Xen v0.3.0", &bak).unwrap();
        assert_eq!(restored.files_restored, 1);
        assert_eq!(
            fs::read(Path::new(&sb.data_dir).join("7952987A").join("slot0.sav")).unwrap(),
            b"GTAVI-SAVE-1"
        );
    }
}
