use crate::store::is_inside_victory_repo;
use serde::Serialize;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_core::PCWSTR;

const DRIVE_REMOVABLE_TYPE: u32 = 2;
const DRIVE_FIXED_TYPE: u32 = 3;
const DRIVE_REMOTE_TYPE: u32 = 4;
const TWO_GB: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Default)]
pub struct DiskVolumeInfo {
    pub root_path: String,
    pub label: String,
    pub free_mb: u64,
    pub total_mb: u64,
    pub drive_kind: String,
    pub is_removable: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GameIntegrityReport {
    pub ok: bool,
    pub dump_size_gb: f64,
    pub file_count_sampled: usize,
    pub has_game_exe: bool,
    pub game_exe_size_mb: u64,
    pub has_shader_pack: bool,
    pub has_level_or_data_pack: bool,
    pub path_ascii: bool,
    pub inside_repo: bool,
    pub on_removable_drive: bool,
    pub drive_free_gb: f64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StorageMigrationResult {
    pub files_copied: usize,
    pub bytes_copied: u64,
    pub dest_path: String,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn volume_free_and_total(path: &Path) -> (u64, u64) {
    let wide = to_wide_null(&path.to_string_lossy());
    let mut free_avail = 0u64;
    let mut total_bytes = 0u64;
    let mut total_free = 0u64;
    // SAFETY: Win32 query on directory/root path.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free_avail),
            Some(&mut total_bytes),
            Some(&mut total_free),
        )
        .is_ok()
    };
    if ok {
        (free_avail, total_bytes)
    } else {
        (0, 0)
    }
}

pub fn list_disk_volumes() -> Vec<DiskVolumeInfo> {
    let mut out = Vec::new();
    // SAFETY: standard Win32 drive bitmask query.
    let mask = unsafe { GetLogicalDrives() };
    for idx in 0..26u32 {
        if (mask & (1 << idx)) == 0 {
            continue;
        }
        let letter = (b'A' + idx as u8) as char;
        let root = format!("{letter}:\\");
        let root_w = to_wide_null(&root);
        let dtype = unsafe { GetDriveTypeW(PCWSTR(root_w.as_ptr())) };
        if !matches!(dtype, DRIVE_FIXED_TYPE | DRIVE_REMOVABLE_TYPE | DRIVE_REMOTE_TYPE) {
            continue;
        }
        let (free_b, total_b) = volume_free_and_total(Path::new(&root));
        if total_b == 0 {
            continue;
        }
        let mut vol_name = [0u16; 128];
        let label = unsafe {
            if GetVolumeInformationW(
                PCWSTR(root_w.as_ptr()),
                Some(&mut vol_name),
                None,
                None,
                None,
                None,
            )
            .is_ok()
            {
                let end = vol_name.iter().position(|&c| c == 0).unwrap_or(vol_name.len());
                String::from_utf16_lossy(&vol_name[..end]).trim().to_owned()
            } else {
                String::new()
            }
        };
        let (drive_kind, is_removable) = match dtype {
            DRIVE_REMOVABLE_TYPE => ("Extraíble / USB".into(), true),
            DRIVE_REMOTE_TYPE => ("Unidad de red".into(), true),
            _ => ("Disco local".into(), false),
        };
        out.push(DiskVolumeInfo {
            root_path: root,
            label,
            free_mb: free_b / (1024 * 1024),
            total_mb: total_b / (1024 * 1024),
            drive_kind,
            is_removable,
        });
    }
    out
}

pub fn check_game_integrity(game_dir: &str, game_exe: Option<&str>) -> GameIntegrityReport {
    let dir = Path::new(game_dir.trim());
    let mut warnings = Vec::new();
    if !dir.is_dir() {
        return GameIntegrityReport {
            ok: false,
            warnings: vec![format!("No existe la carpeta del juego: {}", dir.display())],
            ..Default::default()
        };
    }

    let path_ascii = game_dir.is_ascii()
        && game_exe.map_or(true, str::is_ascii);
    if !path_ascii {
        warnings.push("La ruta contiene acentos o caracteres no ASCII; muévela a una carpeta simple (ej. D:\\Juegos\\GTAVI) para evitar fallos del cargador.".into());
    }

    let inside_repo = is_inside_victory_repo(dir);
    if inside_repo {
        warnings.push("La carpeta del juego está dentro de un repositorio Xen/Victory (.xen-root / .victory-root).".into());
    }

    let (free_b, _) = volume_free_and_total(dir);
    let drive_free_gb = (free_b as f64) / (1024.0 * 1024.0 * 1024.0);
    if free_b > 0 && drive_free_gb < 4.0 {
        warnings.push(format!("Queda muy poco espacio libre en el disco del juego ({drive_free_gb:.1} GB)."));
    }

    let root_drive = dir
        .components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .map(|s| format!("{}\\ ", s.trim_end_matches('\\')))
        .unwrap_or_default();
    let root_trimmed = root_drive.trim().to_owned();
    let on_removable_drive = if !root_trimmed.is_empty() {
        let w = to_wide_null(&root_trimmed);
        unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) == DRIVE_REMOVABLE_TYPE }
    } else {
        false
    };
    if on_removable_drive {
        warnings.push("El juego está en una unidad USB/extraíble: el streaming de texturas irá lento.".into());
    }

    let exe_candidate = game_exe
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let master = dir.join("game_scarlett_master.exe");
            master.is_file().then_some(master)
        });
    let game_exe_size_mb = exe_candidate
        .as_deref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len() / (1024 * 1024))
        .unwrap_or(0);
    let has_game_exe = exe_candidate
        .as_deref()
        .and_then(|p| fs::metadata(p).ok())
        .is_some_and(|m| m.len() >= 1_048_576);
    if !has_game_exe {
        warnings.push("No se encontró un ejecutable válido (>= 1 MB) para el título.".into());
    }

    let mut total_bytes: u64 = 0;
    let mut sampled = 0usize;
    let mut has_shader_pack = false;
    let mut has_level_or_data_pack = false;

    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if sampled > 4000 {
            break;
        }
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let p = entry.path();
            if ft.is_dir() {
                stack.push(p);
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            sampled += 1;
            let len = entry.metadata().map_or(0, |m| m.len());
            total_bytes = total_bytes.saturating_add(len);
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if name.contains("shader") && (name.ends_with(".rpf") || name.ends_with(".bin") || name.ends_with(".pak")) {
                has_shader_pack = true;
            }
            if name.contains("level") || name.ends_with(".ttpf") || name.ends_with(".rpf") || name.ends_with(".xvd") {
                has_level_or_data_pack = true;
            }
        }
    }

    let dump_size_gb = (total_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    if !has_shader_pack {
        warnings.push("No se detectó paquete de shaders (`shaders.rpf` / `*.rpf`) en el volcado.".into());
    }
    if dump_size_gb < 15.0 {
        warnings.push(format!(
            "El tamaño medido ({dump_size_gb:.1} GB) parece incompleto para un volcado completo de consola."
        ));
    }

    let ok = has_game_exe && has_shader_pack && has_level_or_data_pack && !inside_repo;
    GameIntegrityReport {
        ok,
        dump_size_gb,
        file_count_sampled: sampled,
        has_game_exe,
        game_exe_size_mb,
        has_shader_pack,
        has_level_or_data_pack,
        path_ascii,
        inside_repo,
        on_removable_drive,
        drive_free_gb,
        warnings,
    }
}

