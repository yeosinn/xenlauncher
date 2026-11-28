mod hardware;
mod icons;
mod log_parser;
mod packager;
mod presets;
mod process;
mod saves;
mod storage;
mod store;
mod versions;
mod vram_monitor;
mod windows_opt;

pub use windows_opt::handle_elevated_cli_if_present as handle_elevated_cli;

use hardware::{HardwareInfo, probe_hardware};
use icons::{extract_exe_icon_data_url, read_cover_data_url, save_game_cover, style_native_window};
use log_parser::{LogSummary, parse_log_file};
use presets::{
    HardwarePreset, ProfileSharePreview, WarmRequest, build_run_invocation,
    build_translate_invocation, builtin_presets, decode_share_code, effective_tuning_env,
    encode_share_code, resolve_runtime_skip_pipelines_env, validate_env_warnings,
};
use process::{ActiveTaskStatus, ProcessManager, run_invocation};
use saves::{SaveBackupInfo, SaveRestoreResult};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use storage::{DiskVolumeInfo, GameIntegrityReport, StorageMigrationResult};
use store::{
    GameEntry, LaunchWindowAction, LauncherConfig, ProfileMode, SandboxPaths, VersionEntry,
    VersionSourceKind, detect_game_exes, dir_size_bytes, effective_sandbox_home,
    is_inside_victory_repo, launcher_home_dir, load_config, now_epoch_secs, sandbox_logs_dir,
    sandbox_paths_fast, save_config,
};
use vram_monitor::{CloseProcessResult, VramSnapshot};
use windows_opt::{ActionOutcome, SystemHealthReport};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};
use versions::{
    LocalDiscoveryResult, ScriptPresetPreview, detect_script_preset, discover_local_candidates,
    import_version, probe_cli_capabilities, relocate_version as relocate_version_entry, sanitize_id,
};

const SANDBOX_SIZE_TTL_SECS: u64 = 45;

#[derive(Clone, Copy)]
pub struct SandboxSizeEntry {
    pub cache_mb: u64,
    pub data_mb: u64,
    pub updated_epoch: u64,
}

pub struct AppState {
    pub home: PathBuf,
    pub config: Mutex<LauncherConfig>,
    pub process: ProcessManager,
    pub size_cache: Mutex<HashMap<String, SandboxSizeEntry>>,
}

impl AppState {
    fn invalidate_size_cache(&self) {
        self.size_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapState {
    pub home_dir: String,
    pub config: LauncherConfig,
    pub hardware: HardwareInfo,
    pub presets: Vec<HardwarePreset>,
    pub is_busy: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanGameResult {
    pub exes: Vec<String>,
    pub inside_victory_repo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StartTaskResponse {
    pub task_id: String,
    pub warnings: Vec<String>,
    pub log_path: Option<String>,
    pub exe_path: String,
    pub args: Vec<String>,
    pub env_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogFileItem {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_epoch: u64,
}

#[tauri::command]
async fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapState, String> {
    let home_dir = state.home.to_string_lossy().into_owned();
    let config = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let is_busy = state.process.is_busy();
    let hardware = tokio::task::spawn_blocking(probe_hardware)
        .await
        .map_err(|e| format!("Error detectando hardware: {e}"))?;
    Ok(BootstrapState {
        home_dir,
        config,
        hardware,
        presets: builtin_presets(),
        is_busy,
    })
}

#[tauri::command]
async fn refresh_hardware() -> Result<HardwareInfo, String> {
    tokio::task::spawn_blocking(probe_hardware)
        .await
        .map_err(|e| format!("Error refrescando hardware: {e}"))
}

#[tauri::command]
async fn get_sandbox_info(
    state: State<'_, AppState>,
    version_id: String,
    game_id: Option<String>,
    force_refresh: Option<bool>,
) -> Result<SandboxPaths, String> {
    let (sb_base, version) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (effective_sandbox_home(&state.home, &cfg), ver)
    };

    let mut sb = tokio::task::spawn_blocking(move || {
        sandbox_paths_fast(&sb_base, &version, game_id.as_deref())
    })
    .await
    .map_err(|e| format!("Error resolviendo sandbox: {e}"))??;

    let cache_key = format!("{}|{}", sb.cache_dir, sb.data_dir);
    let now = now_epoch_secs();
    if !force_refresh.unwrap_or(false) {
        let cached = state
            .size_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&cache_key)
            .copied();
        if let Some(entry) = cached
            && now.saturating_sub(entry.updated_epoch) < SANDBOX_SIZE_TTL_SECS
        {
            sb.cache_mb = entry.cache_mb;
            sb.data_mb = entry.data_mb;
            return Ok(sb);
        }
    }

    let cdir = sb.cache_dir.clone();
    let ddir = sb.data_dir.clone();
    let (cache_mb, data_mb) = tokio::task::spawn_blocking(move || {
        (
            dir_size_bytes(Path::new(&cdir)) / (1024 * 1024),
            dir_size_bytes(Path::new(&ddir)) / (1024 * 1024),
        )
    })
    .await
    .map_err(|e| format!("Error midiendo cache: {e}"))?;

    state.size_cache.lock().unwrap_or_else(|e| e.into_inner()).insert(
        cache_key,
        SandboxSizeEntry {
            cache_mb,
            data_mb,
            updated_epoch: now_epoch_secs(),
        },
    );
    sb.cache_mb = cache_mb;
    sb.data_mb = data_mb;
    Ok(sb)
}

#[tauri::command]
async fn scan_game_exes(game_dir: String) -> Result<ScanGameResult, String> {
    tokio::task::spawn_blocking(move || {
        let dir = Path::new(game_dir.trim());
        if !dir.is_dir() {
            return Err(format!("No existe la carpeta del juego: {}", dir.display()));
        }
        Ok(ScanGameResult {
            exes: detect_game_exes(dir),
            inside_victory_repo: is_inside_victory_repo(dir),
        })
    })
    .await
    .map_err(|e| format!("Error escaneando ejecutables: {e}"))?
}

#[tauri::command]
async fn upsert_game(state: State<'_, AppState>, mut game: GameEntry) -> Result<LauncherConfig, String> {
    game.name = game.name.trim().to_owned();
    game.game_dir = game.game_dir.trim().to_owned();
    if game.name.is_empty() {
        return Err("El nombre del juego no puede estar vacio".into());
    }

    let dir_check = game.game_dir.clone();
    let need_icon = game.icon_data_url.is_none();
    let exe_opt = game.game_exe.clone();
    let (is_dir, in_repo, extracted_icon) = tokio::task::spawn_blocking(move || {
        let p = Path::new(&dir_check);
        let ok_dir = p.is_dir();
        let repo = ok_dir && is_inside_victory_repo(p);
        let icon = if need_icon {
            exe_opt.as_deref().and_then(|e| extract_exe_icon_data_url(Path::new(e)))
        } else {
            None
        };
        (ok_dir, repo, icon)
    })
    .await
    .map_err(|e| format!("Error validando juego: {e}"))?;

    if game.game_dir.is_empty() || !is_dir {
        return Err("Debes seleccionar una carpeta de juego valida".into());
    }
    if in_repo {
        return Err("La carpeta del juego no puede estar dentro de un repositorio Victory (.victory-root)".into());
    }
    if game.console_model.trim().is_empty() {
        game.console_model = "series-x".into();
    }
    if game.icon_data_url.is_none() {
        game.icon_data_url = extracted_icon;
    }

    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        if game.id.trim().is_empty() {
            let base_id = sanitize_id(&game.name, &format!("{:x}", now_epoch_secs()));
            let mut candidate = base_id.clone();
            let mut n = 2usize;
            while cfg.games.iter().any(|g| g.id == candidate) {
                candidate = format!("{base_id}-{n}");
                n += 1;
            }
            game.id = candidate;
        }

        if let Some(existing) = cfg.games.iter_mut().find(|g| g.id == game.id) {
            if game.cover_path.is_none() {
                game.cover_path = existing.cover_path.clone();
            }
            *existing = game.clone();
        } else {
            cfg.games.push(game.clone());
        }
        if cfg.selected_game_id.is_none() {
            cfg.selected_game_id = Some(game.id);
        }
        cfg.clone()
    };

    let home = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home, &to_save))
        .await
        .map_err(|e| format!("Error guardando juego: {e}"))??;
    Ok(snapshot)
}

