use crate::hardware::HardwareInfo;
use crate::log_parser::LogSummary;
use crate::presets::effective_tuning_env;
use crate::store::{SandboxPaths, VersionEntry};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// Exports a portable standalone ZIP for sharing a version (either Native stock or a chosen preset).
pub fn export_portable_zip(
    version: &VersionEntry,
    dest_zip: &Path,
    include_pdb: bool,
    diag_dred_mode: &str,
) -> Result<u64, String> {
    let rel_src = Path::new(&version.release_exe);
    if !rel_src.is_file() {
        return Err(format!("No existe {}", rel_src.display()));
    }

    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Error creando carpeta {}: {e}", parent.display()))?;
    }

    let pkg_name = dest_zip
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("victory-portable");

    let file = File::create(dest_zip)
        .map_err(|e| format!("No se pudo crear ZIP {}: {e}", dest_zip.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let add_file = |zip: &mut zip::ZipWriter<File>, rel: &str, src: &Path| -> Result<(), String> {
        let bytes = fs::read(src).map_err(|e| format!("Error leyendo {}: {e}", src.display()))?;
        zip.start_file(format!("{pkg_name}/{rel}"), opts)
            .map_err(|e| format!("Error escribiendo {rel} en ZIP: {e}"))?;
        zip.write_all(&bytes)
            .map_err(|e| format!("Error escribiendo {rel} en ZIP: {e}"))
    };

    let add_text = |zip: &mut zip::ZipWriter<File>, rel: &str, text: &str| -> Result<(), String> {
        zip.start_file(format!("{pkg_name}/{rel}"), opts)
            .map_err(|e| format!("Error escribiendo {rel} en ZIP: {e}"))?;
        zip.write_all(text.as_bytes())
            .map_err(|e| format!("Error escribiendo {rel} en ZIP: {e}"))
    };

    let rel_exe_name = rel_src
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| s.to_ascii_lowercase().ends_with(".exe"))
        .unwrap_or("victory.exe");
    add_file(&mut zip, &format!("bin/release/{rel_exe_name}"), rel_src)?;
    if include_pdb {
        let pdb = rel_src.with_extension("pdb");
        if pdb.is_file() {
            let pdb_name = pdb
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("victory.pdb");
            add_file(&mut zip, &format!("bin/release/{pdb_name}"), &pdb)?;
        }
    }

    if let Some(diag_path) = &version.diag_exe {
        let d_src = Path::new(diag_path);
        if d_src.is_file() {
            let diag_exe_name = d_src
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| s.to_ascii_lowercase().ends_with(".exe"))
                .unwrap_or(rel_exe_name);
            add_file(&mut zip, &format!("bin/diag/{diag_exe_name}"), d_src)?;
            if include_pdb {
                let pdb = d_src.with_extension("pdb");
                if pdb.is_file() {
                    let pdb_name = pdb
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("victory.pdb");
                    add_file(&mut zip, &format!("bin/diag/{pdb_name}"), &pdb)?;
                }
            }
        }
    }

    let license_candidate = Path::new(&version.root_dir).join("LICENSE");
    if license_candidate.is_file() {
        add_file(&mut zip, "LICENSE", &license_candidate)?;
    }

    let ps1 = build_launcher_ps1(version, diag_dred_mode);
    add_text(&mut zip, "launch-victory.ps1", &ps1)?;
    add_text(
        &mut zip,
        "1-Precalentar-Shaders.bat",
        "@echo off\r\nsetlocal\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0launch-victory.ps1\" -Warm -Precompile\r\necho.\r\npause\r\n",
    )?;
    add_text(
        &mut zip,
        "2-Jugar-Diagnostico.bat",
        "@echo off\r\nsetlocal\r\nif \"%~1\"==\"\" (\r\n    powershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0launch-victory.ps1\" -Diag -Launch\r\n) else (\r\n    powershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0launch-victory.ps1\" -Diag -Launch -Exe \"%~1\"\r\n)\r\necho.\r\npause\r\n",
    )?;
    add_text(
        &mut zip,
        "3-Jugar-Normal.bat",
        "@echo off\r\nsetlocal\r\nif \"%~1\"==\"\" (\r\n    powershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0launch-victory.ps1\" -Launch\r\n) else (\r\n    powershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0launch-victory.ps1\" -Launch -Exe \"%~1\"\r\n)\r\necho.\r\npause\r\n",
    )?;
    add_text(
        &mut zip,
        "victory.example.toml",
        "# Usa comillas simples ('...') para rutas Windows y evita poner game_dir dentro de esta carpeta.\r\n\r\n[paths]\r\ngame_dir = 'D:\\Juegos\\MiJuego'\r\ntest_titles = []\r\n",
    )?;

    zip.finish()
        .map_err(|e| format!("Error cerrando ZIP: {e}"))?;
    let size = fs::metadata(dest_zip).map_or(0, |m| m.len());
    Ok(size)
}