pub fn measure_dir_stats(root: &Path) -> Result<(usize, u64), String> {
    if !root.exists() {
        return Ok((0, 0));
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let entries = fs::read_dir(&cur).map_err(|e| format!("Error leyendo {}: {e}", cur.display()))?;
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            let p = entry.path();
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                files += 1;
                bytes = bytes.saturating_add(entry.metadata().map_or(0, |m| m.len()));
            }
        }
    }
    Ok((files, bytes))
}

fn copy_tree_verified(src: &Path, dst: &Path) -> Result<(usize, u64), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Error creando {}: {e}", dst.display()))?;
    let mut count = 0usize;
    let mut bytes = 0u64;
    let entries = fs::read_dir(src).map_err(|e| format!("Error leyendo {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        let s = entry.path();
        let t = dst.join(entry.file_name());
        if ft.is_dir() {
            let (c, b) = copy_tree_verified(&s, &t)?;
            count += c;
            bytes = bytes.saturating_add(b);
        } else if ft.is_file() {
            let expected_len = entry.metadata().map_or(0, |m| m.len());
            let written = fs::copy(&s, &t).map_err(|e| format!("Error copiando {}: {e}", s.display()))?;
            if written != expected_len {
                return Err(format!(
                    "Copia incompleta en {} ({written} vs {expected_len} bytes)",
                    t.display()
                ));
            }
            count += 1;
            bytes = bytes.saturating_add(written);
        }
    }
    Ok((count, bytes))
}