#[tauri::command]
async fn remove_game(state: State<'_, AppState>, game_id: String) -> Result<LauncherConfig, String> {
    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.games.retain(|g| g.id != game_id);
        if cfg.selected_game_id.as_deref() == Some(&game_id) {
            cfg.selected_game_id = cfg.games.first().map(|g| g.id.clone());
        }
        cfg.clone()
    };
    let home = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home, &to_save))
        .await
        .map_err(|e| format!("Error guardando configuracion: {e}"))??;
    Ok(snapshot)
}

#[tauri::command]
async fn set_active_selection(
    state: State<'_, AppState>,
    game_id: Option<String>,
    version_id: Option<String>,
    on_game_launch: LaunchWindowAction,
) -> Result<LauncherConfig, String> {
    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(gid) = game_id
            && cfg.games.iter().any(|g| g.id == gid)
        {
            cfg.selected_game_id = Some(gid);
        }
        if let Some(vid) = version_id
            && cfg.versions.iter().any(|v| v.id == vid)
        {
            cfg.selected_version_id = Some(vid);
        }
        cfg.on_game_launch = on_game_launch;
        cfg.clone()
    };
    let home = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home, &to_save))
        .await
        .map_err(|e| format!("Error guardando seleccion: {e}"))??;
    Ok(snapshot)
}

#[tauri::command]
async fn import_victory_version(
    state: State<'_, AppState>,
    path: String,
    display_name: Option<String>,
) -> Result<LauncherConfig, String> {
    let home = state.home.clone();
    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let src = PathBuf::from(path.trim());

    let (updated_cfg, _) = tokio::task::spawn_blocking(move || -> Result<(LauncherConfig, VersionEntry), String> {
        let entry = import_version(&home, &mut cfg, &src, display_name)?;
        save_config(&home, &cfg)?;
        Ok((cfg, entry))
    })
    .await
    .map_err(|e| format!("Error ejecutando importacion: {e}"))??;

    let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
    *guard = updated_cfg.clone();
    Ok(updated_cfg)
}

#[tauri::command]
async fn remove_version(
    state: State<'_, AppState>,
    version_id: String,
    delete_sandbox: bool,
) -> Result<LauncherConfig, String> {
    let (removed, snapshot) = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pos) = cfg.versions.iter().position(|v| v.id == version_id) else {
            return Err(format!("Version no encontrada: {version_id}"));
        };
        let removed = cfg.versions.remove(pos);
        if cfg.selected_version_id.as_deref() == Some(&removed.id) {
            cfg.selected_version_id = cfg.versions.first().map(|v| v.id.clone());
        }
        (removed, cfg.clone())
    };

    let (sb_base, home) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        (effective_sandbox_home(&state.home, &cfg), state.home.clone())
    };
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if matches!(removed.source_kind, VersionSourceKind::ImportedZip) {
            let ver_dir = home.join("versions").join(&removed.id);
            if ver_dir.is_dir() {
                let _ = fs::remove_dir_all(ver_dir);
            }
        }
        if delete_sandbox {
            let sb_dir = sb_base.join("sandboxes").join(&removed.id);
            if sb_dir.is_dir() {
                let _ = fs::remove_dir_all(sb_dir);
            }
        }
        save_config(&home, &to_save)
    })
    .await
    .map_err(|e| format!("Error eliminando version: {e}"))??;

    state.invalidate_size_cache();
    Ok(snapshot)
}