fn build_launcher_ps1(version: &VersionEntry, diag_dred_mode: &str) -> String {
    let env_map = effective_tuning_env(version, false);
    let mut env_lines = String::new();
    for (k, v) in env_map {
        let escaped = v.replace('"', "`\"");
        env_lines.push_str(&format!("    \"{k}\" = \"{escaped}\"\r\n"));
    }
    let warm_block = if version.capabilities.supports_shaders_cmd == Some(true) {
        r#"if ($Warm -or $Precompile) {
        if ($Warm) {
            & $Rel shaders
            if ($LASTEXITCODE -ne 0) { throw "shaders fallo ($LASTEXITCODE)" }
        }
        if ($Precompile) {
            & $Rel warm --used
            if ($LASTEXITCODE -ne 0) { Write-Host "warm --used finalizado sin pipelines previos ($LASTEXITCODE)" }
        }
        if (-not $Launch -and -not $Exe) { return }
    }"#
        .to_owned()
    } else {
        let warm_precompile = if version.capabilities.supports_precompile {
            "if ($Precompile) { $TArgs += '--precompile' }"
        } else {
            "# build sin precompilacion separada"
        };
        format!(
            r#"if ($Warm -or $Precompile) {{
        $TArgs = @("translate")
        if ($Warm) {{ $TArgs += @("--warm", "all") }}
        {warm_precompile}
        & $Rel @TArgs
        if ($LASTEXITCODE -ne 0) {{ throw "translate fallo ($LASTEXITCODE)" }}
        if (-not $Launch -and -not $Exe) {{ return }}
    }}"#
        )
    };
    let dred_block = if !matches!(version.profile_mode, crate::store::ProfileMode::Native) && !diag_dred_mode.is_empty() {
        format!("if ($Diag -and -not $EnvMap.Contains('VICTORY_D3D12_DRED')) {{ $EnvMap['VICTORY_D3D12_DRED'] = '{diag_dred_mode}' }}")
    } else {
        String::new()
    };

    format!(
        r#"[CmdletBinding()]
param(
    [string]$Exe = "",
    [switch]$Warm,
    [switch]$Precompile,
    [switch]$Diag,
    [switch]$Launch
)
$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
$Rel = @("bin\release\xen-runtime.exe", "bin\release\victory.exe") | ForEach-Object {{ Join-Path $Root $_ }} | Where-Object {{ Test-Path $_ }} | Select-Object -First 1
$DiagBin = @("bin\diag\xen-runtime.exe", "bin\diag\victory.exe") | ForEach-Object {{ Join-Path $Root $_ }} | Where-Object {{ Test-Path $_ }} | Select-Object -First 1
$Bin = if ($Diag -and $DiagBin) {{ $DiagBin }} else {{ $Rel }}

$EnvMap = [ordered]@{{
{env_lines}}}
{dred_block}
foreach ($k in $EnvMap.Keys) {{
    Set-Item -Path "Env:$k" -Value $EnvMap[$k]
}}

Push-Location $Root
try {{
    $Toml = Join-Path $Root "victory.toml"
    if (-not (Test-Path $Toml) -and -not $env:VICTORY_GAME_DIR) {{
        $In = (Read-Host "Arrastra la CARPETA del juego y pulsa Enter").Trim().Trim('"').Trim("'")
        if (-not (Test-Path $In)) {{ throw "Ruta invalida: $In" }}
        $Dir = if (Test-Path $In -PathType Leaf) {{ $Exe = $In; Split-Path -Parent $In }} else {{ $In }}
        $Content = "[paths]`r`ngame_dir = '$Dir'`r`ntest_titles = []`r`n"
        [System.IO.File]::WriteAllText($Toml, $Content, [System.Text.UTF8Encoding]::new($false))
    }}
    {warm_block}
    if (-not $Exe) {{
        $Exe = (Read-Host "Arrastra el .exe del juego y pulsa Enter").Trim().Trim('"').Trim("'")
    }}
    if ($Diag) {{
        $LogDir = Join-Path $env:LOCALAPPDATA "victory\logs"
        New-Item -ItemType Directory -Force -Path $LogDir | Out-Null
        $LogPath = Join-Path $LogDir ("run-" + (Get-Date -Format "yyyy-MM-dd_HH-mm-ss") + ".log")
        $Prev = $ErrorActionPreference; $ErrorActionPreference = "Continue"
        try {{
            & $Bin run $Exe --execute 2>&1 | ForEach-Object {{ if ($_ -is [System.Management.Automation.ErrorRecord]) {{ $_.ToString() }} else {{ $_ }} }} | Tee-Object -FilePath $LogPath
        }} finally {{ $ErrorActionPreference = $Prev }}
    }} else {{
        & $Bin run $Exe --execute
    }}
}} finally {{
    Pop-Location
}}
"#
    )
}

