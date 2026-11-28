import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  ActionOutcome,
  ActiveTaskStatus,
  BootstrapState,
  CloseProcessResult,
  DiskVolumeInfo,
  GameEntry,
  GameIntegrityReport,
  HardwareInfo,
  LaunchWindowAction,
  LauncherConfig,
  LocalDiscoveryResult,
  LogFileItem,
  LogSummary,
  ProfileMode,
  ProfileSharePreview,
  SandboxPaths,
  SaveBackupInfo,
  SaveRestoreResult,
  ScanGameResult,
  ScriptPresetPreview,
  ShaderCacheStats,
  StartTaskResponse,
  StorageMigrationResult,
  SystemHealthReport,
  TaskFinishedEvent,
  TaskOutputEvent,
  VersionEntry,
  VramSnapshot,
  WarmProgressEvent,
  WarmRequest,
} from "../types/launcher";

export const api = {
  getBootstrapState: () => invoke<BootstrapState>("get_bootstrap_state"),
  refreshHardware: () => invoke<HardwareInfo>("refresh_hardware"),
  getSandboxInfo: (versionId: string, gameId: string | null, forceRefresh?: boolean) =>
    invoke<SandboxPaths>("get_sandbox_info", { versionId, gameId, forceRefresh }),
  scanGameExes: (gameDir: string) =>
    invoke<ScanGameResult>("scan_game_exes", { gameDir }),
  upsertGame: (game: GameEntry) =>
    invoke<LauncherConfig>("upsert_game", { game }),
  removeGame: (gameId: string) =>
    invoke<LauncherConfig>("remove_game", { gameId }),
  setActiveSelection: (
    gameId: string | null,
    versionId: string | null,
    onGameLaunch: LaunchWindowAction,
  ) =>
    invoke<LauncherConfig>("set_active_selection", {
      gameId,
      versionId,
      onGameLaunch,
    }),
  importVictoryVersion: (path: string, displayName: string | null) =>
    invoke<LauncherConfig>("import_victory_version", { path, displayName }),
  removeVersion: (versionId: string, deleteSandbox: boolean) =>
    invoke<LauncherConfig>("remove_version", { versionId, deleteSandbox }),
  reprobeVersion: (versionId: string) =>
    invoke<LauncherConfig>("reprobe_version", { versionId }),
  updateVersionConfig: (params: {
    versionId: string;
    name: string;
    profileMode: ProfileMode;
    presetId: string | null;
    customEnv: Record<string, string>;
    shareDataDir: boolean;
    sharedCacheKey: string | null;
    preserveNativeToml: boolean;
  }) => invoke<LauncherConfig>("update_version_config", params),
  previewEnvWarnings: (version: VersionEntry, diagMode: boolean) =>
    invoke<string[]>("preview_env_warnings", { version, diagMode }),
  startWarmShaders: (req: WarmRequest) =>
    invoke<StartTaskResponse>("start_warm_shaders", { req }),
  startRunGame: (versionId: string, gameId: string, diagMode: boolean) =>
    invoke<StartTaskResponse>("start_run_game", {
      versionId,
      gameId,
      diagMode,
    }),
  cancelActiveTask: () => invoke<boolean>("cancel_active_task"),
  listVersionLogs: (versionId: string | null) =>
    invoke<LogFileItem[]>("list_version_logs", { versionId }),
  analyzeLog: (path: string) => invoke<LogSummary>("analyze_log", { path }),
  saveHashesFile: (path: string, hashes: string[]) =>
    invoke<number>("save_hashes_file", { path, hashes }),
  exportVersionZip: (
    versionId: string,
    destZip: string,
    includePdb: boolean,
    diagDredMode: string,
  ) =>
    invoke<number>("export_version_zip", {
      versionId,
      destZip,
      includePdb,
      diagDredMode,
    }),
  openFolderInExplorer: (path: string) =>
    invoke<void>("open_folder_in_explorer", { path }),
  setAccentTheme: (theme: string) =>
    invoke<LauncherConfig>("set_accent_theme", { theme }),
  setGameCover: (gameId: string, imagePath: string | null) =>
    invoke<LauncherConfig>("set_game_cover", { gameId, imagePath }),
  getGameCoverData: (coverPath: string) =>
    invoke<string>("get_game_cover_data", { coverPath }),
  discoverLocalBuilds: () =>
    invoke<LocalDiscoveryResult>("discover_local_builds"),
  exportShaderCache: (versionId: string, destZip: string) =>
    invoke<number>("export_shader_cache", { versionId, destZip }),
  importShaderCache: (versionId: string, srcZip: string) =>
    invoke<number>("import_shader_cache", { versionId, srcZip }),
  backupVersionSaves: (versionId: string, destZip: string) =>
    invoke<number>("backup_version_saves", { versionId, destZip }),
  relocateVersion: (versionId: string, path: string) =>
    invoke<LauncherConfig>("relocate_version", { versionId, path }),
  inspectVersionScriptPreset: (versionId: string) =>
    invoke<ScriptPresetPreview | null>("inspect_version_script_preset", { versionId }),
  getShaderCacheStats: (versionId: string, gameId: string | null) =>
    invoke<ShaderCacheStats>("get_shader_cache_stats", { versionId, gameId }),
  openCrashLog: (versionId: string, gameId: string | null, crashRef: string) =>
    invoke<void>("open_crash_log", { versionId, gameId, crashRef }),
  exportDiagnosticBundle: (
    versionId: string,
    gameId: string | null,
    logPath: string,
    destZip: string,
  ) =>
    invoke<number>("export_diagnostic_bundle", {
      versionId,
      gameId,
      logPath,
      destZip,
    }),
  getSystemHealth: (versionId: string | null) =>
    invoke<SystemHealthReport>("get_system_health", { versionId }),
  applyWindowsAction: (versionId: string | null, action: string) =>
    invoke<ActionOutcome>("apply_windows_action", { versionId, action }),
  getVramSnapshot: () => invoke<VramSnapshot>("get_vram_snapshot"),
  closeVramProcess: (pid: number) =>
    invoke<CloseProcessResult>("close_vram_process", { pid }),
  getActiveTaskStatus: () => invoke<ActiveTaskStatus>("get_active_task_status"),
  listDiskVolumes: () => invoke<DiskVolumeInfo[]>("list_disk_volumes"),
  checkGameDumpIntegrity: (gameDir: string, gameExe: string | null) =>
    invoke<GameIntegrityReport>("check_game_dump_integrity", { gameDir, gameExe }),
  migrateSandboxesLocation: (destDir: string) =>
    invoke<StorageMigrationResult>("migrate_sandboxes_location", { destDir }),
  listSaveBackups: (versionId: string) =>
    invoke<SaveBackupInfo[]>("list_save_backups", { versionId }),
  restoreSaveBackup: (versionId: string, zipPath: string) =>
    invoke<SaveRestoreResult>("restore_save_backup", { versionId, zipPath }),
  exportProfileShareCode: (version: VersionEntry) =>
    invoke<string>("export_profile_share_code", { version }),
  previewProfileShareCode: (code: string, currentVersion: VersionEntry) =>
    invoke<ProfileSharePreview>("preview_profile_share_code", {
      code,
      currentVersion,
    }),
  updateLauncherPreferences: (autoWarmAfterRun: boolean, autoBackupSaves: boolean) =>
    invoke<LauncherConfig>("update_launcher_preferences", {
      autoWarmAfterRun,
      autoBackupSaves,
    }),
};