#[tauri::command]
async fn reprobe_version(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<LauncherConfig, String> {
    let target = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?
    };

    let (caps, sha, has_toml, icon_url) = tokio::task::spawn_blocking(move || {
        let exe = Path::new(&target.release_exe);
        let root_dir = Path::new(&target.root_dir);
        let caps = probe_cli_capabilities(exe);
        let sha = versions::file_sha256_short(exe).unwrap_or(target.sha256);
        let has_toml = root_dir.join("xen.toml").is_file() || root_dir.join("victory.toml").is_file();
        let icon_url = extract_exe_icon_data_url(exe);
        (caps, sha, has_toml, icon_url)
    })
    .await
    .map_err(|e| format!("Error re-sondeando ejecutable: {e}"))?;

    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = cfg.versions.iter_mut().find(|v| v.id == version_id) {
        v.capabilities = caps;
        v.sha256 = sha;
        v.has_local_toml = has_toml;
        v.icon_data_url = icon_url;
    }
    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
async fn update_version_config(
    state: State<'_, AppState>,
    version_id: String,
    name: String,
    profile_mode: ProfileMode,
    preset_id: Option<String>,
    custom_env: BTreeMap<String, String>,
    share_data_dir: bool,
    shared_cache_key: Option<String>,
    preserve_native_toml: bool,
) -> Result<LauncherConfig, String> {
    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let Some(v) = cfg.versions.iter_mut().find(|v| v.id == version_id) else {
            return Err(format!("Version no encontrada: {version_id}"));
        };
        let clean_name = name.trim();
        if !clean_name.is_empty() {
            v.name = clean_name.to_owned();
        }
        v.profile_mode = profile_mode;
        v.preset_id = preset_id.filter(|s| !s.trim().is_empty());
        v.custom_env = custom_env
            .into_iter()
            .filter(|(k, val)| !k.trim().is_empty() && !val.trim().is_empty())
            .map(|(k, val)| (k.trim().to_owned(), val.trim().to_owned()))
            .collect();
        v.share_data_dir = share_data_dir;
        v.shared_cache_key = shared_cache_key.and_then(|s| {
            let t = s.trim().to_owned();
            if t.is_empty() { None } else { Some(t) }
        });
        v.preserve_native_toml = preserve_native_toml;
        cfg.clone()
    };

    let home = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home, &to_save))
        .await
        .map_err(|e| format!("Error guardando ajustes de version: {e}"))??;
    Ok(snapshot)
}

#[tauri::command]
fn preview_env_warnings(version: VersionEntry, diag_mode: bool) -> Vec<String> {
    validate_env_warnings(&effective_tuning_env(&version, diag_mode))
}

#[tauri::command]
async fn start_warm_shaders(
    app: AppHandle,
    state: State<'_, AppState>,
    req: WarmRequest,
) -> Result<StartTaskResponse, String> {
    if state.process.is_busy() {
        return Err("Ya hay un proceso de Victory ejecutandose".into());
    }

    let (home, sb_base, version, game, gid) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let version = cfg
            .versions
            .iter()
            .find(|v| v.id == req.version_id)
            .cloned()
            .ok_or_else(|| "Debes seleccionar una version de Victory".to_owned())?;
        let gid = req.game_id.clone().or_else(|| cfg.selected_game_id.clone());
        let game = gid
            .as_deref()
            .and_then(|id| cfg.games.iter().find(|g| g.id == id).cloned());
        (
            state.home.clone(),
            effective_sandbox_home(&state.home, &cfg),
            version,
            game,
            gid,
        )
    };
    let ver_sb = version.clone();
    let sandbox = tokio::task::spawn_blocking(move || {
        sandbox_paths_fast(&sb_base, &ver_sb, gid.as_deref())
    })
    .await
    .map_err(|e| format!("Error preparando sandbox: {e}"))??;
    state.invalidate_size_cache();

    let mut inv = build_translate_invocation(&version, game.as_ref(), &sandbox, &req)?;
    resolve_runtime_skip_pipelines_env(&home, &version.root_dir, &mut inv.env);
    let inv_exe_for_agility = inv.exe_path.clone();
    let home_for_agility = home.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if windows_opt::find_verified_agility_dll(&home_for_agility, &[inv_exe_for_agility.clone()])
            .is_some()
        {
            let _ = windows_opt::install_agility_sdk(&home_for_agility, &[inv_exe_for_agility], false);
        }
    })
    .await;
    let ts = now_epoch_secs();
    let task_id = format!("warm-{ts}");
    let log_path = PathBuf::from(&sandbox.logs_dir).join(format!("warm-{ts}.log"));

    let resp = StartTaskResponse {
        task_id: task_id.clone(),
        warnings: inv.warnings.clone(),
        log_path: Some(log_path.to_string_lossy().into_owned()),
        exe_path: inv.exe_path.clone(),
        args: inv.args.clone(),
        env_keys: inv.env.keys().cloned().collect(),
    };

    let manager = state.process.clone();
    let early_cache = sandbox.cache_dir.clone();
    tauri::async_runtime::spawn(async move {
        let _ = run_invocation(
            app,
            manager,
            task_id,
            "warm".into(),
            inv,
            Some(log_path),
            Some(early_cache),
            true,
        )
        .await;
    });

    Ok(resp)
}

