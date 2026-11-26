use crate::store::{
    CliCapabilities, GameEntry, ProfileMode, SandboxPaths, VersionEntry, is_inside_victory_repo,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct HardwarePreset {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WarmRequest {
    pub version_id: String,
    pub game_id: Option<String>,
    pub mode: WarmMode,
    pub custom_hashes_file: Option<String>,
    pub precompile: bool,
    pub validate: bool,
    pub no_gpu: bool,
    pub host_wave: Option<u32>,
    pub view_limit: Option<u32>,
    pub jobs: Option<u32>,
    pub fast_shader_scan: bool,
}

impl Default for WarmRequest {
    fn default() -> Self {
        Self {
            version_id: String::new(),
            game_id: None,
            mode: WarmMode::All,
            custom_hashes_file: None,
            precompile: true,
            validate: false,
            no_gpu: false,
            host_wave: None,
            view_limit: None,
            jobs: None,
            fast_shader_scan: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WarmMode {
    All,
    HashesFile,
    WarmPipelines,
}

#[derive(Debug, Clone)]
pub struct BuiltInvocation {
    pub exe_path: String,
    pub working_dir: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub removed_env: Vec<String>,
    pub warnings: Vec<String>,
}

/// Safe v3 base flags proven beneficial without visual/CPU regressions.
fn common_tuned_env() -> BTreeMap<String, String> {
    [
        ("VICTORY_LEVELS_ON_DEMAND", "1"),
        ("VICTORY_GROUP_SYNC", "1"),
        ("VICTORY_SHADER_OPT", "63"),
        ("VICTORY_TEXTURE_BACK", "1"),
        ("VICTORY_FILLS_PLAIN", "1"),
        ("VICTORY_COPY_PLAIN", "1"),
        ("VICTORY_STEP_INDEX", "1"),
        ("VICTORY_LIGHT_REFRESH", "1"),
        ("VICTORY_ABSENT_ONCE", "1"),
        ("VICTORY_ABSENT_MS", "told"),
        ("VICTORY_INDIRECT_WINDOW", "1"),
        ("VICTORY_INDIRECT_GATHER", "1"),
        ("VICTORY_ASYNC_SUBMIT", "1"),
        ("VICTORY_QUEUE2", "1"),
        ("VICTORY_TEXTURE_NO_WAIT", "1"),
        ("VICTORY_JOIN_PARTS", "1"),
        ("VICTORY_MERGE_GAP", "64"),
        ("VICTORY_MERGE_RUNS", "4096"),
        ("VICTORY_BACK_OWN_VIEW", "1"),
        ("VICTORY_CARD_HASH_LEN", "1"),
        ("VICTORY_CARD_REHASH_RUNS", "1"),
        ("VICTORY_CARD_CHANGED_LIST", "1"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

fn cool_fox_base_env() -> BTreeMap<String, String> {
    [
        ("VICTORY_TEXTURE_NO_WAIT", "1"),
        ("VICTORY_RELAY", "2"),
        ("VICTORY_WIDE_BACK", "1"),
        ("VICTORY_CARD_REHASH_RUNS", "1"),
        ("VICTORY_JOIN_COPIES", "1"),
        ("VICTORY_INDIRECT_WINDOW", "1"),
        ("VICTORY_RELAY_COPY", "1"),
        ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_INDIRECT_BATCH", "2"),
        ("VICTORY_CARD_AWAKE", "1"),
        ("VICTORY_SHOW_AFTER", "1"),
        ("VICTORY_THIN", "1"),
        ("VICTORY_JOIN_PARTS", "8"),
        ("VICTORY_UPLOAD_AHEAD", "1"),
        ("VICTORY_LEVELS_ON_DEMAND", "1"),
        ("VICTORY_AMBIENT", "0.8"),
        ("VICTORY_AMBIENT_AIR", "1.5"),
        ("VICTORY_PIPELINE_BOOK", "1"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

pub fn builtin_presets() -> Vec<HardwarePreset> {
    let mut rtx3060_16gb = common_tuned_env();
    rtx3060_16gb.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1400".into());
    rtx3060_16gb.insert("VICTORY_CARD_BUFFERS_MB".into(), "896".into());
    rtx3060_16gb.insert("VICTORY_PIPELINE_WORKERS".into(), "3".into());

    let mut rtx4060_32gb = common_tuned_env();
    rtx4060_32gb.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1600".into());
    rtx4060_32gb.insert("VICTORY_CARD_BUFFERS_MB".into(), "896".into());

    let mut high_vram = common_tuned_env();
    high_vram.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "2400".into());
    high_vram.insert("VICTORY_CARD_BUFFERS_MB".into(), "1280".into());

    let mut amd_desktop = common_tuned_env();
    amd_desktop.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1600".into());
    amd_desktop.insert("VICTORY_CARD_BUFFERS_MB".into(), "896".into());

    let mut coolfox_8gb = cool_fox_base_env();
    coolfox_8gb.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1600".into());
    coolfox_8gb.insert("VICTORY_CARD_BUFFERS_MB".into(), "896".into());
    coolfox_8gb.insert("VICTORY_CARD_BUFFERS_MIN_MB".into(), "1".into());
    coolfox_8gb.insert("VICTORY_TEXTURE_BUDGET_MB".into(), "3400".into());
    coolfox_8gb.insert("VICTORY_MAP_THREADS".into(), "2".into());

    let mut coolfox_high = cool_fox_base_env();
    coolfox_high.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "2048".into());
    coolfox_high.insert("VICTORY_CARD_BUFFERS_MB".into(), "1280".into());
    coolfox_high.insert("VICTORY_CARD_BUFFERS_MIN_MB".into(), "1".into());
    coolfox_high.insert("VICTORY_MAP_THREADS".into(), "2".into());

    let mut xen_16gb_safe = cool_fox_base_env();
    xen_16gb_safe.insert("VICTORY_CARD_ROOM_FOR_TARGETS_MB".into(), "1500".into());
    xen_16gb_safe.insert("VICTORY_CARD_BUFFERS_MB".into(), "896".into());
    xen_16gb_safe.insert("VICTORY_CARD_BUFFERS_MIN_MB".into(), "1".into());
    xen_16gb_safe.insert("VICTORY_TEXTURE_BUDGET_MB".into(), "3200".into());
    xen_16gb_safe.insert("VICTORY_MAP_THREADS".into(), "1".into());
    xen_16gb_safe.insert("VICTORY_PIPELINE_WORKERS".into(), "3".into());

    vec![
        HardwarePreset {
            id: "rtx3060-8gb-16ram".into(),
            name: "RTX 8 GB + 16 GB RAM".into(),
            subtitle: "Margen seguro 1400/896 MB y 3 workers para no saturar SSD/RAM".into(),
            env: rtx3060_16gb,
        },
        HardwarePreset {
            id: "rtx4060-8gb".into(),
            name: "RTX 8 GB + 32+ GB RAM".into(),
            subtitle: "1600 MB targets + 896 MB card buffers y compilacion paralela completa".into(),
            env: rtx4060_32gb,
        },
        HardwarePreset {
            id: "high-vram".into(),
            name: "GPU 12+ GB VRAM".into(),
            subtitle: "Margen amplio para texturas sin eviction agresiva".into(),
            env: high_vram,
        },
        HardwarePreset {
            id: "amd-desktop".into(),
            name: "AMD Radeon".into(),
            subtitle: "Preset balanceado con Wave nativo".into(),
            env: amd_desktop,
        },
        HardwarePreset {
            id: "coolfox-8gb".into(),
            name: "cool_fox · Texturas 8 GB VRAM".into(),
            subtitle: "Activa relay, subida dedicada y luz ambiental con buffers acotados (896 MB)".into(),
            env: coolfox_8gb,
        },
        HardwarePreset {
            id: "coolfox-64gb".into(),
            name: "cool_fox · 32/64 GB RAM".into(),
            subtitle: "Flags pareto completos (THIN + RELAY=2 + AMBIENT) con margen amplio (1280 MB)".into(),
            env: coolfox_high,
        },
        HardwarePreset {
            id: "xen-16gb-safe".into(),
            name: "Xen · 16 GB RAM Anticolapso".into(),
            subtitle: "Base cool_fox con buffers acotados (640 MB) y 2 workers para evitar cierres OOM".into(),
            env: xen_16gb_safe,
        },
    ]
}

pub fn preset_env_by_id(id: &str) -> BTreeMap<String, String> {
    builtin_presets()
        .into_iter()
        .find(|p| p.id == id)
        .map(|p| p.env)
        .unwrap_or_default()
}

pub fn effective_tuning_env(version: &VersionEntry, diag_mode: bool) -> BTreeMap<String, String> {
    match version.profile_mode {
        // Strict stock fidelity: inject zero VICTORY_* tuning variables.
        ProfileMode::Native => BTreeMap::new(),
        ProfileMode::Preset => {
            let mut env = version
                .preset_id
                .as_deref()
                .map(preset_env_by_id)
                .unwrap_or_else(common_tuned_env);
            let preset_uses_min_mb = env.contains_key("VICTORY_CARD_BUFFERS_MIN_MB")
                || env.contains_key("XEN_CARD_BUFFERS_MIN_MB");
            for (k, v) in &version.custom_env {
                let key = k.trim();
                let val = v.trim();
                if key.is_empty() || val.is_empty() {
                    continue;
                }
                if preset_uses_min_mb
                    && (key == "VICTORY_CARD_BUFFERS_MIN_KB" || key == "XEN_CARD_BUFFERS_MIN_KB")
                {
                    continue;
                }
                env.insert(key.to_owned(), val.to_owned());
            }
            if diag_mode && !env.contains_key("VICTORY_D3D12_DRED") {
                env.insert("VICTORY_D3D12_DRED".into(), "faults".into());
            }
            env
        }
        ProfileMode::Custom => {
            let mut env: BTreeMap<String, String> = version
                .custom_env
                .iter()
                .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
                .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
                .collect();
            if diag_mode && !env.contains_key("VICTORY_D3D12_DRED") {
                env.insert("VICTORY_D3D12_DRED".into(), "faults".into());
            }
            env
        }
    }
}

/// Checks for combinations known from RTX 3060 logs to cause severe FPS/visual regressions.
pub fn validate_env_warnings(env: &BTreeMap<String, String>) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(ms) = env.get("VICTORY_PIPELINE_WAIT_MS").and_then(|v| v.parse::<u64>().ok())
        && ms < 200
    {
        warnings.push(format!(
            "VICTORY_PIPELINE_WAIT_MS={ms} es demasiado bajo: puede descartar miles de draws y hacer desaparecer geometria mientras se compilan PSOs (recomendado: omitir o >= 500)."
        ));
    }
    let get_opt = |suffix: &str| -> Option<&str> {
        env.get(&format!("XEN_{suffix}"))
            .or_else(|| env.get(&format!("VICTORY_{suffix}")))
            .map(String::as_str)
    };
    let card_mb = get_opt("CARD_BUFFERS_MB").and_then(|v| v.parse::<u64>().ok());
    let has_min_kb = get_opt("CARD_BUFFERS_MIN_KB").is_some();
    let has_min_mb = get_opt("CARD_BUFFERS_MIN_MB").is_some();
    if has_min_kb && has_min_mb {
        warnings.push(
            "Mezclar CARD_BUFFERS_MIN_KB con CARD_BUFFERS_MIN_MB crea comportamiento inconsistente; elimina MIN_KB si el preset ya protege buffers grandes con MIN_MB=1."
                .into(),
        );
    }
    if has_min_kb && card_mb.is_some_and(|mb| mb < 1024) {
        warnings.push(
            "CARD_BUFFERS_MIN_KB con CARD_BUFFERS_MB < 1024 expulsa buffers medianos/grandes a snapshots de CPU y puede hundir los FPS a < 5 en copy-back."
                .into(),
        );
    }
    if env.get("VICTORY_STAGING_POOL").is_some_and(|v| v == "0") {
        warnings.push(
            "VICTORY_STAGING_POOL=0 multiplica las asignaciones D3D12 en kernel y puede provocar picos altos en heap_textures."
                .into(),
        );
    }
    if env.get("VICTORY_BVH_NO_HIT").is_some_and(|v| v == "1") {
        warnings.push(
            "VICTORY_BVH_NO_HIT=1 desactiva impactos ray-tracing y oscurece la iluminacion indirecta."
                .into(),
        );
    }
    warnings
}

fn validate_paths_outside_repo(
    game: Option<&GameEntry>,
    sandbox: &SandboxPaths,
) -> Result<(), String> {
    if let Some(g) = game
        && !g.game_dir.trim().is_empty()
        && is_inside_victory_repo(Path::new(&g.game_dir))
    {
        return Err(format!(
            "La carpeta del juego ({}) esta dentro de un repositorio Xen/Victory (.xen-root / .victory-root), lo cual bloquea el motor por politica de assets.",
            g.game_dir
        ));
    }
    if is_inside_victory_repo(Path::new(&sandbox.cache_dir)) {
        return Err("cache_dir no puede estar dentro de un repositorio Victory".into());
    }
    if is_inside_victory_repo(Path::new(&sandbox.data_dir)) {
        return Err("data_dir no puede estar dentro de un repositorio Victory".into());
    }
    Ok(())
}

/// Builds the exact `victory translate` invocation using only flags actually supported
/// by `version.capabilities`, without forcing flags from other forks.
pub fn build_translate_invocation(
    version: &VersionEntry,
    game: Option<&GameEntry>,
    sandbox: &SandboxPaths,
    req: &WarmRequest,
) -> Result<BuiltInvocation, String> {
    let caps: &CliCapabilities = &version.capabilities;
    let has_shaders_sub = caps.supports_shaders_cmd == Some(true);
    let has_warm_sub = caps.supports_warm_cmd == Some(true);

    if !caps.supports_translate && !has_shaders_sub && !has_warm_sub {
        return Err(format!(
            "La version '{}' no expone comandos de precalentamiento.",
            version.name
        ));
    }

    validate_paths_outside_repo(game, sandbox)?;

    let mut env = effective_tuning_env(version, false);
    if version.profile_mode == ProfileMode::Native
        && Path::new(&version.release_exe)
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("xen-runtime"))
    {
        env.insert("XEN_PROFILE".into(), "native".into());
    }
    if !(version.profile_mode == ProfileMode::Native && version.preserve_native_toml && version.has_local_toml) {
        env.insert("VICTORY_CACHE_DIR".into(), sandbox.cache_dir.clone());
        env.insert("VICTORY_DATA_DIR".into(), sandbox.data_dir.clone());
        if let Some(g) = game
            && !g.game_dir.trim().is_empty()
        {
            env.insert("VICTORY_GAME_DIR".into(), g.game_dir.clone());
        }
    }

    let mut args = Vec::new();
    let mut append_paths = false;

    match req.mode {
        WarmMode::WarmPipelines => {
            if !has_warm_sub {
                return Err(format!(
                    "La version '{}' no expone el subcomando `warm`.",
                    version.name
                ));
            }
            args.push("warm".into());
            args.push("--used".into());
            if let Some(jobs) = req.jobs
                && jobs > 0
            {
                args.push("--jobs".into());
                args.push(jobs.to_string());
            }
        }
        WarmMode::All if has_shaders_sub => {
            args.push("shaders".into());
            if let Some(jobs) = req.jobs
                && jobs > 0
            {
                args.push("--jobs".into());
                args.push(jobs.to_string());
            }
            append_paths = req.fast_shader_scan;
        }
        WarmMode::All => {
            args.push("translate".into());
            if caps.supports_warm {
                args.push("--warm".into());
                args.push("all".into());
            } else if let Some(g) = game {
                args.push(g.game_dir.clone());
            }
            if req.precompile && caps.supports_precompile {
                args.push("--precompile".into());
            }
            if req.validate && caps.supports_validate {
                args.push("--validate".into());
            }
            if req.no_gpu && caps.supports_no_gpu {
                args.push("--no-gpu".into());
                if let Some(wave) = req.host_wave {
                    env.insert("VICTORY_HOST_WAVE".into(), wave.to_string());
                }
                if let Some(limit) = req.view_limit {
                    env.insert("VICTORY_VIEW_LIMIT".into(), limit.to_string());
                }
            }
            if let Some(jobs) = req.jobs
                && jobs > 0
                && caps.supports_jobs
            {
                args.push("--jobs".into());
                args.push(jobs.to_string());
            }
            append_paths = req.fast_shader_scan && caps.supports_translate_paths.unwrap_or(true);
        }
        WarmMode::HashesFile => {
            let path = req
                .custom_hashes_file
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Debes indicar un fichero de hashes para precalentar".to_owned())?;
            if !caps.supports_warm {
                return Err(format!(
                    "La version '{}' no soporta `--warm <fichero>`.",
                    version.name
                ));
            }
            args.push("translate".into());
            args.push("--warm".into());
            args.push(path.to_owned());
            if req.precompile && caps.supports_precompile {
                args.push("--precompile".into());
            }
            if req.validate && caps.supports_validate {
                args.push("--validate".into());
            }
            if req.no_gpu && caps.supports_no_gpu {
                args.push("--no-gpu".into());
                if let Some(wave) = req.host_wave {
                    env.insert("VICTORY_HOST_WAVE".into(), wave.to_string());
                }
                if let Some(limit) = req.view_limit {
                    env.insert("VICTORY_VIEW_LIMIT".into(), limit.to_string());
                }
            }
            if let Some(jobs) = req.jobs
                && jobs > 0
                && caps.supports_jobs
            {
                args.push("--jobs".into());
                args.push(jobs.to_string());
            }
            append_paths = req.fast_shader_scan && caps.supports_translate_paths.unwrap_or(true);
        }
    }

    if append_paths && let Some(g) = game {
        let targets = find_shader_target_files(g);
        if !targets.is_empty() {
            args.extend(targets);
        }
    }

    let warnings = validate_env_warnings(&env);
    Ok(BuiltInvocation {
        exe_path: version.release_exe.clone(),
        working_dir: version.root_dir.clone(),
        args,
        env,
        removed_env: Vec::new(),
        warnings,
    })
}

/// Selects likely shader containers (`*shader*.rpf`, `.fxc`/`.cso`/`.dxil`, and executables/DLLs)
/// inside `game_dir` so `translate --warm` skips tens of GBs of map/audio/texture packs (`.ttpf`, `levels.rpf`, etc.).
pub fn find_shader_target_files(game: &GameEntry) -> Vec<String> {
    use std::collections::BTreeSet;
    let mut picked = BTreeSet::new();
    let root = Path::new(game.game_dir.trim());
    if !root.is_dir() {
        return Vec::new();
    }

    if let Some(exe) = game.game_exe.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(exe);
        if p.is_file() {
            picked.insert(p.to_string_lossy().into_owned());
        }
    }

    let is_shader_named_file = |p: &Path| -> bool {
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            return false;
        };
        let lower = fname.to_ascii_lowercase();
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if matches!(ext.as_str(), "fxc" | "cso" | "dxil" | "spv" | "pso") {
            return true;
        }
        lower.contains("shader") && matches!(ext.as_str(), "rpf" | "bin" | "pak" | "dat")
    };

    let is_code_binary = |p: &Path| -> bool {
        let Ok(meta) = p.metadata() else {
            return false;
        };
        if meta.len() > 256 * 1024 * 1024 {
            return false;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            return false;
        };
        let lower = fname.to_ascii_lowercase();
        let is_noise = ["unins", "crash", "report", "redist", "setup", "vcredist"]
            .iter()
            .any(|needle| lower.contains(needle));
        if is_noise {
            return false;
        }
        lower.ends_with(".exe") || lower.ends_with(".dll")
    };

    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && (is_shader_named_file(&p) || is_code_binary(&p)) {
                picked.insert(p.to_string_lossy().into_owned());
            } else if p.is_dir() {
                let dname = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                if dname.contains("ttdb") || dname == "audio" || dname == "movies" {
                    continue;
                }
                if let Ok(sub) = std::fs::read_dir(&p) {
                    for s_entry in sub.flatten() {
                        let sp = s_entry.path();
                        if sp.is_file() && is_shader_named_file(&sp) {
                            picked.insert(sp.to_string_lossy().into_owned());
                        }
                    }
                }
            }
        }
    }

    picked.into_iter().collect()
}

pub fn build_run_invocation(
    version: &VersionEntry,
    game: &GameEntry,
    sandbox: &SandboxPaths,
    diag_mode: bool,
) -> Result<BuiltInvocation, String> {
    validate_paths_outside_repo(Some(game), sandbox)?;
    let exe_to_run = if diag_mode {
        version
            .diag_exe
            .clone()
            .unwrap_or_else(|| version.release_exe.clone())
    } else {
        version.release_exe.clone()
    };

    let game_exe = game
        .game_exe
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Debes seleccionar el ejecutable (.exe) del juego".to_owned())?;
    if !Path::new(game_exe).is_file() {
        return Err(format!("No existe el ejecutable del juego: {game_exe}"));
    }

    let mut env = effective_tuning_env(version, diag_mode);
    if version.profile_mode == ProfileMode::Native
        && Path::new(&exe_to_run)
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("xen-runtime"))
    {
        env.insert("XEN_PROFILE".into(), "native".into());
    }
    if !(version.profile_mode == ProfileMode::Native && version.preserve_native_toml && version.has_local_toml) {
        env.insert("VICTORY_CACHE_DIR".into(), sandbox.cache_dir.clone());
        env.insert("VICTORY_DATA_DIR".into(), sandbox.data_dir.clone());
        env.insert("VICTORY_GAME_DIR".into(), game.game_dir.clone());
    }

    let mut args = vec!["run".to_owned(), game_exe.to_owned()];
    if version.capabilities.supports_run_execute {
        args.push("--execute".into());
    }
    if game.strict && version.capabilities.supports_strict {
        args.push("--strict".into());
    }
    if version.capabilities.supports_console_model && !game.console_model.trim().is_empty() {
        args.push("--console".into());
        args.push(game.console_model.clone());
    }
    let extra: Vec<String> = split_cli_args(&game.extra_args);
    if !extra.is_empty() {
        args.push("--".into());
        args.extend(extra);
    }

    let warnings = validate_env_warnings(&env);
    Ok(BuiltInvocation {
        exe_path: exe_to_run,
        working_dir: version.root_dir.clone(),
        args,
        env,
        removed_env: Vec::new(),
        warnings,
    })
}

fn split_cli_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_mode_injects_zero_tuning_flags() {
        let version = VersionEntry {
            id: "upstream".into(),
            name: "Upstream".into(),
            root_dir: r"C:\upstream".into(),
            release_exe: r"C:\upstream\victory.exe".into(),
            capabilities: CliCapabilities {
                supports_translate: true,
                supports_warm: true,
                supports_precompile: false,
                ..Default::default()
            },
            profile_mode: ProfileMode::Native,
            custom_env: [("VICTORY_D3D12_DRED".into(), "1".into())].into(),
            ..Default::default()
        };
        assert!(effective_tuning_env(&version, true).is_empty());

        let sb = SandboxPaths {
            root: r"D:\sb".into(),
            cache_dir: r"D:\sb\cache".into(),
            data_dir: r"D:\sb\data".into(),
            logs_dir: r"D:\sb\logs".into(),
            ..Default::default()
        };
        let game = GameEntry {
            id: "g".into(),
            name: "Game".into(),
            game_dir: r"D:\Game".into(),
            ..Default::default()
        };
        let req = WarmRequest {
            precompile: true,
            ..Default::default()
        };
        let inv = build_translate_invocation(&version, Some(&game), &sb, &req).unwrap();
        // Minimal fork without --precompile must NOT receive --precompile or tuning env
        assert_eq!(inv.args, vec!["translate", "--warm", "all"]);
        assert_eq!(inv.env.len(), 3);
        assert!(!inv.env.contains_key("VICTORY_CARD_BUFFERS_MB"));
        assert!(!inv.env.contains_key("VICTORY_D3D12_DRED"));
    }

    #[test]
    fn preset_validation_flags_known_v2_regressions() {
        let bad: BTreeMap<String, String> = [
            ("VICTORY_PIPELINE_WAIT_MS".into(), "50".into()),
            ("VICTORY_CARD_BUFFERS_MB".into(), "512".into()),
            ("VICTORY_CARD_BUFFERS_MIN_KB".into(), "64".into()),
            ("VICTORY_STAGING_POOL".into(), "0".into()),
            ("VICTORY_BVH_NO_HIT".into(), "1".into()),
        ]
        .into();
        assert_eq!(validate_env_warnings(&bad).len(), 4);
        assert!(validate_env_warnings(&preset_env_by_id("rtx3060-8gb-16ram")).is_empty());
    }

    #[test]
    fn fast_shader_scan_selects_shader_containers_and_skips_giant_ttpf_packs() {
        let dir = tempfile::tempdir().unwrap();
        let game_dir = dir.path();
        let exe = game_dir.join("game_scarlett_master.exe");
        let shaders_rpf = game_dir.join("shaders.rpf");
        let audio_rpf = game_dir.join("audio.rpf");
        std::fs::create_dir_all(game_dir.join("data").join("ttdb").join("maps")).unwrap();
        let ttpf = game_dir
            .join("data")
            .join("ttdb")
            .join("maps")
            .join("ttdb_maps_0_7.ttpf");
        std::fs::write(&exe, b"exe").unwrap();
        std::fs::write(&shaders_rpf, b"shd").unwrap();
        std::fs::write(&audio_rpf, b"aud").unwrap();
        std::fs::write(&ttpf, b"ttpf").unwrap();

        let game = GameEntry {
            id: "gta".into(),
            name: "GTA6".into(),
            game_dir: game_dir.to_string_lossy().into_owned(),
            game_exe: Some(exe.to_string_lossy().into_owned()),
            ..Default::default()
        };

        let targets = find_shader_target_files(&game);
        assert!(targets.iter().any(|t| t.ends_with("shaders.rpf")));
        assert!(targets.iter().any(|t| t.ends_with("game_scarlett_master.exe")));
        assert!(!targets.iter().any(|t| t.ends_with("audio.rpf")));
        assert!(!targets.iter().any(|t| t.contains("ttdb_maps")));
    }

    #[test]
    fn cool_fox_presets_and_dual_cli_warm_invocations_match_binary_contract() {
        assert!(validate_env_warnings(&preset_env_by_id("coolfox-8gb")).is_empty());
        assert!(validate_env_warnings(&preset_env_by_id("coolfox-64gb")).is_empty());

        let version = VersionEntry {
            id: "coolfox".into(),
            name: "CoolFox".into(),
            root_dir: r"H:\GTAVI\TexturasBuenas0Rend\cool_fox-f4b48ad".into(),
            release_exe: r"H:\GTAVI\TexturasBuenas0Rend\cool_fox-f4b48ad\target\release\victory.exe".into(),
            capabilities: CliCapabilities {
                supports_translate: false,
                supports_warm: false,
                supports_shaders_cmd: Some(true),
                supports_warm_cmd: Some(true),
                ..Default::default()
            },
            profile_mode: ProfileMode::Preset,
            preset_id: Some("coolfox-8gb".into()),
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let shaders_rpf = dir.path().join("shaders.rpf");
        std::fs::write(&shaders_rpf, b"shd").unwrap();
        let game = GameEntry {
            id: "gta".into(),
            name: "GTA6".into(),
            game_dir: dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        let sb = SandboxPaths {
            root: r"D:\sb".into(),
            cache_dir: r"D:\sb\cache".into(),
            data_dir: r"D:\sb\data".into(),
            logs_dir: r"D:\sb\logs".into(),
            ..Default::default()
        };

        let inv_shaders = build_translate_invocation(
            &version,
            Some(&game),
            &sb,
            &WarmRequest {
                mode: WarmMode::All,
                fast_shader_scan: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(inv_shaders.args[0], "shaders");
        assert!(inv_shaders.args.iter().any(|a| a.ends_with("shaders.rpf")));

        let inv_warm = build_translate_invocation(
            &version,
            Some(&game),
            &sb,
            &WarmRequest {
                mode: WarmMode::WarmPipelines,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(inv_warm.args, vec!["warm", "--used"]);
        assert!(validate_env_warnings(&preset_env_by_id("xen-16gb-safe")).is_empty());
    }

    #[test]
    fn preset_mode_drops_conflicting_min_kb_and_warns_when_mixed() {
        let xen_safe = preset_env_by_id("xen-16gb-safe");
        assert_eq!(
            xen_safe.get("VICTORY_TEXTURE_BUDGET_MB").map(String::as_str),
            Some("3200")
        );
        assert_eq!(
            xen_safe.get("VICTORY_CARD_BUFFERS_MB").map(String::as_str),
            Some("896")
        );

        let mut custom = BTreeMap::new();
        custom.insert("VICTORY_CARD_BUFFERS_MIN_KB".into(), "64".into());
        custom.insert("XEN_CARD_BUFFERS_MIN_KB".into(), "64".into());
        custom.insert("VICTORY_MAP_THREADS".into(), "1".into());
        let version = VersionEntry {
            id: "v".into(),
            name: "v".into(),
            profile_mode: ProfileMode::Preset,
            preset_id: Some("coolfox-8gb".into()),
            custom_env: custom,
            ..Default::default()
        };
        let eff = effective_tuning_env(&version, false);
        assert!(!eff.contains_key("VICTORY_CARD_BUFFERS_MIN_KB"));
        assert!(!eff.contains_key("XEN_CARD_BUFFERS_MIN_KB"));
        assert_eq!(eff.get("VICTORY_CARD_BUFFERS_MIN_MB").map(String::as_str), Some("1"));
        assert_eq!(eff.get("VICTORY_MAP_THREADS").map(String::as_str), Some("1"));

        let mut broken_manual = BTreeMap::new();
        broken_manual.insert("XEN_CARD_BUFFERS_MIN_KB".into(), "64".into());
        broken_manual.insert("XEN_CARD_BUFFERS_MB".into(), "640".into());
        broken_manual.insert("VICTORY_CARD_BUFFERS_MIN_MB".into(), "1".into());
        let warns = validate_env_warnings(&broken_manual);
        assert!(warns.iter().any(|w| w.contains("MIN_KB")));
        assert!(warns.iter().any(|w| w.contains("< 1024")));
    }
}