export async function pickFolder(title: string): Promise<string | null> {
  const res = await open({ directory: true, multiple: false, title });
  return typeof res === "string" ? res : null;
}

export async function pickFile(
  title: string,
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  const res = await open({ directory: false, multiple: false, title, filters });
  return typeof res === "string" ? res : null;
}

export async function pickSaveFile(
  title: string,
  defaultPath?: string,
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  return save({ title, defaultPath, filters });
}

export function subscribeTaskEvents(handlers: {
  onOutput: (ev: TaskOutputEvent) => void;
  onWarmProgress: (ev: WarmProgressEvent) => void;
  onFinished: (ev: TaskFinishedEvent) => void;
}): Promise<UnlistenFn[]> {
  return Promise.all([
    listen<TaskOutputEvent>("victory-output", (e) => handlers.onOutput(e.payload)),
    listen<WarmProgressEvent>("victory-warm-progress", (e) =>
      handlers.onWarmProgress(e.payload),
    ),
    listen<TaskFinishedEvent>("victory-task-finished", (e) =>
      handlers.onFinished(e.payload),
    ),
  ]);
}

export const windowControls = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
};

export function formatError(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message: unknown }).message);
  }
  return String(err);
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function buildLogMarkdownSummary(
  summary: LogSummary,
  versionLabel: string,
  gameLabel: string,
): string {
  const lines: string[] = [
    `### Resumen Xen — ${summary.file_name}`,
    `- **Veredicto:** ${summary.headline}`,
    `- **Version:** ${versionLabel} · **Juego:** ${gameLabel}`,
  ];
  if (summary.samples.length > 0) {
    const gameplayNote =
      (summary.gameplay_samples_count ?? 0) >= 3 && summary.gameplay_avg_fps
        ? ` | en juego ${summary.gameplay_avg_fps.toFixed(1)} FPS`
        : "";
    lines.push(
      `- **FPS:** ${summary.avg_fps.toFixed(1)} avg${gameplayNote} (min ${summary.min_fps.toFixed(1)} / max ${summary.max_fps.toFixed(1)}, ${summary.avg_frame_ms.toFixed(1)} ms/frame)`,
      `- **Desglose medio:** GPU ${summary.avg_gpu_ms.toFixed(1)} ms | copies ${summary.avg_copies_ms.toFixed(1)} ms | copy-back ${summary.avg_copy_back_ms.toFixed(1)} ms | heap_buf ${summary.avg_heap_buffers_ms.toFixed(1)} ms | heap_tex ${summary.avg_heap_textures_ms.toFixed(1)} ms${(summary.avg_thin_ms ?? 0) >= 50 ? ` | THIN CPU ${summary.avg_thin_ms!.toFixed(0)} ms` : ""}`,
    );
  }
  if (summary.crash_detected && summary.crash_reason) {
    lines.push(`- **Crash:** ${summary.crash_reason}`);
  }
  if (summary.peak_vram_used_mb > 0 || summary.min_free_ram_mb > 0) {
    const ramPct = summary.peak_ram_load_percent ? ` (${summary.peak_ram_load_percent}% uso)` : "";
    lines.push(
      `- **Memoria:** VRAM pico ${summary.peak_vram_used_mb}/${summary.min_vram_budget_mb} MB | Shared pico ${summary.peak_shared_mb} MB | RAM libre min ${summary.min_free_ram_mb} MB${ramPct} | Commit libre min ${summary.min_commit_left_mb} MB`,
    );
  }
  if (summary.findings.length > 0) {
    lines.push("", "**Hallazgos:**");
    for (const f of summary.findings) lines.push(`- ${f}`);
  }
  lines.push(`- **Recomendacion:** ${summary.recommendation}`);
  return lines.join("\n");
}

