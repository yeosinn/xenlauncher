use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Post-launch UI behavior while running a title.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LaunchWindowAction {
    Minimize,
    CloseUi,
    #[default]
    Stay,
}

/// Capabilities probed dynamically from a Victory executable's `--help` output.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct CliCapabilities {
    pub version_banner: String,
    pub supports_translate: bool,
    pub supports_warm: bool,
    pub supports_precompile: bool,
    pub supports_no_gpu: bool,
    pub supports_jobs: bool,
    pub supports_validate: bool,
    pub supports_run_execute: bool,
    pub supports_console_model: bool,
    pub supports_strict: bool,
    pub supports_config: bool,
    pub supports_translate_paths: Option<bool>,
    pub supports_shaders_cmd: Option<bool>,
    pub supports_warm_cmd: Option<bool>,
    #[serde(default)]
    pub supports_gpu_cmd: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VersionSourceKind {
    Reference,
    ImportedZip,
}

/// Execution mode for a Victory version:
/// - `native`: zero hidden VICTORY_* tuning flags injected ("stock" behavior).
/// - `preset`: opt-in hardware preset managed by the launcher.
/// - `custom`: opt-in user-edited preset / raw env vars.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProfileMode {
    #[default]
    Native,
    Preset,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionEntry {
    pub id: String,
    pub name: String,
    pub source_kind: VersionSourceKind,
    pub root_dir: String,
    pub release_exe: String,
    pub diag_exe: Option<String>,
    pub sha256: String,
    pub has_local_toml: bool,
    pub capabilities: CliCapabilities,
    pub profile_mode: ProfileMode,
    pub preset_id: Option<String>,
    pub custom_env: BTreeMap<String, String>,
    pub share_data_dir: bool,
    pub shared_cache_key: Option<String>,
    pub preserve_native_toml: bool,
    pub icon_data_url: Option<String>,
    pub added_at_epoch: u64,
    #[serde(default)]
    pub drivers_seen: Vec<String>,
}