#[tauri::command]
async fn start_run_game(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    game_id: String,
    diag_mode: bool,
) -> Result<StartTaskResponse, String> {
    if state.process.is_busy() {
        return Err("Ya hay un proceso de Victory ejecutandose".into());
    }

    let (home, sb_base, version, game, sandbox, window_action, auto_backup) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let sb_base = effective_sandbox_home(&state.home, &cfg);
        let version = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| "Debes seleccionar una version de Victory".to_owned())?;
        let game = cfg
            .games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Debes seleccionar un juego configurado".to_owned())?;
        let sandbox = sandbox_paths_fast(&sb_base, &version, Some(&game.id))?;
        (
            state.home.clone(),
            sb_base,
            version,
            game,
            sandbox,
            cfg.on_game_launch.clone(),
            cfg.auto_backup_saves,
        )
    };
    let _ = sb_base;
    state.invalidate_size_cache();

    let mut inv = build_run_invocation(&version, &game, &sandbox, diag_mode)?;
    resolve_runtime_skip_pipelines_env(&home, &version.root_dir, &mut inv.env);

    // Pre-launch safety: auto-copy Agility SDK if cached locally + auto-backup saves + check driver changes.
    let home_bg = home.clone();
    let sb_bg = sandbox.clone();
    let ver_id_bg = version.id.clone();
    let ver_name_bg = version.name.clone();
    let exe_bg = inv.exe_path.clone();
    let drv_opt = tokio::task::spawn_blocking(move || {
        if windows_opt::find_verified_agility_dll(&home_bg, &[exe_bg.clone()]).is_some() {
            let _ = windows_opt::install_agility_sdk(&home_bg, &[exe_bg], false);
        }
        if auto_backup {
            let _ = saves::auto_backup_before_launch(&home_bg, &ver_id_bg, &sb_bg, &ver_name_bg);
        }
        let health = windows_opt::get_system_health(&home_bg, &[], false);
        health.nvidia_driver_version.or_else(|| {
            health
                .adapters
                .first()
                .map(|a| format!("{}:{}", a.vendor_name, a.name))
        })
    })
    .await
    .ok()
    .flatten();

    if let Some(drv) = drv_opt {
        let snapshot_opt = {
            let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = cfg.versions.iter_mut().find(|v| v.id == version_id)
                && !v.drivers_seen.iter().any(|d| d == &drv)
            {
                v.drivers_seen.push(drv);
                Some(cfg.clone())
            } else {
                None
            }
        };
        if let Some(to_save) = snapshot_opt {
            let home_save = home.clone();
            let _ = tokio::task::spawn_blocking(move || save_config(&home_save, &to_save)).await;
        }
    }
    let ts = now_epoch_secs();
    let task_id = format!("run-{ts}");
    let prefix = if diag_mode { "run-diag" } else { "run" };
    let log_path = PathBuf::from(&sandbox.logs_dir).join(format!("{prefix}-{ts}.log"));

    let resp = StartTaskResponse {
        task_id: task_id.clone(),
        warnings: inv.warnings.clone(),
        log_path: Some(log_path.to_string_lossy().into_owned()),
        exe_path: inv.exe_path.clone(),
        args: inv.args.clone(),
        env_keys: inv.env.keys().cloned().collect(),
    };

    let manager = state.process.clone();
    let app_for_task = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = run_invocation(
            app_for_task,
            manager,
            task_id,
            "run".into(),
            inv,
            Some(log_path),
            None,
            true,
        )
        .await;
    });

    if let Some(win) = app.get_webview_window("main") {
        match window_action {
            LaunchWindowAction::Minimize => {
                let _ = win.minimize();
            }
            LaunchWindowAction::CloseUi => {
                let _ = win.hide();
            }
            LaunchWindowAction::Stay => {}
        }
    }

    Ok(resp)
}

#[tauri::command]
fn cancel_active_task(state: State<'_, AppState>) -> Result<bool, String> {
    state.process.cancel_active()
}

fn collect_logs_in_dir(dir: &Path, items: &mut Vec<LogFileItem>, seen: &mut BTreeSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")) {
            let path_str = p.to_string_lossy().into_owned();
            if !seen.insert(path_str.clone()) {
                continue;
            }
            let meta = entry.metadata().ok();
            let size_bytes = meta.as_ref().map_or(0, fs::Metadata::len);
            let modified_epoch = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            items.push(LogFileItem {
                name: p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("run.log")
                    .to_owned(),
                path: path_str,
                size_bytes,
                modified_epoch,
            });
        }
    }
}

#[tauri::command]
async fn list_version_logs(
    state: State<'_, AppState>,
    version_id: Option<String>,
) -> Result<Vec<LogFileItem>, String> {
    let (sb_base, cfg) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        (effective_sandbox_home(&state.home, &cfg), cfg)
    };

    tokio::task::spawn_blocking(move || {
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();

        if let Some(vid) = version_id.as_deref()
            && let Some(ver) = cfg.versions.iter().find(|v| v.id == vid)
        {
            collect_logs_in_dir(&sandbox_logs_dir(&sb_base, ver), &mut items, &mut seen);
            collect_logs_in_dir(&Path::new(&ver.root_dir).join("logs"), &mut items, &mut seen);
            collect_logs_in_dir(Path::new(&ver.root_dir), &mut items, &mut seen);
        } else {
            for ver in &cfg.versions {
                collect_logs_in_dir(&sandbox_logs_dir(&sb_base, ver), &mut items, &mut seen);
            }
        }

        items.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));
        Ok(items)
    })
    .await
    .map_err(|e| format!("Error listando logs: {e}"))?
}

#[tauri::command]
async fn analyze_log(path: String) -> Result<LogSummary, String> {
    tokio::task::spawn_blocking(move || parse_log_file(Path::new(path.trim())))
        .await
        .map_err(|e| format!("Error analizando log: {e}"))?
}

#[tauri::command]
async fn save_hashes_file(path: String, hashes: Vec<String>) -> Result<usize, String> {
    tokio::task::spawn_blocking(move || {
        let target = Path::new(path.trim());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando carpeta {}: {e}", parent.display()))?;
        }
        let unique: BTreeSet<String> = hashes
            .into_iter()
            .map(|h| h.trim().to_owned())
            .filter(|h| !h.is_empty())
            .collect();
        let count = unique.len();
        let mut content = unique.into_iter().collect::<Vec<_>>().join("\n");
        if !content.is_empty() {
            content.push('\n');
        }
        fs::write(target, content.as_bytes())
            .map_err(|e| format!("Error guardando {}: {e}", target.display()))?;
        Ok(count)
    })
    .await
    .map_err(|e| format!("Error guardando hashes: {e}"))?
}