export function recommendedPresetForVersion(
  version: VersionEntry,
  hardware: HardwareInfo | null,
): string {
  if (version.capabilities.supports_shaders_cmd) {
    const vramMb = hardware?.primary_gpu?.dedicated_vram_mb ?? 0;
    const ramMb = hardware?.total_ram_mb ?? 0;
    if (ramMb > 0 && ramMb <= 18500) return "xen-16gb-safe";
    if (vramMb > 0 && vramMb <= 6400) return "xen-ultralow-4gb";
    return vramMb >= 11000 && ramMb >= 28000 ? "xen-sharp-1080p" : "xen-balanced-720p";
  }
  return hardware?.advisory_preset_id || "rtx3060-8gb-16ram";
}

export function applyPresetToVersion(
  version: VersionEntry,
  presetId: string,
): Promise<LauncherConfig> {
  const cleanedCustomEnv = { ...version.custom_env };
  delete cleanedCustomEnv.VICTORY_CARD_BUFFERS_MIN_KB;
  delete cleanedCustomEnv.XEN_CARD_BUFFERS_MIN_KB;
  return api.updateVersionConfig({
    versionId: version.id,
    name: version.name,
    profileMode: "preset",
    presetId,
    customEnv: cleanedCustomEnv,
    shareDataDir: version.share_data_dir,
    sharedCacheKey: version.shared_cache_key,
    preserveNativeToml: version.preserve_native_toml,
  });
}

export function applyRecommendedPresetToVersion(
  version: VersionEntry,
  hardware: HardwareInfo | null,
): Promise<LauncherConfig> {
  const presetId = recommendedPresetForVersion(version, hardware);
  return applyPresetToVersion(version, presetId);
}

const LAUNCH_WINDOW_ORDER: LaunchWindowAction[] = ["stay", "minimize", "close_ui"];

export function nextLaunchWindowAction(current: LaunchWindowAction): LaunchWindowAction {
  const idx = LAUNCH_WINDOW_ORDER.indexOf(current);
  return LAUNCH_WINDOW_ORDER[(idx + 1) % LAUNCH_WINDOW_ORDER.length];
}

export function launchWindowActionLabel(action: LaunchWindowAction): string {
  if (action === "stay") return "Mantener abierto";
  if (action === "minimize") return "Minimizar";
  return "Ocultar en bandeja";
}