impl Default for VersionEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            source_kind: VersionSourceKind::Reference,
            root_dir: String::new(),
            release_exe: String::new(),
            diag_exe: None,
            sha256: String::new(),
            has_local_toml: false,
            capabilities: CliCapabilities::default(),
            profile_mode: ProfileMode::Native,
            preset_id: None,
            custom_env: BTreeMap::new(),
            share_data_dir: false,
            shared_cache_key: None,
            preserve_native_toml: false,
            icon_data_url: None,
            added_at_epoch: 0,
            drivers_seen: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GameEntry {
    pub id: String,
    pub name: String,
    pub game_dir: String,
    pub game_exe: Option<String>,
    pub console_model: String,
    pub extra_args: String,
    pub strict: bool,
    pub cover_path: Option<String>,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub on_game_launch: LaunchWindowAction,
    pub accent_theme: String,
    pub selected_game_id: Option<String>,
    pub selected_version_id: Option<String>,
    pub sandbox_root_override: Option<String>,
    #[serde(default = "default_true")]
    pub auto_warm_after_run: bool,
    #[serde(default = "default_true")]
    pub auto_backup_saves: bool,
    pub games: Vec<GameEntry>,
    pub versions: Vec<VersionEntry>,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            on_game_launch: LaunchWindowAction::Stay,
            accent_theme: "indigo".into(),
            selected_game_id: None,
            selected_version_id: None,
            sandbox_root_override: None,
            auto_warm_after_run: true,
            auto_backup_saves: true,
            games: Vec::new(),
            versions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SandboxPaths {
    pub root: String,
    pub cache_dir: String,
    pub data_dir: String,
    pub logs_dir: String,
    pub cache_mb: u64,
    pub data_mb: u64,
    pub captured_pipelines_count: u64,
    pub has_host_pipelines: bool,
}

/// Base directory for launcher state, isolated sandboxes and imported ZIPs.
/// Respects `XEN_LAUNCHER_HOME` / `VICTORY_LAUNCHER_HOME` when set (used for isolated tests).
pub fn launcher_home_dir() -> Result<PathBuf, String> {
    if let Some(over) = std::env::var_os("XEN_LAUNCHER_HOME")
        .or_else(|| std::env::var_os("VICTORY_LAUNCHER_HOME"))
        .filter(|v| !v.is_empty())
    {
        return Ok(PathBuf::from(over));
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .ok_or_else(|| "No se pudo resolver LOCALAPPDATA para guardar la configuracion".to_owned())?;
    Ok(base.join("xen-launcher"))
}

pub fn config_file_path(home: &Path) -> PathBuf {
    home.join("launcher.json")
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Error creando {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("Error leyendo {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| format!("Error copiando {}: {e}", p.display()))?;
        }
    }
    Ok(())
}

/// Preserves previously warmed shader caches and configs when renaming from `victory-launcher` to `xen-launcher`.
fn migrate_legacy_home_if_needed(home: &Path) {
    if std::env::var_os("XEN_LAUNCHER_HOME").is_some()
        || std::env::var_os("VICTORY_LAUNCHER_HOME").is_some()
    {
        return;
    }
    if config_file_path(home).is_file() {
        return;
    }
    let Some(parent) = home.parent() else {
        return;
    };
    let legacy = parent.join("victory-launcher");
    if !config_file_path(&legacy).is_file() {
        return;
    }
    let moved = if !home.exists() {
        fs::rename(&legacy, home).is_ok()
    } else {
        false
    };
    if !moved {
        if copy_dir_recursive(&legacy, home).is_err() {
            return;
        }
    }
    let cfg_path = config_file_path(home);
    if let Ok(raw) = fs::read_to_string(&cfg_path) {
        let legacy_s = legacy.to_string_lossy();
        let home_s = home.to_string_lossy();
        let legacy_escaped = legacy_s.replace('\\', "\\\\");
        let home_escaped = home_s.replace('\\', "\\\\");
        let updated = raw
            .replace(&*legacy_s, &home_s)
            .replace(&legacy_escaped, &home_escaped);
        let _ = fs::write(&cfg_path, updated.as_bytes());
    }
}

pub fn load_config(home: &Path) -> Result<LauncherConfig, String> {
    migrate_legacy_home_if_needed(home);
    fs::create_dir_all(home).map_err(|e| format!("Error creando {}: {e}", home.display()))?;
    let path = config_file_path(home);
    if !path.is_file() {
        return Ok(LauncherConfig::default());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("Error leyendo {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("Error parseando {}: {e}", path.display()))
}

pub fn save_config(home: &Path, cfg: &LauncherConfig) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|e| format!("Error creando {}: {e}", home.display()))?;
    let path = config_file_path(home);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("Serializacion fallida: {e}"))?;
    fs::write(&tmp, json.as_bytes()).map_err(|e| format!("Error escribiendo {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| format!("Error guardando {}: {e}", path.display()))
}

pub fn effective_sandbox_home(home: &Path, cfg: &LauncherConfig) -> PathBuf {
    cfg.sandbox_root_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.to_path_buf())
}

pub fn sandbox_logs_dir(home: &Path, version: &VersionEntry) -> PathBuf {
    home.join("sandboxes").join(&version.id).join("logs")
}

pub fn resolve_sandbox_dirs(
    home: &Path,
    version: &VersionEntry,
    game_id: Option<&str>,
) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let root = home.join("sandboxes").join(&version.id);
    let cache_dir = if let Some(key) = version
        .shared_cache_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        home.join("shared-caches").join(key)
    } else {
        root.join("cache")
    };
    let data_dir = if version.share_data_dir {
        let key = game_id.filter(|g| !g.is_empty()).unwrap_or("default");
        home.join("shared-data").join(key)
    } else {
        root.join("data")
    };
    let logs_dir = root.join("logs");
    (root, cache_dir, data_dir, logs_dir)
}

pub fn sandbox_paths_fast(
    home: &Path,
    version: &VersionEntry,
    game_id: Option<&str>,
) -> Result<SandboxPaths, String> {
    let (root, cache_dir, data_dir, logs_dir) = resolve_sandbox_dirs(home, version, game_id);

    for dir in [&root, &cache_dir, &data_dir, &logs_dir] {
        if !dir.is_dir() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Error creando directorio {}: {e}", dir.display()))?;
        }
    }

    let (captured_pipelines_count, has_host_pipelines) = pipeline_cache_status(&cache_dir);

    Ok(SandboxPaths {
        root: root.to_string_lossy().into_owned(),
        cache_dir: cache_dir.to_string_lossy().into_owned(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        logs_dir: logs_dir.to_string_lossy().into_owned(),
        cache_mb: 0,
        data_mb: 0,
        captured_pipelines_count,
        has_host_pipelines,
    })
}

