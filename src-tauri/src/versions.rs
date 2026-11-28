use crate::icons::extract_exe_icon_data_url;
use crate::store::{
    CliCapabilities, LauncherConfig, ProfileMode, VersionEntry, VersionSourceKind,
    detect_game_exes, is_inside_victory_repo, now_epoch_secs,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const RUNTIME_EXE_NAMES: &[&str] = &[
    "xen-runtime.exe",
    "victory.exe",
    "victory-3d-rtx-pareto-residency.exe",
];

fn find_diag_exe(root_dir: &Path, release_exe: &Path) -> Option<PathBuf> {
    let diag_dirs = [
        root_dir.join("bin").join("diag"),
        root_dir.join("target").join("diag"),
        root_dir.join("target").join("diag-build").join("release"),
        root_dir.join("diag"),
    ];
    for dir in diag_dirs {
        for exe_name in RUNTIME_EXE_NAMES {
            let candidate = dir.join(exe_name);
            if candidate.is_file() && candidate != release_exe {
                return Some(candidate);
            }
        }
    }
    None
}

/// Locates `release` and optional `diag` Xen / Victory executables inside a folder or directly from an `.exe` path.
pub fn discover_executables(input: &Path) -> Result<(PathBuf, PathBuf, Option<PathBuf>), String> {
    if input.is_file() {
        let name = input
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Nombre de ejecutable invalido".to_owned())?;
        if !name.to_ascii_lowercase().ends_with(".exe") {
            return Err("El archivo seleccionado no es un ejecutable .exe".to_owned());
        }
        let parent = input.parent().unwrap_or(input);
        let root_dir = if parent.file_name().is_some_and(|n| n == "release" || n == "diag") {
            parent
                .parent()
                .and_then(|p| {
                    if p.file_name().is_some_and(|n| n == "bin" || n == "target" || n == "diag-build") {
                        p.parent()
                    } else {
                        Some(p)
                    }
                })
                .unwrap_or(parent)
        } else {
            parent
        };
        let sibling_diag = find_diag_exe(root_dir, input);
        return Ok((root_dir.to_path_buf(), input.to_path_buf(), sibling_diag));
    }

    if !input.is_dir() {
        return Err(format!("No existe la ruta {}", input.display()));
    }

    let search_roots = candidate_roots(input);
    for root in &search_roots {
        let candidate_dirs = [
            root.join("bin").join("release"),
            root.join("target").join("release"),
            root.join("release"),
            root.clone(),
        ];
        for dir in candidate_dirs {
            for exe_name in RUNTIME_EXE_NAMES {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    let diag = find_diag_exe(root, &candidate);
                    return Ok((root.clone(), candidate, diag));
                }
            }
        }
    }

    Err(format!(
        "No se encontro `xen-runtime.exe` ni `victory.exe` en {} (ni en bin\\release\\ o target\\release\\)",
        input.display()
    ))
}

fn candidate_roots(dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![dir.to_path_buf()];
    if let Ok(entries) = fs::read_dir(dir) {
        let subdirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if subdirs.len() == 1 {
            roots.push(subdirs[0].clone());
        }
    }
    roots
}

