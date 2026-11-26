mod hardware;
mod icons;
mod log_parser;
mod packager;
mod presets;
mod process;
mod store;
mod versions;

use hardware::{HardwareInfo, probe_hardware};
use icons::{extract_exe_icon_data_url, read_cover_data_url, save_game_cover, style_native_window};
use log_parser::{LogSummary, parse_log_file};
use presets::{
    HardwarePreset, WarmRequest, build_run_invocation, build_translate_invocation, builtin_presets,
    effective_tuning_env, validate_env_warnings,
};
use process::{ProcessManager, run_invocation};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use store::{
    GameEntry, LaunchWindowAction, LauncherConfig, ProfileMode, SandboxPaths, VersionEntry,
    VersionSourceKind, detect_game_exes, is_inside_victory_repo, launcher_home_dir, load_config,
    now_epoch_secs, sandbox_paths_for, save_config,
};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};
use versions::{
    LocalDiscoveryResult, discover_local_candidates, import_version, probe_cli_capabilities,
    sanitize_id,
};

pub struct AppState {
    pub home: PathBuf,
    pub config: Mutex<LauncherConfig>,
    pub process: ProcessManager,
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
fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapState, String> {
    let cfg = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(BootstrapState {
        home_dir: state.home.to_string_lossy().into_owned(),
        config: cfg,
        hardware: probe_hardware(),
        presets: builtin_presets(),
        is_busy: state.process.is_busy(),
    })
}

#[tauri::command]
fn refresh_hardware() -> HardwareInfo {
    probe_hardware()
}

#[tauri::command]
fn get_sandbox_info(
    state: State<'_, AppState>,
    version_id: String,
    game_id: Option<String>,
) -> Result<SandboxPaths, String> {
    let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    let version = cfg
        .versions
        .iter()
        .find(|v| v.id == version_id)
        .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
    sandbox_paths_for(&state.home, version, game_id.as_deref())
}

#[tauri::command]
fn scan_game_exes(game_dir: String) -> Result<ScanGameResult, String> {
    let dir = Path::new(game_dir.trim());
    if !dir.is_dir() {
        return Err(format!("No existe la carpeta del juego: {}", dir.display()));
    }
    Ok(ScanGameResult {
        exes: detect_game_exes(dir),
        inside_victory_repo: is_inside_victory_repo(dir),
    })
}

#[tauri::command]
fn upsert_game(state: State<'_, AppState>, mut game: GameEntry) -> Result<LauncherConfig, String> {
    game.name = game.name.trim().to_owned();
    game.game_dir = game.game_dir.trim().to_owned();
    if game.name.is_empty() {
        return Err("El nombre del juego no puede estar vacio".into());
    }
    if game.game_dir.is_empty() || !Path::new(&game.game_dir).is_dir() {
        return Err("Debes seleccionar una carpeta de juego valida".into());
    }
    if is_inside_victory_repo(Path::new(&game.game_dir)) {
        return Err("La carpeta del juego no puede estar dentro de un repositorio Victory (.victory-root)".into());
    }
    if game.console_model.trim().is_empty() {
        game.console_model = "series-x".into();
    }

    if game.icon_data_url.is_none()
        && let Some(exe) = &game.game_exe
    {
        game.icon_data_url = extract_exe_icon_data_url(Path::new(exe));
    }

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

    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn remove_game(state: State<'_, AppState>, game_id: String) -> Result<LauncherConfig, String> {
    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    cfg.games.retain(|g| g.id != game_id);
    if cfg.selected_game_id.as_deref() == Some(&game_id) {
        cfg.selected_game_id = cfg.games.first().map(|g| g.id.clone());
    }
    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn set_active_selection(
    state: State<'_, AppState>,
    game_id: Option<String>,
    version_id: Option<String>,
    on_game_launch: LaunchWindowAction,
) -> Result<LauncherConfig, String> {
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
    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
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
fn remove_version(
    state: State<'_, AppState>,
    version_id: String,
    delete_sandbox: bool,
) -> Result<LauncherConfig, String> {
    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pos) = cfg.versions.iter().position(|v| v.id == version_id) else {
        return Err(format!("Version no encontrada: {version_id}"));
    };
    let removed = cfg.versions.remove(pos);

    if matches!(removed.source_kind, VersionSourceKind::ImportedZip) {
        let ver_dir = state.home.join("versions").join(&removed.id);
        if ver_dir.is_dir() {
            let _ = fs::remove_dir_all(ver_dir);
        }
    }
    if delete_sandbox {
        let sb_dir = state.home.join("sandboxes").join(&removed.id);
        if sb_dir.is_dir() {
            let _ = fs::remove_dir_all(sb_dir);
        }
    }
    if cfg.selected_version_id.as_deref() == Some(&removed.id) {
        cfg.selected_version_id = cfg.versions.first().map(|v| v.id.clone());
    }
    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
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
        let caps = probe_cli_capabilities(exe);
        let sha = versions::file_sha256_short(exe).unwrap_or(target.sha256);
        let has_toml = Path::new(&target.root_dir).join("victory.toml").is_file();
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
fn update_version_config(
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

    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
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

    let (version, game, sandbox) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let version = cfg
            .versions
            .iter()
            .find(|v| v.id == req.version_id)
            .cloned()
            .ok_or_else(|| "Debes seleccionar una version de Victory".to_owned())?;
        let gid = req.game_id.as_deref().or(cfg.selected_game_id.as_deref());
        let game = gid.and_then(|id| cfg.games.iter().find(|g| g.id == id).cloned());
        let sandbox = sandbox_paths_for(&state.home, &version, gid)?;
        (version, game, sandbox)
    };

    let inv = build_translate_invocation(&version, game.as_ref(), &sandbox, &req)?;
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

    let (version, game, sandbox, window_action) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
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
        let sandbox = sandbox_paths_for(&state.home, &version, Some(&game.id))?;
        (version, game, sandbox, cfg.on_game_launch.clone())
    };

    let inv = build_run_invocation(&version, &game, &sandbox, diag_mode)?;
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
fn list_version_logs(
    state: State<'_, AppState>,
    version_id: Option<String>,
) -> Result<Vec<LogFileItem>, String> {
    let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();

    if let Some(vid) = version_id.as_deref()
        && let Some(ver) = cfg.versions.iter().find(|v| v.id == vid)
    {
        if let Ok(sb) = sandbox_paths_for(&state.home, ver, cfg.selected_game_id.as_deref()) {
            collect_logs_in_dir(Path::new(&sb.logs_dir), &mut items, &mut seen);
        }
        collect_logs_in_dir(&Path::new(&ver.root_dir).join("logs"), &mut items, &mut seen);
        collect_logs_in_dir(Path::new(&ver.root_dir), &mut items, &mut seen);
    } else {
        for ver in &cfg.versions {
            let logs_dir = state.home.join("sandboxes").join(&ver.id).join("logs");
            collect_logs_in_dir(&logs_dir, &mut items, &mut seen);
        }
    }

    items.sort_by(|a, b| b.modified_epoch.cmp(&a.modified_epoch));
    Ok(items)
}

#[tauri::command]
fn analyze_log(path: String) -> Result<LogSummary, String> {
    parse_log_file(Path::new(path.trim()))
}

#[tauri::command]
fn save_hashes_file(path: String, hashes: Vec<String>) -> Result<usize, String> {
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
fn set_accent_theme(state: State<'_, AppState>, theme: String) -> Result<LauncherConfig, String> {
    let clean = match theme.as_str() {
        "emerald" | "amber" | "crimson" | "indigo" => theme,
        _ => "indigo".into(),
    };
    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    cfg.accent_theme = clean;
    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn set_game_cover(
    state: State<'_, AppState>,
    game_id: String,
    image_path: Option<String>,
) -> Result<LauncherConfig, String> {
    let stored = match image_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => Some(save_game_cover(&state.home, &game_id, Path::new(p))?),
        None => None,
    };
    let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
    let Some(g) = cfg.games.iter_mut().find(|g| g.id == game_id) else {
        return Err(format!("Juego no encontrado: {game_id}"));
    };
    g.cover_path = stored;
    save_config(&state.home, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn get_game_cover_data(cover_path: String) -> Result<String, String> {
    read_cover_data_url(&cover_path)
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
    let (ver, sb) = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .cloned()
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        let sb = sandbox_paths_for(&state.home, &ver, cfg.selected_game_id.as_deref())?;
        (ver, sb)
    };
    tokio::task::spawn_blocking(move || {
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
    let sb = {
        let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let ver = cfg
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .ok_or_else(|| format!("Version no encontrada: {version_id}"))?;
        sandbox_paths_for(&state.home, ver, cfg.selected_game_id.as_deref())?
    };
    tokio::task::spawn_blocking(move || packager::import_shader_cache_zip(Path::new(&src_zip), &sb))
        .await
        .map_err(|e| format!("Error importando cache: {e}"))?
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
            && (v.capabilities.supports_shaders_cmd.is_none() || v.icon_data_url.is_none())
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

        let sb = sandbox_paths_for(home.path(), &ver, Some("gta")).unwrap();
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
}