#[tauri::command]
async fn export_version_zip(
    state: State<'_, AppState>,
    version_id: String,
    dest_zip: String,
    include_pdb: bool,
    diag_dred_mode: String,
) -> Result<u64, String> {
    let version = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?
    };

    tokio::task::spawn_blocking(move || {
        packager::export_portable_zip(&version, Path::new(&dest_zip), include_pdb, &diag_dred_mode)
    })
    .await
    .map_err(|e| format!("Error exportando ZIP: {e}"))?
}

#[tauri::command]
fn open_folder_in_explorer(path: String) -> Result<(), String> {
    let target = Path::new(path.trim());
    if !target.exists() {
        return Err(format!("No existe la ruta {}", target.display()));
    }
    std::process::Command::new("explorer.exe")
        .arg(target)
        .spawn()
        .map_err(|e| format!("No se pudo abrir el explorador: {e}"))?;
    Ok(())
}

#[tauri::command]
fn restore_launcher_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[tauri::command]
async fn set_accent_theme(state: State<'_, AppState>, theme: String) -> Result<LauncherConfig, String> {
    let clean = match theme.as_str() {
        "emerald" | "amber" | "crimson" | "indigo" => theme,
        _ => "indigo".into(),
    };
    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.accent_theme = clean;
        cfg.clone()
    };
    let home = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home, &to_save))
        .await
        .map_err(|e| format!("Error guardando tema: {e}"))??;
    Ok(snapshot)
}

#[tauri::command]
async fn set_game_cover(
    state: State<'_, AppState>,
    game_id: String,
    image_path: Option<String>,
) -> Result<LauncherConfig, String> {
    let home = state.home.clone();
    let gid = game_id.clone();
    let stored = tokio::task::spawn_blocking(move || -> Result<Option<String>, String> {
        match image_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(p) => Ok(Some(save_game_cover(&home, &gid, Path::new(p))?)),
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("Error guardando portada: {e}"))??;

    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let Some(g) = cfg.games.iter_mut().find(|g| g.id == game_id) else {
            return Err(format!("Juego no encontrado: {game_id}"));
        };
        g.cover_path = stored;
        cfg.clone()
    };
    let home2 = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home2, &to_save))
        .await
        .map_err(|e| format!("Error guardando portada: {e}"))??;
    Ok(snapshot)
}

#[tauri::command]
async fn get_game_cover_data(cover_path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || read_cover_data_url(&cover_path))
        .await
        .map_err(|e| format!("Error cargando portada: {e}"))?
}

#[tauri::command]
async fn discover_local_builds(state: State<'_, AppState>) -> Result<LocalDiscoveryResult, String> {
    let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    tokio::task::spawn_blocking(move || discover_local_candidates(&cfg))
        .await
        .map_err(|e| format!("Error escaneando el equipo: {e}"))
}

#[tauri::command]
async fn export_shader_cache(
    state: State<'_, AppState>,
    version_id: String,
    dest_zip: String,
) -> Result<u64, String> {
    let (sb_base, ver, gid) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (
            effective_sandbox_home(&state.home, &cfg),
            ver,
            cfg.selected_game_id.clone(),
        )
    };
    tokio::task::spawn_blocking(move || {
        let sb = sandbox_paths_fast(&sb_base, &ver, gid.as_deref())?;
        packager::export_shader_cache_zip(&sb, &ver.name, Path::new(&dest_zip))
    })
    .await
    .map_err(|e| format!("Error exportando cache: {e}"))?
}

#[tauri::command]
async fn import_shader_cache(
    state: State<'_, AppState>,
    version_id: String,
    src_zip: String,
) -> Result<usize, String> {
    let (sb_base, ver, gid) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (
            effective_sandbox_home(&state.home, &cfg),
            ver,
            cfg.selected_game_id.clone(),
        )
    };
    let count = tokio::task::spawn_blocking(move || {
        let sb = sandbox_paths_fast(&sb_base, &ver, gid.as_deref())?;
        packager::import_shader_cache_zip(Path::new(&src_zip), &sb)
    })
    .await
    .map_err(|e| format!("Error importando cache: {e}"))??;
    state.invalidate_size_cache();
    Ok(count)
}

#[tauri::command]
async fn backup_version_saves(
    state: State<'_, AppState>,
    version_id: String,
    dest_zip: String,
) -> Result<u64, String> {
    let (sb_base, ver, gid) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (
            effective_sandbox_home(&state.home, &cfg),
            ver,
            cfg.selected_game_id.clone(),
        )
    };
    tokio::task::spawn_blocking(move || {
        let sb = sandbox_paths_fast(&sb_base, &ver, gid.as_deref())?;
        saves::export_verified_saves_zip(&sb, &ver.name, Path::new(&dest_zip))
    })
    .await
    .map_err(|e| format!("Error respaldando partidas: {e}"))?
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ShaderCacheStats {
    pub shader_cache_files: u64,
    pub known_shaders_kb: u64,
    pub captured_pipelines_count: u64,
    pub has_host_pipelines: bool,
}

#[tauri::command]
async fn relocate_version(
    state: State<'_, AppState>,
    version_id: String,
    path: String,
) -> Result<LauncherConfig, String> {
    let home = state.home.clone();
    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let target = PathBuf::from(path.trim());

    let updated_cfg = tokio::task::spawn_blocking(move || -> Result<LauncherConfig, String> {
        relocate_version_entry(&mut cfg, &version_id, &target)?;
        save_config(&home, &cfg)?;
        Ok(cfg)
    })
    .await
    .map_err(|e| format!("Error reubicando version: {e}"))??;

    let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
    *guard = updated_cfg.clone();
    state.invalidate_size_cache();
    Ok(updated_cfg)
}