pub fn file_sha256_short(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Error leyendo {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(hex)
}

/// Parses `--help` outputs of any Victory build without assuming fork-specific flags exist.
pub fn parse_cli_help(
    version_out: &str,
    root_help: &str,
    translate_help: &str,
    run_help: &str,
) -> CliCapabilities {
    let first_line = version_out
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("victory")
        .to_owned();
    let has = |haystack: &str, needle: &str| haystack.contains(needle);
    let has_subcommand = |help: &str, name: &str| {
        help.lines().any(|line| {
            let t = line.trim_start();
            t == name || t.starts_with(&format!("{name} ")) || t.starts_with(&format!("{name}\t"))
        })
    };
    let shaders_sub = has_subcommand(root_help, "shaders");
    let warm_sub = has_subcommand(root_help, "warm");
    let gpu_sub = has_subcommand(root_help, "gpu");
    CliCapabilities {
        version_banner: first_line,
        supports_translate: has(root_help, "translate"),
        supports_warm: has(translate_help, "--warm"),
        supports_precompile: has(translate_help, "--precompile"),
        supports_no_gpu: has(translate_help, "--no-gpu"),
        supports_jobs: has(translate_help, "--jobs") || shaders_sub,
        supports_validate: has(translate_help, "--validate"),
        supports_run_execute: has(run_help, "--execute"),
        supports_console_model: has(run_help, "--console"),
        supports_strict: has(run_help, "--strict"),
        supports_config: has(root_help, "config"),
        supports_translate_paths: Some(
            has(translate_help, "[PATHS]") || has(translate_help, "<PATHS>") || shaders_sub,
        ),
        supports_shaders_cmd: Some(shaders_sub),
        supports_warm_cmd: Some(warm_sub),
        supports_gpu_cmd: Some(gpu_sub),
    }
}

fn run_help_probe(exe: &Path, args: &[&str]) -> String {
    let out = Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            if stdout.trim().is_empty() {
                stderr.into_owned()
            } else {
                stdout.into_owned()
            }
        }
        Err(_) => String::new(),
    }
}

pub fn probe_cli_capabilities(exe: &Path) -> CliCapabilities {
    let ver = run_help_probe(exe, &["--version"]);
    let root = run_help_probe(exe, &["--help"]);
    let translate = if root.contains("translate") {
        run_help_probe(exe, &["translate", "--help"])
    } else {
        String::new()
    };
    let run = if root.contains("run") {
        run_help_probe(exe, &["run", "--help"])
    } else {
        String::new()
    };
    parse_cli_help(&ver, &root, &translate, &run)
}

pub fn sanitize_id(raw: &str, suffix: &str) -> String {
    let slug: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = slug.trim_matches('-');
    let base = if trimmed.is_empty() { "victory" } else { trimmed };
    let short_base: String = base.chars().take(28).collect();
    format!("{}-{}", short_base.trim_end_matches('-'), &suffix[..suffix.len().min(8)])
}

fn unique_version_id(cfg: &LauncherConfig, raw_name: &str, sha: &str) -> String {
    let base = sanitize_id(raw_name, sha);
    if !cfg.versions.iter().any(|v| v.id == base) {
        return base;
    }
    for n in 2..999 {
        let candidate = format!("{base}-{n}");
        if !cfg.versions.iter().any(|v| v.id == candidate) {
            return candidate;
        }
    }
    format!("{base}-{}", now_epoch_secs())
}

