export type DockTab = "play" | "versions" | "shaders" | "settings" | "logs";

export type LaunchWindowAction = "minimize" | "close_ui" | "stay";

export type AccentTheme = "indigo" | "emerald" | "amber" | "crimson";

export type VersionSourceKind = "reference" | "imported_zip";

export type ProfileMode = "native" | "preset" | "custom";

export interface CliCapabilities {
  version_banner: string;
  supports_translate: boolean;
  supports_warm: boolean;
  supports_precompile: boolean;
  supports_no_gpu: boolean;
  supports_jobs: boolean;
  supports_validate: boolean;
  supports_run_execute: boolean;
  supports_console_model: boolean;
  supports_strict: boolean;
  supports_config: boolean;
  supports_translate_paths?: boolean | null;
  supports_shaders_cmd?: boolean | null;
  supports_warm_cmd?: boolean | null;
}

export interface VersionEntry {
  id: string;
  name: string;
  source_kind: VersionSourceKind;
  root_dir: string;
  release_exe: string;
  diag_exe: string | null;
  sha256: string;
  has_local_toml: boolean;
  capabilities: CliCapabilities;
  profile_mode: ProfileMode;
  preset_id: string | null;
  custom_env: Record<string, string>;
  share_data_dir: boolean;
  shared_cache_key: string | null;
  preserve_native_toml: boolean;
  icon_data_url: string | null;
  added_at_epoch: number;
}

export interface GameEntry {
  id: string;
  name: string;
  game_dir: string;
  game_exe: string | null;
  console_model: string;
  extra_args: string;
  strict: boolean;
  cover_path: string | null;
  icon_data_url: string | null;
}

export interface LauncherConfig {
  on_game_launch: LaunchWindowAction;
  accent_theme: AccentTheme | string;
  selected_game_id: string | null;
  selected_version_id: string | null;
  games: GameEntry[];
  versions: VersionEntry[];
}

export interface DiscoveredVersionCandidate {
  name: string;
  path: string;
  kind: string;
}

export interface DiscoveredGameCandidate {
  name: string;
  game_dir: string;
  game_exe: string | null;
}

export interface LocalDiscoveryResult {
  versions: DiscoveredVersionCandidate[];
  games: DiscoveredGameCandidate[];
}

export interface SandboxPaths {
  root: string;
  cache_dir: string;
  data_dir: string;
  logs_dir: string;
  cache_mb: number;
  data_mb: number;
  captured_pipelines_count?: number;
  has_host_pipelines?: boolean;
}

export interface GpuInfo {
  name: string;
  vendor_id: number;
  vendor_name: string;
  wave_hint: string;
  dedicated_vram_mb: number;
  budget_vram_mb: number;
  used_vram_mb: number;
}

export interface HardwareInfo {
  total_ram_mb: number;
  avail_ram_mb: number;
  logical_cpus: number;
  gpus: GpuInfo[];
  primary_gpu: GpuInfo | null;
  advisory_preset_id: string;
  advisory_reason: string;
}

export interface HardwarePreset {
  id: string;
  name: string;
  subtitle: string;
  env: Record<string, string>;
}

export interface BootstrapState {
  home_dir: string;
  config: LauncherConfig;
  hardware: HardwareInfo;
  presets: HardwarePreset[];
  is_busy: boolean;
}

export interface ScanGameResult {
  exes: string[];
  inside_victory_repo: boolean;
}

export type WarmMode = "all" | "hashes_file" | "warm_pipelines";

export interface WarmRequest {
  version_id: string;
  game_id: string | null;
  mode: WarmMode;
  custom_hashes_file: string | null;
  precompile: boolean;
  validate: boolean;
  no_gpu: boolean;
  host_wave: number | null;
  view_limit: number | null;
  jobs: number | null;
  fast_shader_scan: boolean;
}

export interface StartTaskResponse {
  task_id: string;
  warnings: string[];
  log_path: string | null;
  exe_path: string;
  args: string[];
  env_keys: string[];
}

export interface TaskOutputEvent {
  task_id: string;
  stream: string;
  line: string;
}

export interface WarmProgressEvent {
  task_id: string;
  wave: number | null;
  translated_so_far: number;
  elapsed_secs: number;
  done: boolean;
  summary_line: string | null;
}

export interface TaskFinishedEvent {
  task_id: string;
  kind: string;
  exit_code: number;
  cancelled: boolean;
  log_path: string | null;
}

export interface LogFileItem {
  name: string;
  path: string;
  size_bytes: number;
  modified_epoch: number;
}

export interface FrameSample {
  fps: number;
  frame_ms: number;
  preparing_ms: number;
  copies_ms: number;
  textures_ms: number;
  gpu_ms: number;
  copy_back_ms: number;
  draws: number;
  dropped_pipeline: number;
  being_made: number;
  dropped_indirect: number;
  heap_buffers_ms: number;
}

export interface UntranslatedShader {
  stage: string;
  hash: string;
  error: string;
  warmable?: boolean;
}

export interface RefusedPso {
  shaders: string;
  error: string;
  details: string;
}

export interface ScriptPresetPreview {
  script_name: string;
  env: Record<string, string>;
}

export interface ShaderCacheStats {
  shader_cache_files: number;
  known_shaders_kb: number;
  captured_pipelines_count: number;
  has_host_pipelines: boolean;
}

export interface LogSummary {
  file_name: string;
  total_lines: number;
  samples: FrameSample[];
  avg_fps: number;
  min_fps: number;
  max_fps: number;
  gameplay_samples_count?: number;
  gameplay_avg_fps?: number;
  gameplay_min_fps?: number;
  gameplay_max_fps?: number;
  avg_frame_ms: number;
  avg_copies_ms: number;
  avg_heap_buffers_ms: number;
  avg_heap_textures_ms: number;
  avg_gpu_ms: number;
  avg_copy_back_ms: number;
  peak_vram_used_mb: number;
  min_vram_budget_mb: number;
  peak_shared_mb: number;
  min_free_ram_mb: number;
  min_commit_left_mb: number;
  peak_ram_load_percent?: number | null;
  card_buffers_min_kb?: number | null;
  card_buffers_max_mb?: number | null;
  early_pipelines_total: number | null;
  early_pipelines_started_max: number;
  max_dropped_pipeline: number;
  max_dropped_indirect: number;
  untracked_snapshots_ms: number;
  card_cpu_snapshot_mb?: number;
  card_wait_ms?: number;
  avg_thin_ms?: number;
  peak_card_copies_mb?: number;
  texture_oom_warnings?: number;
  suggested_fix?: string | null;
  crash_detected?: boolean;
  crash_log_path?: string | null;
  crash_dump_path?: string | null;
  crash_reason?: string | null;
  engine_warnings?: string[];
  untranslated_shaders: UntranslatedShader[];
  non_warmable_shader_count?: number;
  refused_psos: RefusedPso[];
  driver_errors: string[];
  shader_hashes_to_warm: string[];
  headline: string;
  findings: string[];
  recommendation: string;
}