#[tauri::command]
async fn inspect_version_script_preset(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<Option<ScriptPresetPreview>, String> {
    let root_dir = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.versions
            .iter()
            .find(|v| v.id == version_id)
            .map(|v| v.root_dir.clone())
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?
    };
    tokio::task::spawn_blocking(move || detect_script_preset(Path::new(&root_dir)))
        .await
        .map_err(|e| format!("Error leyendo scripts locales: {e}"))
}

#[tauri::command]
async fn get_shader_cache_stats(
    state: State<'_, AppState>,
    version_id: String,
    game_id: Option<String>,
) -> Result<ShaderCacheStats, String> {
    let (sb_base, ver) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (effective_sandbox_home(&state.home, &cfg), ver)
    };

    tokio::task::spawn_blocking(move || {
        let sb = sandbox_paths_fast(&sb_base, &ver, game_id.as_deref())?;
        let cache = Path::new(&sb.cache_dir);
        let shader_dir = cache.join("shaders");
        let shader_cache_files = fs::read_dir(&shader_dir)
            .map(|entries| {
                entries
                    .flatten()
                    .take(100_000)
                    .filter(|e| e.path().is_file())
                    .count() as u64
            })
            .unwrap_or(0);
        let known_shaders_kb = fs::metadata(cache.join("known-shaders.bin"))
            .or_else(|_| fs::metadata(cache.join("pipelines").join("known-shaders.bin")))
            .map(|m| m.len() / 1024)
            .unwrap_or(0);

        Ok(ShaderCacheStats {
            shader_cache_files,
            known_shaders_kb,
            captured_pipelines_count: sb.captured_pipelines_count,
            has_host_pipelines: sb.has_host_pipelines,
        })
    })
    .await
    .map_err(|e| format!("Error leyendo estadisticas de shaders: {e}"))?
}

#[tauri::command]
async fn open_crash_log(
    state: State<'_, AppState>,
    version_id: String,
    game_id: Option<String>,
    crash_ref: String,
) -> Result<(), String> {
    let (sb_base, ver) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (effective_sandbox_home(&state.home, &cfg), ver)
    };

    let resolved = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        let sb = sandbox_paths_fast(&sb_base, &ver, game_id.as_deref())?;
        packager::resolve_sandbox_crash_file(Path::new(&sb.data_dir), &crash_ref)
            .ok_or_else(|| format!("No se encontro el informe {crash_ref} en el sandbox de datos."))
    })
    .await
    .map_err(|e| format!("Error buscando crash log: {e}"))??;

    std::process::Command::new("notepad.exe")
        .arg(&resolved)
        .spawn()
        .or_else(|_| std::process::Command::new("explorer.exe").arg(&resolved).spawn())
        .map_err(|e| format!("No se pudo abrir el informe: {e}"))?;
    Ok(())
}

#[tauri::command]
async fn export_diagnostic_bundle(
    state: State<'_, AppState>,
    version_id: String,
    game_id: Option<String>,
    log_path: String,
    dest_zip: String,
) -> Result<u64, String> {
    let (home, sb_base, ver) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (
            state.home.clone(),
            effective_sandbox_home(&state.home, &cfg),
            ver,
        )
    };
    let _ = home;

    tokio::task::spawn_blocking(move || {
        let lp = PathBuf::from(log_path.trim());
        let summary = parse_log_file(&lp)?;
        let sb = sandbox_paths_fast(&sb_base, &ver, game_id.as_deref()).ok();
        let hardware = probe_hardware();
        packager::export_diagnostic_bundle_zip(
            &ver,
            sb.as_ref(),
            &hardware,
            &lp,
            &summary,
            Path::new(&dest_zip),
        )
    })
    .await
    .map_err(|e| format!("Error exportando paquete diagnostico: {e}"))?
}

fn collect_version_exes(cfg: &LauncherConfig, version_id: Option<&str>) -> (Vec<String>, bool) {
    let mut exes = Vec::new();
    let mut gpu_cmd = false;
    let pick = version_id.and_then(|vid| cfg.versions.iter().find(|v| v.id == vid));
    let list: Vec<&VersionEntry> = match pick {
        Some(v) => vec![v],
        None => cfg.versions.iter().collect(),
    };
    for v in list {
        if !v.release_exe.trim().is_empty() {
            exes.push(v.release_exe.clone());
        }
        if let Some(d) = &v.diag_exe
            && !d.trim().is_empty()
        {
            exes.push(d.clone());
        }
        if v.capabilities.supports_gpu_cmd == Some(true) {
            gpu_cmd = true;
        }
    }
    (exes, gpu_cmd)
}

#[tauri::command]
async fn get_system_health(
    state: State<'_, AppState>,
    version_id: Option<String>,
) -> Result<SystemHealthReport, String> {
    let home = state.home.clone();
    let (exes, supports_gpu) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let vid = version_id
            .as_deref()
            .or(cfg.selected_version_id.as_deref());
        collect_version_exes(&cfg, vid)
    };
    tokio::task::spawn_blocking(move || {
        windows_opt::get_system_health(&home, &exes, supports_gpu)
    })
    .await
    .map_err(|e| format!("Error analizando estado del sistema: {e}"))
}