/// Registers an existing folder or `victory.exe` by reference without touching its directory,
/// or extracts a `.zip` package safely into `%LOCALAPPDATA%\victory-launcher\versions\<id>\`.
pub fn import_version(
    home: &Path,
    cfg: &mut LauncherConfig,
    source_path: &Path,
    display_name: Option<String>,
) -> Result<VersionEntry, String> {
    let is_zip = source_path.is_file()
        && source_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));

    let (source_kind, scan_target, fallback_name) = if is_zip {
        let raw_name = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("imported-zip")
            .to_owned();
        let zip_sha = file_sha256_short(source_path)?;
        let extract_id = unique_version_id(cfg, &raw_name, &zip_sha);
        let extract_dir = home.join("versions").join(&extract_id);
        extract_zip_safely(source_path, &extract_dir)?;
        (VersionSourceKind::ImportedZip, extract_dir, raw_name)
    } else {
        let default_name = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| {
                !s.eq_ignore_ascii_case("victory") && !s.eq_ignore_ascii_case("xen-runtime")
            })
            .or_else(|| source_path.file_name().and_then(|s| s.to_str()))
            .unwrap_or("Xen Runtime")
            .to_owned();
        (VersionSourceKind::Reference, source_path.to_path_buf(), default_name)
    };

    let (root_dir, release_exe, diag_exe) = discover_executables(&scan_target)?;
    let sha256 = file_sha256_short(&release_exe)?;
    let name = display_name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name);

    let id = if matches!(source_kind, VersionSourceKind::ImportedZip) {
        root_dir
            .parent()
            .and_then(|_| scan_target.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| unique_version_id(cfg, &name, &sha256))
    } else {
        unique_version_id(cfg, &name, &sha256)
    };

    let capabilities = probe_cli_capabilities(&release_exe);
    let has_local_toml = root_dir.join("xen.toml").is_file() || root_dir.join("victory.toml").is_file();
    let icon_data_url = extract_exe_icon_data_url(&release_exe);

    let entry = VersionEntry {
        id: id.clone(),
        name,
        source_kind,
        root_dir: root_dir.to_string_lossy().into_owned(),
        release_exe: release_exe.to_string_lossy().into_owned(),
        diag_exe: diag_exe.map(|p| p.to_string_lossy().into_owned()),
        sha256,
        has_local_toml,
        capabilities,
        profile_mode: ProfileMode::Native,
        preset_id: None,
        custom_env: Default::default(),
        share_data_dir: false,
        shared_cache_key: None,
        preserve_native_toml: has_local_toml,
        icon_data_url,
        added_at_epoch: now_epoch_secs(),
        drivers_seen: Vec::new(),
    };

    let sb_base = crate::store::effective_sandbox_home(home, cfg);
    let _ = crate::store::sandbox_paths_for(&sb_base, &entry, cfg.selected_game_id.as_deref())?;
    let mut exes = vec![entry.release_exe.clone()];
    if let Some(d) = &entry.diag_exe {
        exes.push(d.clone());
    }
    if crate::windows_opt::find_verified_agility_dll(home, &exes).is_some() {
        let _ = crate::windows_opt::install_agility_sdk(home, &exes, false);
    }
    cfg.versions.push(entry.clone());
    if cfg.selected_version_id.is_none() {
        cfg.selected_version_id = Some(entry.id.clone());
    }
    Ok(entry)
}