fn zip_directory_with_manifest(
    src_root: &Path,
    archive_prefix: &str,
    manifest_name: &str,
    manifest_kind: &str,
    version_name: &str,
    empty_err: &str,
    dest_zip: &Path,
) -> Result<u64, String> {
    if !src_root.is_dir() {
        return Err(empty_err.to_owned());
    }
    let files = collect_files_recursive(src_root)?;
    if files.is_empty() {
        return Err(empty_err.to_owned());
    }

    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Error creando carpeta {}: {e}", parent.display()))?;
    }

    let file = File::create(dest_zip)
        .map_err(|e| format!("No se pudo crear {}: {e}", dest_zip.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let manifest = serde_json::json!({
        "kind": manifest_kind,
        "version_name": version_name,
        "file_count": files.len(),
    })
    .to_string();
    zip.start_file(manifest_name, opts)
        .map_err(|e| format!("Error escribiendo manifiesto en ZIP: {e}"))?;
    zip.write_all(manifest.as_bytes())
        .map_err(|e| format!("Error escribiendo manifiesto en ZIP: {e}"))?;

    for abs in files {
        let Ok(rel) = abs.strip_prefix(src_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let bytes = fs::read(&abs).map_err(|e| format!("Error leyendo {}: {e}", abs.display()))?;
        zip.start_file(format!("{archive_prefix}/{rel_str}"), opts)
            .map_err(|e| format!("Error escribiendo {rel_str} en ZIP: {e}"))?;
        zip.write_all(&bytes)
            .map_err(|e| format!("Error escribiendo {rel_str} en ZIP: {e}"))?;
    }

    zip.finish()
        .map_err(|e| format!("Error finalizando ZIP: {e}"))?;
    Ok(fs::metadata(dest_zip).map_or(0, |m| m.len()))
}

/// Exports only the pre-warmed shader/pipeline cache directory of a version into a shareable ZIP.
pub fn export_shader_cache_zip(
    sandbox: &SandboxPaths,
    version_name: &str,
    dest_zip: &Path,
) -> Result<u64, String> {
    zip_directory_with_manifest(
        Path::new(&sandbox.cache_dir),
        "cache",
        "victory-cache-manifest.json",
        "victory-shader-cache",
        version_name,
        "La cache de shaders esta vacia (precalienta antes de exportar)",
        dest_zip,
    )
}

/// Exports a version's sandbox `data` directory (saves/profiles) into a backup ZIP.
pub fn export_saves_zip(
    sandbox: &SandboxPaths,
    version_name: &str,
    dest_zip: &Path,
) -> Result<u64, String> {
    zip_directory_with_manifest(
        Path::new(&sandbox.data_dir),
        "data",
        "xen-saves-manifest.json",
        "xen-saves-backup",
        version_name,
        "La carpeta de partidas (data) aun no tiene archivos guardados",
        dest_zip,
    )
}

/// Safely resolves a console-relative crash file such as `t:\victory-...crash.log`
/// inside the sandbox `data` directory (`<data_dir>/<title_id>/temp/<file>`), or in `%LOCALAPPDATA%\victory\data` / `xen-runtime\data`.
pub fn resolve_sandbox_crash_file(data_dir: &Path, crash_ref: &str) -> Option<PathBuf> {
    let file_name = Path::new(crash_ref.trim())
        .file_name()
        .and_then(|s| s.to_str())?
        .to_owned();
    if file_name.is_empty() || file_name.contains("..") {
        return None;
    }

    let mut search_roots = vec![data_dir.to_path_buf()];
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        search_roots.push(local.join("xen-runtime").join("data"));
        search_roots.push(local.join("victory").join("data"));
    }

    for root in search_roots {
        let Ok(titles) = fs::read_dir(&root) else {
            continue;
        };
        for entry in titles.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let candidate = p.join("temp").join(&file_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Bundles log, optional crash report, parsed summary, hardware info and active runtime profile into a clean ZIP.
pub fn export_diagnostic_bundle_zip(
    version: &VersionEntry,
    sandbox: Option<&SandboxPaths>,
    hardware: &HardwareInfo,
    log_path: &Path,
    summary: &LogSummary,
    dest_zip: &Path,
) -> Result<u64, String> {
    if !log_path.is_file() {
        return Err(format!("No existe el log {}", log_path.display()));
    }
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Error creando carpeta {}: {e}", parent.display()))?;
    }

    let file = File::create(dest_zip)
        .map_err(|e| format!("No se pudo crear {}: {e}", dest_zip.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let log_name = log_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("run.log");
    let log_bytes = fs::read(log_path).map_err(|e| format!("Error leyendo log: {e}"))?;
    zip.start_file(format!("logs/{log_name}"), opts)
        .map_err(|e| format!("Error escribiendo log en ZIP: {e}"))?;
    zip.write_all(&log_bytes)
        .map_err(|e| format!("Error escribiendo log en ZIP: {e}"))?;

    if let Some(sb) = sandbox
        && let Some(crash_ref) = summary.crash_log_path.as_deref()
        && let Some(crash_file) = resolve_sandbox_crash_file(Path::new(&sb.data_dir), crash_ref)
        && let Ok(crash_bytes) = fs::read(&crash_file)
    {
        let cname = crash_file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("crash.log");
        zip.start_file(format!("logs/{cname}"), opts)
            .map_err(|e| format!("Error escribiendo crash.log en ZIP: {e}"))?;
        zip.write_all(&crash_bytes)
            .map_err(|e| format!("Error escribiendo crash.log en ZIP: {e}"))?;
    }

    let summary_json =
        serde_json::to_string_pretty(summary).map_err(|e| format!("Error serializando summary: {e}"))?;
    zip.start_file("summary.json", opts)
        .map_err(|e| format!("Error escribiendo summary.json: {e}"))?;
    zip.write_all(summary_json.as_bytes())
        .map_err(|e| format!("Error escribiendo summary.json: {e}"))?;

    let hw_json =
        serde_json::to_string_pretty(hardware).map_err(|e| format!("Error serializando hardware: {e}"))?;
    zip.start_file("hardware.json", opts)
        .map_err(|e| format!("Error escribiendo hardware.json: {e}"))?;
    zip.write_all(hw_json.as_bytes())
        .map_err(|e| format!("Error escribiendo hardware.json: {e}"))?;

    let profile_json = serde_json::to_string_pretty(&serde_json::json!({
        "version_id": version.id,
        "version_name": version.name,
        "sha256": version.sha256,
        "profile_mode": version.profile_mode,
        "preset_id": version.preset_id,
        "effective_env": effective_tuning_env(version, false),
        "capabilities": version.capabilities,
    }))
    .map_err(|e| format!("Error serializando perfil: {e}"))?;
    zip.start_file("runtime-profile.json", opts)
        .map_err(|e| format!("Error escribiendo runtime-profile.json: {e}"))?;
    zip.write_all(profile_json.as_bytes())
        .map_err(|e| format!("Error escribiendo runtime-profile.json: {e}"))?;

    zip.finish()
        .map_err(|e| format!("Error cerrando ZIP: {e}"))?;
    Ok(fs::metadata(dest_zip).map_or(0, |m| m.len()))
}

/// Safely imports a shared shader cache ZIP into a version's sandbox cache directory.
pub fn import_shader_cache_zip(src_zip: &Path, sandbox: &SandboxPaths) -> Result<usize, String> {
    let cache_root = Path::new(&sandbox.cache_dir);
    fs::create_dir_all(cache_root)
        .map_err(|e| format!("Error creando {}: {e}", cache_root.display()))?;

    let file = File::open(src_zip)
        .map_err(|e| format!("No se pudo abrir {}: {e}", src_zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP invalido: {e}"))?;

    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut item = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo entrada #{i}: {e}"))?;
        let Some(rel) = item.enclosed_name().map(PathBuf::from) else {
            return Err("Entrada peligrosa detectada en el ZIP".into());
        };
        if rel == Path::new("victory-cache-manifest.json") || item.is_dir() {
            continue;
        }
        let target_rel = rel.strip_prefix("cache").unwrap_or(&rel);
        if target_rel.as_os_str().is_empty() {
            continue;
        }
        let dest = cache_root.join(target_rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Error creando carpeta {}: {e}", parent.display()))?;
        }
        let mut out = File::create(&dest)
            .map_err(|e| format!("Error extrayendo {}: {e}", dest.display()))?;
        std::io::copy(&mut item, &mut out)
            .map_err(|e| format!("Error escribiendo {}: {e}", dest.display()))?;
        count += 1;
    }

    if count == 0 {
        return Err("El archivo ZIP no contenia archivos de cache validos".into());
    }
    Ok(count)
}

fn collect_files_recursive(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("Error leyendo {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let p = entry.path();
        if ft.is_dir() {
            files.extend(collect_files_recursive(&p)?);
        } else if ft.is_file() {
            files.push(p);
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{CliCapabilities, ProfileMode};
    use std::io::Read;

    #[test]
    fn exports_native_and_preset_portable_zips_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let rel = dir.path().join("victory.exe");
        let pdb = dir.path().join("victory.pdb");
        fs::write(&rel, b"dummy-exe").unwrap();
        fs::write(&pdb, b"dummy-pdb").unwrap();

        let native_ver = VersionEntry {
            id: "v-nat".into(),
            name: "Other Fork".into(),
            root_dir: dir.path().to_string_lossy().into_owned(),
            release_exe: rel.to_string_lossy().into_owned(),
            profile_mode: ProfileMode::Native,
            capabilities: CliCapabilities {
                supports_precompile: false,
                ..Default::default()
            },
            ..Default::default()
        };

        let zip_native = dir.path().join("native.zip");
        export_portable_zip(&native_ver, &zip_native, false, "faults").unwrap();
        let mut ar = zip::ZipArchive::new(File::open(&zip_native).unwrap()).unwrap();
        assert!(ar.by_name("native/bin/release/victory.pdb").is_err());
        let mut ps1 = String::new();
        ar.by_name("native/launch-victory.ps1")
            .unwrap()
            .read_to_string(&mut ps1)
            .unwrap();
        assert!(!ps1.contains("VICTORY_CARD_BUFFERS_MB"));
        assert!(!ps1.contains("--precompile"));

        let mut preset_ver = native_ver;
        preset_ver.profile_mode = ProfileMode::Preset;
        preset_ver.preset_id = Some("rtx3060-8gb-16ram".into());
        preset_ver.capabilities.supports_precompile = true;
        let zip_preset = dir.path().join("preset.zip");
        export_portable_zip(&preset_ver, &zip_preset, true, "faults").unwrap();
        let mut ar2 = zip::ZipArchive::new(File::open(&zip_preset).unwrap()).unwrap();
        assert!(ar2.by_name("preset/bin/release/victory.pdb").is_ok());
        let mut ps1_preset = String::new();
        ar2.by_name("preset/launch-victory.ps1")
            .unwrap()
            .read_to_string(&mut ps1_preset)
            .unwrap();
        assert!(ps1_preset.contains("VICTORY_CARD_BUFFERS_MB\" = \"896\""));
        assert!(ps1_preset.contains("--precompile"));
    }

    #[test]
    fn shader_cache_export_and_import_round_trips_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let src_cache = dir.path().join("sb1").join("cache");
        let dst_cache = dir.path().join("sb2").join("cache");
        fs::create_dir_all(src_cache.join("pipelines")).unwrap();
        fs::write(src_cache.join("shaders.bin"), b"dxil-data").unwrap();
        fs::write(src_cache.join("pipelines").join("early-pipelines.txt"), b"abcd\n").unwrap();

        let sb1 = SandboxPaths {
            root: dir.path().join("sb1").to_string_lossy().into_owned(),
            cache_dir: src_cache.to_string_lossy().into_owned(),
            data_dir: dir.path().join("sb1").join("data").to_string_lossy().into_owned(),
            logs_dir: dir.path().join("sb1").join("logs").to_string_lossy().into_owned(),
            ..Default::default()
        };
        let sb2 = SandboxPaths {
            root: dir.path().join("sb2").to_string_lossy().into_owned(),
            cache_dir: dst_cache.to_string_lossy().into_owned(),
            data_dir: dir.path().join("sb2").join("data").to_string_lossy().into_owned(),
            logs_dir: dir.path().join("sb2").join("logs").to_string_lossy().into_owned(),
            ..Default::default()
        };

        let cache_zip = dir.path().join("shared-cache.zip");
        export_shader_cache_zip(&sb1, "TestBuild", &cache_zip).unwrap();
        let imported = import_shader_cache_zip(&cache_zip, &sb2).unwrap();
        assert_eq!(imported, 2);
        assert_eq!(fs::read(dst_cache.join("shaders.bin")).unwrap(), b"dxil-data");
        assert_eq!(
            fs::read(dst_cache.join("pipelines").join("early-pipelines.txt")).unwrap(),
            b"abcd\n"
        );
    }

    #[test]
    fn exports_saves_zip_backup_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("sb").join("data");
        fs::create_dir_all(data_dir.join("7952987A")).unwrap();
        fs::write(data_dir.join("7952987A").join("slot0.sav"), b"save-bytes").unwrap();
        let sb = SandboxPaths {
            data_dir: data_dir.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let out_zip = dir.path().join("saves-backup.zip");
        let size = export_saves_zip(&sb, "TestBuild", &out_zip).unwrap();
        assert!(size > 0);
        let mut ar = zip::ZipArchive::new(File::open(&out_zip).unwrap()).unwrap();
        assert!(ar.by_name("data/7952987A/slot0.sav").is_ok());
        assert!(ar.by_name("xen-saves-manifest.json").is_ok());
    }

    #[test]
    fn exports_xen_portable_zip_using_shaders_and_warm_commands() {
        let dir = tempfile::tempdir().unwrap();
        let rel = dir.path().join("xen-runtime.exe");
        fs::write(&rel, b"dummy-xen").unwrap();

        let mut xen_ver = VersionEntry {
            id: "v-xen".into(),
            name: "Xen Runtime v0.2.0".into(),
            root_dir: dir.path().to_string_lossy().into_owned(),
            release_exe: rel.to_string_lossy().into_owned(),
            profile_mode: ProfileMode::Preset,
            preset_id: Some("xen-16gb-safe".into()),
            capabilities: CliCapabilities {
                supports_precompile: false,
                supports_shaders_cmd: Some(true),
                supports_warm_cmd: Some(true),
                ..Default::default()
            },
            ..Default::default()
        };
        let out = dir.path().join("xen-portable.zip");
        export_portable_zip(&xen_ver, &out, false, "faults").unwrap();
        let mut ar = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut ps1 = String::new();
        ar.by_name("xen-portable/launch-victory.ps1")
            .unwrap()
            .read_to_string(&mut ps1)
            .unwrap();
        assert!(ps1.contains("shaders"));
        assert!(ps1.contains("warm"));
        assert!(!ps1.contains("\"translate\""));
        assert!(ps1.contains("VICTORY_TEXTURE_BUDGET_MB\" = \"3200\""));
        xen_ver.name.clear();
    }
}