#[tauri::command]
async fn apply_windows_action(
    state: State<'_, AppState>,
    version_id: Option<String>,
    action: String,
) -> Result<ActionOutcome, String> {
    let home = state.home.clone();
    let exes = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let vid = version_id
            .as_deref()
            .or(cfg.selected_version_id.as_deref());
        collect_version_exes(&cfg, vid).0
    };
    tokio::task::spawn_blocking(move || match action.as_str() {
        "smooth_on" => windows_opt::set_smooth_motion(&exes, true),
        "smooth_off" => windows_opt::set_smooth_motion(&exes, false),
        "rebar_on" => windows_opt::set_nvidia_rebar(&exes, true),
        "rebar_off" => windows_opt::set_nvidia_rebar(&exes, false),
        "power_high" => windows_opt::set_high_performance_power(),
        "gpu_pref" => windows_opt::set_windows_gpu_preference(&exes),
        "pagefile_safe" => windows_opt::set_pagefile_recommended(24576, 36864),
        "agility_install" => windows_opt::install_agility_sdk(&home, &exes, true),
        "reboot_uefi" => windows_opt::reboot_to_uefi_firmware(),
        other => ActionOutcome {
            ok: false,
            message: format!("Acción desconocida: {other}"),
            needs_reboot: false,
            used_uac: false,
        },
    })
    .await
    .map_err(|e| format!("Error ejecutando acción Windows: {e}"))
}

#[tauri::command]
async fn get_vram_snapshot() -> Result<VramSnapshot, String> {
    tokio::task::spawn_blocking(vram_monitor::take_vram_snapshot)
        .await
        .map_err(|e| format!("Error midiendo VRAM por proceso: {e}"))
}

#[tauri::command]
async fn close_vram_process(pid: u32) -> Result<CloseProcessResult, String> {
    tokio::task::spawn_blocking(move || vram_monitor::close_vram_consumer(pid))
        .await
        .map_err(|e| format!("Error cerrando proceso: {e}"))
}

#[tauri::command]
fn get_active_task_status(state: State<'_, AppState>) -> ActiveTaskStatus {
    state.process.active_status()
}

#[tauri::command]
async fn list_disk_volumes() -> Result<Vec<DiskVolumeInfo>, String> {
    tokio::task::spawn_blocking(storage::list_disk_volumes)
        .await
        .map_err(|e| format!("Error listando discos: {e}"))
}

#[tauri::command]
async fn check_game_dump_integrity(
    game_dir: String,
    game_exe: Option<String>,
) -> Result<GameIntegrityReport, String> {
    tokio::task::spawn_blocking(move || {
        storage::check_game_integrity(&game_dir, game_exe.as_deref())
    })
    .await
    .map_err(|e| format!("Error comprobando integridad del juego: {e}"))
}

#[tauri::command]
async fn migrate_sandboxes_location(
    state: State<'_, AppState>,
    dest_dir: String,
) -> Result<StorageMigrationResult, String> {
    if state.process.is_busy() {
        return Err("Detén el juego o precalentamiento antes de mover cachés y partidas.".into());
    }
    let clean_dest = dest_dir.trim();
    if clean_dest.is_empty() {
        return Err("Debes seleccionar una carpeta de destino válida.".into());
    }
    let (home, cur_base, mut cfg_clone) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
        (state.home.clone(), effective_sandbox_home(&state.home, &cfg), cfg)
    };
    let dest_path = PathBuf::from(clean_dest);
    let dest_clone = dest_path.clone();

    let migration_res = tokio::task::spawn_blocking(move || -> Result<StorageMigrationResult, String> {
        let mut total_files = 0usize;
        let mut total_bytes = 0u64;
        for sub in ["sandboxes", "shared-caches", "shared-data"] {
            let src = cur_base.join(sub);
            if src.exists() {
                let r = storage::migrate_directory_safe(&src, &dest_clone.join(sub), true)?;
                total_files += r.files_copied;
                total_bytes = total_bytes.saturating_add(r.bytes_copied);
            }
        }
        Ok(StorageMigrationResult {
            files_copied: total_files,
            bytes_copied: total_bytes,
            dest_path: dest_clone.to_string_lossy().into_owned(),
        })
    })
    .await
    .map_err(|e| format!("Error migrando almacenamiento: {e}"))??;

    cfg_clone.sandbox_root_override = if dest_path == home {
        None
    } else {
        Some(dest_path.to_string_lossy().into_owned())
    };
    let save_cfg = cfg_clone.clone();
    let home_save = home.clone();
    tokio::task::spawn_blocking(move || save_config(&home_save, &save_cfg))
        .await
        .map_err(|e| format!("Error guardando ruta de almacenamiento: {e}"))??;
    {
        let mut guard = state.config.lock().unwrap_or_else(|e| e.into_inner());
        *guard = cfg_clone;
    }
    state.invalidate_size_cache();
    Ok(migration_res)
}

#[tauri::command]
async fn list_save_backups(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<Vec<SaveBackupInfo>, String> {
    let home = state.home.clone();
    tokio::task::spawn_blocking(move || saves::list_save_backups(&home, &version_id))
        .await
        .map_err(|e| format!("Error listando backups: {e}"))
}

#[tauri::command]
async fn restore_save_backup(
    state: State<'_, AppState>,
    version_id: String,
    zip_path: String,
) -> Result<SaveRestoreResult, String> {
    let (home, sb_base, ver, gid) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        (
            state.home.clone(),
            effective_sandbox_home(&state.home, &cfg),
            ver,
            cfg.selected_game_id.clone(),
        )
    };
    tokio::task::spawn_blocking(move || {
        let sb = sandbox_paths_fast(&sb_base, &ver, gid.as_deref())?;
        saves::import_verified_saves_zip(&home, &ver.id, &sb, &ver.name, Path::new(&zip_path))
    })
    .await
    .map_err(|e| format!("Error restaurando partida: {e}"))?
}

#[tauri::command]
fn export_profile_share_code(version: VersionEntry) -> Result<String, String> {
    encode_share_code(&version)
}

#[tauri::command]
fn preview_profile_share_code(
    code: String,
    current_version: VersionEntry,
) -> Result<ProfileSharePreview, String> {
    decode_share_code(&code, &current_version)
}