fn extract_zip_safely(zip_path: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        fs::remove_dir_all(dest).map_err(|e| format!("Error limpiando destino {}: {e}", dest.display()))?;
    }
    fs::create_dir_all(dest).map_err(|e| format!("Error creando {}: {e}", dest.display()))?;

    let file = File::open(zip_path).map_err(|e| format!("Error abriendo ZIP {}: {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP invalido: {e}"))?;

    for i in 0..archive.len() {
        let mut item = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo entrada #{i} del ZIP: {e}"))?;
        let Some(rel) = item.enclosed_name().map(PathBuf::from) else {
            return Err("Entrada peligrosa (path traversal) detectada en el ZIP".to_owned());
        };
        let out_path = dest.join(rel);
        if item.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Error creando carpeta {}: {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Error creando carpeta {}: {e}", parent.display()))?;
            }
            let mut out = File::create(&out_path)
                .map_err(|e| format!("Error extrayendo {}: {e}", out_path.display()))?;
            std::io::copy(&mut item, &mut out)
                .map_err(|e| format!("Error copiando {}: {e}", out_path.display()))?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredVersionCandidate {
    pub name: String,
    pub path: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredGameCandidate {
    pub name: String,
    pub game_dir: String,
    pub game_exe: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LocalDiscoveryResult {
    pub versions: Vec<DiscoveredVersionCandidate>,
    pub games: Vec<DiscoveredGameCandidate>,
}

/// Safely looks in common parent/user folders (1 level deep) for unregistered Victory builds,
/// `.zip` packages, or extracted Xbox Scarlett/RPF title directories without writing anything.
pub fn discover_local_candidates(cfg: &LauncherConfig) -> LocalDiscoveryResult {
    let mut out = LocalDiscoveryResult::default();
    let mut seen_paths = BTreeSet::new();

    for v in &cfg.versions {
        seen_paths.insert(v.root_dir.to_ascii_lowercase());
        seen_paths.insert(v.release_exe.to_ascii_lowercase());
    }
    for g in &cfg.games {
        seen_paths.insert(g.game_dir.to_ascii_lowercase());
    }

    let mut roots_to_scan: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(5) {
            roots_to_scan.push(anc.to_path_buf());
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        roots_to_scan.push(profile.join("Desktop"));
        roots_to_scan.push(profile.join("Downloads"));
        roots_to_scan.push(profile.join("Escritorio"));
        roots_to_scan.push(profile.join("Descargas"));
    }
    for base in [
        r"C:\GTAVI",
        r"D:\GTAVI",
        r"H:\GTAVI",
        r"C:\Games",
        r"D:\Games",
        r"C:\Juegos",
        r"D:\Juegos",
        r"H:\Juegos",
    ] {
        roots_to_scan.push(PathBuf::from(base));
    }

    let mut inspected_dirs = BTreeSet::new();
    for root in roots_to_scan {
        if !root.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let lower_p = p.to_string_lossy().to_ascii_lowercase();
            if lower_p.contains("victory-launcher") || !seen_paths.insert(lower_p.clone()) {
                continue;
            }
            if p.is_file()
                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                && let Some(fname) = p.file_name().and_then(|s| s.to_str())
                && {
                    let low = fname.to_ascii_lowercase();
                    (low.contains("victory") || low.contains("cool_fox") || low.contains("xen-runtime"))
                        && !low.contains("setup")
                        && !low.contains("xenlauncher")
                        && !low.contains("victory-launcher")
                }
            {
                let stem = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Victory ZIP")
                    .to_owned();
                out.versions.push(DiscoveredVersionCandidate {
                    name: stem,
                    path: p.to_string_lossy().into_owned(),
                    kind: "zip".into(),
                });
            } else if p.is_dir() && inspected_dirs.insert(lower_p) {
                if let Ok((vroot, _, _)) = discover_executables(&p) {
                    let vroot_s = vroot.to_string_lossy().into_owned();
                    let name = vroot
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Victory")
                        .to_owned();
                    out.versions.push(DiscoveredVersionCandidate {
                        name,
                        path: vroot_s,
                        kind: "folder".into(),
                    });
                } else if !is_inside_victory_repo(&p) && looks_like_game_dir(&p) {
                    let exes = detect_game_exes(&p);
                    if !exes.is_empty() {
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Juego")
                            .to_owned();
                        out.games.push(DiscoveredGameCandidate {
                            name,
                            game_dir: p.to_string_lossy().into_owned(),
                            game_exe: exes.into_iter().next(),
                        });
                    }
                } else if let Ok(nested) = fs::read_dir(&p) {
                    for n_entry in nested.flatten().take(12) {
                        let np = n_entry.path();
                        let lower_np = np.to_string_lossy().to_ascii_lowercase();
                        if !np.is_dir() || !seen_paths.insert(lower_np) {
                            continue;
                        }
                        if let Ok((vroot, _, _)) = discover_executables(&np) {
                            let vroot_s = vroot.to_string_lossy().into_owned();
                            let name = vroot
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Victory")
                                .to_owned();
                            out.versions.push(DiscoveredVersionCandidate {
                                name,
                                path: vroot_s,
                                kind: "folder".into(),
                            });
                        }
                    }
                }
            }
        }
    }

    out
}

fn looks_like_game_dir(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten().take(48) {
        let p = entry.path();
        if p.is_file()
            && let Some(ext) = p.extension().and_then(|e| e.to_str())
            && (ext.eq_ignore_ascii_case("rpf") || ext.eq_ignore_ascii_case("xvd"))
        {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Serialize)]
pub struct ScriptPresetPreview {
    pub script_name: String,
    pub env: BTreeMap<String, String>,
}

fn is_tunable_script_env_key(key: &str) -> bool {
    let up = key.trim().to_ascii_uppercase();
    if !(up.starts_with("XEN_") || up.starts_with("VICTORY_")) {
        return false;
    }
    !matches!(
        up.as_str(),
        "XEN_GAME_DIR"
            | "VICTORY_GAME_DIR"
            | "XEN_CACHE_DIR"
            | "VICTORY_CACHE_DIR"
            | "XEN_DATA_DIR"
            | "VICTORY_DATA_DIR"
            | "XEN_CONFIG"
            | "VICTORY_CONFIG"
            | "XEN_LOG"
            | "VICTORY_LOG"
            | "XEN_PROFILE"
            | "VICTORY_PROFILE"
    )
}

/// Parses flags from `Play-Xen.cmd`, `Play-VIctory.cmd`, or `scripts/play.ps1` inside a runtime folder.
pub fn detect_script_preset(root_dir: &Path) -> Option<ScriptPresetPreview> {
    for rel in ["Play-Xen.cmd", "Play-VIctory.cmd", "scripts/play.ps1"] {
        let p = root_dir.join(rel);
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let mut env = BTreeMap::new();
        if rel.ends_with(".cmd") {
            for line in raw.lines() {
                let t = line.trim();
                let Some(idx) = t.to_ascii_lowercase().find("set \"") else {
                    continue;
                };
                let rest = &t[idx + 5..];
                let Some(end_q) = rest.find('"') else {
                    continue;
                };
                if let Some((k, v)) = rest[..end_q].split_once('=')
                    && is_tunable_script_env_key(k)
                    && !v.trim().is_empty()
                {
                    env.insert(k.trim().to_owned(), v.trim().to_owned());
                }
            }
        } else {
            // Simple key = 'val' pairs from PowerShell $settings table
            for token in raw.split([';', '\n', '\r']) {
                let Some((k_part, v_part)) = token.split_once('=') else {
                    continue;
                };
                let k = k_part.trim().trim_start_matches("$settings.");
                let v = v_part.trim().trim_matches('\'').trim_matches('"');
                if is_tunable_script_env_key(k) && !v.is_empty() {
                    env.insert(k.to_owned(), v.to_owned());
                }
            }
        }
        if !env.is_empty() {
            return Some(ScriptPresetPreview {
                script_name: rel.to_owned(),
                env,
            });
        }
    }
    None
}

/// Updates an existing registered version's paths/hash/capabilities after moving or rebuilding its folder,
/// preserving its `id`, profile settings, `shared_cache_key`, and sandbox data.
pub fn relocate_version(
    cfg: &mut LauncherConfig,
    version_id: &str,
    new_path: &Path,
) -> Result<VersionEntry, String> {
    let (root_dir, release_exe, diag_exe) = discover_executables(new_path)?;
    let sha256 = file_sha256_short(&release_exe)?;
    let capabilities = probe_cli_capabilities(&release_exe);
    let has_local_toml = root_dir.join("xen.toml").is_file() || root_dir.join("victory.toml").is_file();
    let icon_data_url = extract_exe_icon_data_url(&release_exe);

    let Some(entry) = cfg.versions.iter_mut().find(|v| v.id == version_id) else {
        return Err(format!("Version no encontrada: {version_id}"));
    };
    entry.root_dir = root_dir.to_string_lossy().into_owned();
    entry.release_exe = release_exe.to_string_lossy().into_owned();
    entry.diag_exe = diag_exe.map(|p| p.to_string_lossy().into_owned());
    entry.sha256 = sha256;
    entry.capabilities = capabilities;
    entry.has_local_toml = has_local_toml;
    if icon_data_url.is_some() {
        entry.icon_data_url = icon_data_url;
    }
    Ok(entry.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_prober_distinguishes_current_and_minimal_forks() {
        let current = parse_cli_help(
            "victory 0.1.0",
            "Commands:\n  translate\n  run\n  config",
            "Options:\n  --validate\n  --jobs <N>\n  --warm <PATH>\n  --precompile\n  --no-gpu",
            "Options:\n  --execute\n  --console <C>\n  --strict",
        );
        assert!(current.supports_precompile && current.supports_no_gpu && current.supports_config);

        let minimal_fork = parse_cli_help(
            "victory-other 0.0.9",
            "Commands:\n  translate\n  run",
            "Options:\n  --jobs <N>\n  --warm <PATH>",
            "Options:\n  --execute",
        );
        assert!(minimal_fork.supports_warm);
        assert!(!minimal_fork.supports_precompile);
        assert!(!minimal_fork.supports_no_gpu);
        assert!(!minimal_fork.supports_config);
    }

    #[test]
    fn discovers_release_and_diag_in_nested_package_without_mutating_source() {
        let dir = tempfile::tempdir().unwrap();
        let pkg = dir.path().join("fork-pkg");
        fs::create_dir_all(pkg.join("bin").join("release")).unwrap();
        fs::create_dir_all(pkg.join("bin").join("diag")).unwrap();
        fs::write(pkg.join("bin").join("release").join("victory.exe"), b"rel").unwrap();
        fs::write(pkg.join("bin").join("diag").join("victory.exe"), b"diag").unwrap();

        let (root, rel, diag) = discover_executables(&pkg).unwrap();
        assert_eq!(root, pkg);
        assert!(rel.ends_with("release\\victory.exe") || rel.ends_with("release/victory.exe"));
        assert!(diag.is_some());
    }

    #[test]
    fn cli_prober_detects_cool_fox_shaders_and_warm_commands() {
        let caps = parse_cli_help(
            "victory 0.1.0",
            "Commands:\n  run\n  shaders  Translate shaders\n  warm     Precompile pipelines",
            "",
            "Options:\n  --execute\n  --console <C>",
        );
        assert!(!caps.supports_translate);
        assert_eq!(caps.supports_shaders_cmd, Some(true));
        assert_eq!(caps.supports_warm_cmd, Some(true));
        assert!(caps.supports_run_execute);
    }

    #[test]
    fn probes_real_cool_fox_binary_if_present() {
        let exe = Path::new(r"H:\GTAVI\TexturasBuenas0Rend\cool_fox-f4b48ad\target\release\victory.exe");
        if !exe.exists() {
            return;
        }
        let caps = probe_cli_capabilities(exe);
        assert_eq!(caps.supports_shaders_cmd, Some(true));
        assert_eq!(caps.supports_warm_cmd, Some(true));
        assert!(caps.supports_run_execute);
    }

    #[test]
    fn discovers_xen_runtime_relocates_without_losing_id_and_parses_cmd_preset() {
        let dir = tempfile::tempdir().unwrap();
        let pkg = dir.path().join("xen-runtime");
        fs::create_dir_all(pkg.join("target").join("release")).unwrap();
        fs::write(pkg.join("target").join("release").join("xen-runtime.exe"), b"xen-bin").unwrap();
        fs::write(
            pkg.join("Play-Xen.cmd"),
            "@echo off\r\nif not defined XEN_RELAY set \"XEN_RELAY=2\"\r\nif not defined XEN_CACHE_DIR set \"XEN_CACHE_DIR=C:\\ignore\"\r\n",
        )
        .unwrap();

        let (root, rel, _) = discover_executables(&pkg).unwrap();
        assert_eq!(root, pkg);
        assert!(rel.ends_with("xen-runtime.exe"));

        let script = detect_script_preset(&pkg).unwrap();
        assert_eq!(script.script_name, "Play-Xen.cmd");
        assert_eq!(script.env.get("XEN_RELAY").map(String::as_str), Some("2"));
        assert!(!script.env.contains_key("XEN_CACHE_DIR"));

        let mut cfg = LauncherConfig::default();
        cfg.versions.push(VersionEntry {
            id: "keep-me".into(),
            name: "Mi Fork".into(),
            shared_cache_key: Some("shared-1".into()),
            ..Default::default()
        });
        let updated = relocate_version(&mut cfg, "keep-me", &pkg).unwrap();
        assert_eq!(updated.id, "keep-me");
        assert_eq!(updated.shared_cache_key.as_deref(), Some("shared-1"));
        assert!(updated.release_exe.ends_with("xen-runtime.exe"));
    }
}