/// Safely migrates a directory (such as sandboxes or runtime folders) to `dest` after verifying
/// no repo markers and `src_bytes + 2 GB` free space on destination.
pub fn migrate_directory_safe(
    src: &Path,
    dest: &Path,
    remove_source: bool,
) -> Result<StorageMigrationResult, String> {
    if is_inside_victory_repo(dest) {
        return Err("La carpeta de destino no puede estar dentro de un repositorio Xen/Victory (.xen-root).".into());
    }
    if src == dest {
        return Err("El origen y destino son la misma carpeta.".into());
    }
    let src_canon = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    if dest.exists() {
        let dest_canon = fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
        if dest_canon == src_canon {
            return Err("El destino coincide con la carpeta actual.".into());
        }
        if dest_canon.starts_with(&src_canon) {
            return Err("El destino no puede estar dentro de la propia carpeta origen.".into());
        }
    } else if dest.starts_with(src) {
        return Err("El destino no puede estar dentro de la propia carpeta origen.".into());
    }

    let (src_files, src_bytes) = measure_dir_stats(src)?;
    let probe_target = if dest.exists() {
        dest.to_path_buf()
    } else {
        dest.ancestors()
            .find(|a| a.exists())
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("Unidad de destino inaccesible: {}", dest.display()))?
    };
    let (free_b, total_b) = volume_free_and_total(&probe_target);
    if total_b > 0 && free_b < src_bytes.saturating_add(TWO_GB) {
        let need_gb = (src_bytes + TWO_GB) as f64 / (1024.0 * 1024.0 * 1024.0);
        let have_gb = free_b as f64 / (1024.0 * 1024.0 * 1024.0);
        return Err(format!(
            "Espacio insuficiente en destino (necesitas {need_gb:.1} GB con margen de 2 GB, libres {have_gb:.1} GB)."
        ));
    }

    if !src.exists() {
        fs::create_dir_all(dest).map_err(|e| format!("Error creando {}: {e}", dest.display()))?;
        return Ok(StorageMigrationResult {
            files_copied: 0,
            bytes_copied: 0,
            dest_path: dest.to_string_lossy().into_owned(),
        });
    }

    let (copied_files, copied_bytes) = copy_tree_verified(src, dest)?;
    if copied_files != src_files || copied_bytes != src_bytes {
        return Err(format!(
            "Verificación fallida tras la copia ({copied_files}/{src_files} archivos, {copied_bytes}/{src_bytes} bytes). No se borró el origen."
        ));
    }
    if remove_source {
        fs::remove_dir_all(src).map_err(|e| {
            format!(
                "Copia completada y verificada en {}, pero no se pudo limpiar {}: {e}",
                dest.display(),
                src.display()
            )
        })?;
    }

    Ok(StorageMigrationResult {
        files_copied: copied_files,
        bytes_copied: copied_bytes,
        dest_path: dest.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_directory_and_verifies_exact_bytes_and_file_count() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src_sb");
        let dst = dir.path().join("dst_sb");
        fs::create_dir_all(src.join("cache").join("pipelines")).unwrap();
        fs::write(src.join("cache").join("pipelines").join("known.bin"), vec![7u8; 4096]).unwrap();
        fs::write(src.join("root.txt"), b"hello-xen").unwrap();

        let res = migrate_directory_safe(&src, &dst, true).unwrap();
        assert_eq!(res.files_copied, 2);
        assert_eq!(res.bytes_copied, 4105);
        assert!(!src.exists());
        assert_eq!(fs::read(dst.join("root.txt")).unwrap(), b"hello-xen");
    }

    #[test]
    fn integrity_checker_validates_mock_game_dump() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("game_scarlett_master.exe");
        fs::write(&exe, vec![0x4Du8; 2 * 1024 * 1024]).unwrap();
        fs::write(dir.path().join("shaders.rpf"), b"rpf-hdr").unwrap();
        fs::write(dir.path().join("levels.rpf"), b"lvl-hdr").unwrap();

        let report = check_game_integrity(
            &dir.path().to_string_lossy(),
            Some(&exe.to_string_lossy()),
        );
        assert!(report.ok);
        assert!(report.has_game_exe);
        assert!(report.has_shader_pack);
    }
}