#[tauri::command]
async fn update_launcher_preferences(
    state: State<'_, AppState>,
    auto_warm_after_run: bool,
    auto_backup_saves: bool,
) -> Result<LauncherConfig, String> {
    let snapshot = {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.auto_warm_after_run = auto_warm_after_run;
        cfg.auto_backup_saves = auto_backup_saves;
        cfg.clone()
    };
    let home = state.home.clone();
    let to_save = snapshot.clone();
    tokio::task::spawn_blocking(move || save_config(&home, &to_save))
        .await
        .map_err(|e| format!("Error guardando preferencias: {e}"))??;
    Ok(snapshot)
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Mostrar Xen", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Xen")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && let Some(win) = tray.app_handle().get_webview_window("main")
            {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let _ = builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let home = launcher_home_dir().expect("No se pudo determinar la carpeta de datos de Xen");
    let mut cfg = load_config(&home).unwrap_or_default();

    let mut refreshed = false;
    for v in &mut cfg.versions {
        let exe = Path::new(&v.release_exe);
        if exe.is_file()
            && (v.capabilities.supports_shaders_cmd.is_none()
                || v.capabilities.supports_gpu_cmd.is_none()
                || v.icon_data_url.is_none())
        {
            v.capabilities = probe_cli_capabilities(exe);
            if v.icon_data_url.is_none() {
                v.icon_data_url = extract_exe_icon_data_url(exe);
            }
            refreshed = true;
        }
    }
    if refreshed {
        let _ = save_config(&home, &cfg);
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            home,
            config: Mutex::new(cfg),
            process: ProcessManager::default(),
            size_cache: Mutex::new(HashMap::new()),
        })
        .setup(|app| {
            let _ = setup_tray(app);
            if let Some(win) = app.get_webview_window("main") {
                style_native_window(&win);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            refresh_hardware,
            get_sandbox_info,
            scan_game_exes,
            upsert_game,
            remove_game,
            set_active_selection,
            import_victory_version,
            remove_version,
            reprobe_version,
            update_version_config,
            preview_env_warnings,
            start_warm_shaders,
            start_run_game,
            cancel_active_task,
            list_version_logs,
            analyze_log,
            save_hashes_file,
            export_version_zip,
            open_folder_in_explorer,
            restore_launcher_window,
            set_accent_theme,
            set_game_cover,
            get_game_cover_data,
            discover_local_builds,
            export_shader_cache,
            import_shader_cache,
            backup_version_saves,
            relocate_version,
            inspect_version_script_preset,
            get_shader_cache_stats,
            open_crash_log,
            export_diagnostic_bundle,
            get_system_health,
            apply_windows_action,
            get_vram_snapshot,
            close_vram_process,
            get_active_task_status,
            list_disk_volumes,
            check_game_dump_integrity,
            migrate_sandboxes_location,
            list_save_backups,
            restore_save_backup,
            export_profile_share_code,
            preview_profile_share_code,
            update_launcher_preferences,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Xen");
}

#[cfg(test)]
mod tests {
    use super::*;
    use presets::WarmRequest;

    #[test]
    fn probes_real_victory_binary_in_native_mode_if_present() {
        let exe = Path::new(r"H:\GTAVI\victory-fork-main\target\release\victory.exe");
        if !exe.is_file() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let game_dir = tempfile::tempdir().unwrap();
        let mut cfg = LauncherConfig::default();

        let ver = import_version(home.path(), &mut cfg, exe, Some("Local v3".into())).unwrap();
        assert_eq!(ver.profile_mode, ProfileMode::Native);
        assert!(!ver.share_data_dir);
        assert!(ver.capabilities.supports_translate);
        assert!(ver.capabilities.supports_warm);
        assert!(ver.capabilities.supports_precompile);
        assert!(ver.capabilities.supports_no_gpu);
        assert!(ver.capabilities.supports_jobs);
        assert!(ver.capabilities.supports_run_execute);
        assert!(ver.capabilities.supports_console_model);
        assert!(ver.capabilities.supports_strict);

        let sb = store::sandbox_paths_for(home.path(), &ver, Some("gta")).unwrap();
        let game = GameEntry {
            id: "gta".into(),
            name: "Americas".into(),
            game_dir: game_dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        let inv = build_translate_invocation(&ver, Some(&game), &sb, &WarmRequest::default()).unwrap();
        assert!(!inv.env.contains_key("VICTORY_CARD_BUFFERS_MB"));
        assert!(!inv.env.contains_key("VICTORY_D3D12_DRED"));
        assert_eq!(inv.env.get("VICTORY_CACHE_DIR"), Some(&sb.cache_dir));
    }

    #[test]
    fn analyzes_real_rtx3060_log_if_present() {
        let log = Path::new(
            r"C:\Users\jordi\.gemini\antigravity\brain\4afab8de-3647-46ea-b97d-3531a0003cba\.user_uploaded\media_1795661369045_34a8995e.log",
        );
        if !log.is_file() {
            return;
        }
        let summary = parse_log_file(log).unwrap();
        assert!(summary.total_lines > 100);
        assert!(!summary.samples.is_empty());
        assert!(summary.peak_vram_used_mb > 0);
        assert!(!summary.shader_hashes_to_warm.is_empty());
    }

    #[test]
    fn analyzes_real_crash_16gb_log_if_present() {
        let log = Path::new(
            r"C:\Users\jordi\.gemini\antigravity\brain\4afab8de-3647-46ea-b97d-3531a0003cba\.user_uploaded\media_1795732149119_865e3ba9.log",
        );
        if !log.is_file() {
            return;
        }
        let summary = parse_log_file(log).unwrap();
        assert!(summary.crash_detected);
        assert!(summary.crash_log_path.is_some());
        assert_eq!(summary.peak_ram_load_percent, Some(93));
        assert!(summary.min_free_ram_mb > 0 && summary.min_free_ram_mb < 1500);
        assert_eq!(summary.non_warmable_shader_count, 4);
        assert!(summary.shader_hashes_to_warm.is_empty());
        assert!(summary.gameplay_avg_fps > 0.0 && summary.gameplay_avg_fps < summary.avg_fps);
        assert!(!summary.engine_warnings.is_empty());
    }
}