pub fn sandbox_paths_for(
    home: &Path,
    version: &VersionEntry,
    game_id: Option<&str>,
) -> Result<SandboxPaths, String> {
    let mut sb = sandbox_paths_fast(home, version, game_id)?;
    sb.cache_mb = dir_size_bytes(Path::new(&sb.cache_dir)) / (1024 * 1024);
    sb.data_mb = dir_size_bytes(Path::new(&sb.data_dir)) / (1024 * 1024);
    Ok(sb)
}

fn count_non_empty_lines(path: &Path) -> u64 {
    let Ok(raw) = fs::read_to_string(path) else {
        return 0;
    };
    raw.lines().filter(|l| !l.trim().is_empty()).count() as u64
}

fn pipeline_cache_status(cache_dir: &Path) -> (u64, bool) {
    let pipe_dir = cache_dir.join("pipelines");
    let captured = count_non_empty_lines(&pipe_dir.join("early-pipelines.txt"))
        .max(count_non_empty_lines(&cache_dir.join("early-pipelines.txt")))
        + count_non_empty_lines(&pipe_dir.join("slow-pipelines.txt"));
    let has_host =
        pipe_dir.join("host-pipelines.bin").is_file() || cache_dir.join("host-pipelines.bin").is_file();
    (captured, has_host)
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            total = total.saturating_add(dir_size_bytes(&entry.path()));
        } else if ft.is_file()
            && let Ok(meta) = entry.metadata()
        {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

/// Checks whether `path` lies inside any Xen/Victory repository (marked by `.victory-root` or `.xen-root`),
/// which the runtime refuses for `game_dir`, `cache_dir`, and `data_dir` via its asset policy.
pub fn is_inside_victory_repo(path: &Path) -> bool {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    resolved
        .ancestors()
        .any(|ancestor| ancestor.join(".victory-root").exists() || ancestor.join(".xen-root").exists())
}

/// Lists candidate game executables in `game_dir` (top level and 1 subdirectory deep),
/// filtering common installers/redistributables/crash handlers.
pub fn detect_game_exes(game_dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let is_noise = |name: &str| {
        let lower = name.to_ascii_lowercase();
        ["unins", "crash", "report", "redist", "setup", "dxsetup", "vcredist"]
            .iter()
            .any(|needle| lower.contains(needle))
    };

    let Ok(top) = fs::read_dir(game_dir) else {
        return found;
    };
    let mut subdirs = Vec::new();
    for entry in top.flatten() {
        let p = entry.path();
        if p.is_dir() {
            subdirs.push(p);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            && let Some(name) = p.file_name().and_then(|n| n.to_str())
            && !is_noise(name)
        {
            found.push(p.to_string_lossy().into_owned());
        }
    }
    if found.is_empty() {
        for sub in subdirs {
            if let Ok(entries) = fs::read_dir(sub) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                        && let Some(name) = p.file_name().and_then(|n| n.to_str())
                        && !is_noise(name)
                    {
                        found.push(p.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    found.sort();
    found
}

/// Generates a minimal, clean UTF-8 (no BOM) `victory.toml` inside a version's sandbox
/// only when needed, avoiding backslashes traps by using TOML single-quoted literal paths.
#[allow(dead_code)]
pub fn format_toml_literal_path(path: &str) -> String {
    if !path.contains('\'') {
        format!("'{path}'")
    } else {
        format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

#[allow(dead_code)]
pub fn render_victory_toml(game_dir: &str, cache_dir: &str, data_dir: &str) -> String {
    format!(
        "# Generado por Victory Launcher (UTF-8 sin BOM)\n[paths]\ngame_dir = {}\ncache_dir = {}\ndata_dir = {}\ntest_titles = []\n",
        format_toml_literal_path(game_dir),
        format_toml_literal_path(cache_dir),
        format_toml_literal_path(data_dir),
    )
}

pub fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mode_is_default_and_sandboxes_isolate_by_version() {
        let dir = tempfile::tempdir().unwrap();
        let mut v1 = VersionEntry {
            id: "fork-a".into(),
            name: "Fork A".into(),
            ..Default::default()
        };
        let v2 = VersionEntry {
            id: "fork-b".into(),
            name: "Fork B".into(),
            share_data_dir: true,
            ..Default::default()
        };

        assert_eq!(v1.profile_mode, ProfileMode::Native);
        assert!(!v1.share_data_dir);

        let sb1 = sandbox_paths_for(dir.path(), &v1, Some("gta")).unwrap();
        let sb2 = sandbox_paths_for(dir.path(), &v2, Some("gta")).unwrap();
        assert_ne!(sb1.cache_dir, sb2.cache_dir);
        assert_ne!(sb1.data_dir, sb2.data_dir);
        assert!(sb2.data_dir.ends_with("shared-data\\gta") || sb2.data_dir.ends_with("shared-data/gta"));

        v1.share_data_dir = true;
        let sb1_shared = sandbox_paths_for(dir.path(), &v1, Some("gta")).unwrap();
        assert_eq!(sb1_shared.data_dir, sb2.data_dir);
        assert_ne!(sb1_shared.cache_dir, sb2.cache_dir);
    }

    #[test]
    fn config_round_trips_and_toml_renders_clean_paths() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = LauncherConfig::default();
        cfg.games.push(GameEntry {
            id: "gta".into(),
            name: "Americas".into(),
            game_dir: r"D:\Juegos\GTA6".into(),
            console_model: "series-x".into(),
            ..Default::default()
        });
        save_config(dir.path(), &cfg).unwrap();
        let loaded = load_config(dir.path()).unwrap();
        assert_eq!(loaded.games.len(), 1);
        assert_eq!(loaded.games[0].game_dir, r"D:\Juegos\GTA6");

        let rendered = render_victory_toml(r"C:\Game\Bin", r"D:\Cache", r"D:\Data");
        let parsed: toml::Value = toml::from_str(&rendered).expect("valid TOML");
        assert_eq!(parsed["paths"]["game_dir"].as_str(), Some(r"C:\Game\Bin"));
    }

    #[test]
    fn repo_marker_detection_identifies_victory_root() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("nested").join("game");
        fs::create_dir_all(&sub).unwrap();
        assert!(!is_inside_victory_repo(&sub));
        fs::write(dir.path().join(".victory-root"), b"").unwrap();
        assert!(is_inside_victory_repo(&sub));

        let dir2 = tempfile::tempdir().unwrap();
        let sub2 = dir2.path().join("nested");
        fs::create_dir_all(&sub2).unwrap();
        fs::write(dir2.path().join(".xen-root"), b"").unwrap();
        assert!(is_inside_victory_repo(&sub2));
    }

    #[test]
    fn default_config_keeps_launcher_open_and_shared_cache_isolates_logs() {
        assert_eq!(LauncherConfig::default().on_game_launch, LaunchWindowAction::Stay);
        let home = tempfile::tempdir().unwrap();
        let v1 = VersionEntry {
            id: "v1".into(),
            shared_cache_key: Some("gtavi-v1".into()),
            ..Default::default()
        };
        let v2 = VersionEntry {
            id: "v2".into(),
            shared_cache_key: Some("gtavi-v1".into()),
            ..Default::default()
        };
        let sb1 = sandbox_paths_for(home.path(), &v1, None).unwrap();
        let sb2 = sandbox_paths_for(home.path(), &v2, None).unwrap();
        assert_eq!(sb1.cache_dir, sb2.cache_dir);
        assert!(Path::new(&sb1.cache_dir).ends_with(Path::new("shared-caches").join("gtavi-v1")));
        assert_ne!(sb1.root, sb2.root);
        assert_ne!(sb1.logs_dir, sb2.logs_dir);
        assert_ne!(sb1.data_dir, sb2.data_dir);

        assert_eq!(sandbox_logs_dir(home.path(), &v1), PathBuf::from(&sb1.logs_dir));
        fs::create_dir_all(Path::new(&sb1.cache_dir).join("pipelines")).unwrap();
        fs::write(
            Path::new(&sb1.cache_dir).join("pipelines").join("early-pipelines.txt"),
            b"p1\np2\n",
        )
        .unwrap();
        let fast = sandbox_paths_fast(home.path(), &v1, None).unwrap();
        assert_eq!(fast.cache_mb, 0);
        assert_eq!(fast.captured_pipelines_count, 2);
        assert!(!fast.has_host_pipelines);
    }
}
