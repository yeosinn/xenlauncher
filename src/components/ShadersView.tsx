import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  Flame,
  FolderOpen,
  Layers,
  Square,
} from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { api, formatError, pickFile } from "../lib/tauri";
import type {
  GameEntry,
  HardwareInfo,
  SandboxPaths,
  ShaderCacheStats,
  VersionEntry,
  WarmMode,
  WarmProgressEvent,
  WarmRequest,
} from "../types/launcher";
import { ColorConsole } from "./ui/ColorConsole";
import { CustomSelect } from "./ui/CustomSelect";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface ShadersViewProps {
  version: VersionEntry | null;
  game: GameEntry | null;
  hardware: HardwareInfo | null;
  sandbox: SandboxPaths | null;
  activeTaskKind: string | null;
  warmProgress: WarmProgressEvent | null;
  outputLines: string[];
  suggestedHashesPath: string | null;
  onStartWarm: (req: WarmRequest, chainWarmPipelines?: boolean) => Promise<void>;
  onCancelTask: () => Promise<void>;
}

export function ShadersView({
  version,
  game,
  hardware,
  sandbox,
  activeTaskKind,
  warmProgress,
  outputLines,
  suggestedHashesPath,
  onStartWarm,
  onCancelTask,
}: ShadersViewProps) {
  const [mode, setMode] = useState<WarmMode>("all");
  const [hashesFile, setHashesFile] = useState("");
  const [precompile, setPrecompile] = useState(true);
  const [noGpu, setNoGpu] = useState(false);
  const [validate, setValidate] = useState(false);
  const [jobs, setJobs] = useState<string>("");
  const [hostWave, setHostWave] = useState<string>("auto");
  const [viewLimit, setViewLimit] = useState<string>("999999");
  const [fastShaderScan, setFastShaderScan] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [cacheStats, setCacheStats] = useState<ShaderCacheStats | null>(null);

  useEffect(() => {
    if (!version) {
      setCacheStats(null);
      return;
    }
    let cancelled = false;
    void api
      .getShaderCacheStats(version.id, game?.id ?? null)
      .then((st) => {
        if (!cancelled) setCacheStats(st);
      })
      .catch(() => {
        if (!cancelled) setCacheStats(null);
      });
    return () => {
      cancelled = true;
    };
  }, [version?.id, game?.id, sandbox?.cache_mb, warmProgress?.done]);

  useEffect(() => {
    if (suggestedHashesPath) {
      setMode("hashes_file");
      setHashesFile(suggestedHashesPath);
    }
  }, [suggestedHashesPath]);

  useEffect(() => {
    if (!hardware?.primary_gpu) return;
    if (hardware.primary_gpu.vendor_id === 0x10de) {
      setHostWave("32");
    } else if (hardware.primary_gpu.vendor_id === 0x1002) {
      setHostWave("64");
    }
  }, [hardware]);

  const handleBrowseHashes = async () => {
    const file = await pickFile("Selecciona fichero de hashes (.txt)", [
      { name: "Texto", extensions: ["txt"] },
    ]);
    if (file) setHashesFile(file);
  };

  const handleRunWarm = async (chainPipelines = false) => {
    if (!version) return;
    setErrorMsg(null);
    const parsedJobs = jobs.trim() ? Number.parseInt(jobs.trim(), 10) : null;
    const parsedWave =
      noGpu && hostWave !== "auto" ? Number.parseInt(hostWave, 10) : null;
    const parsedView =
      noGpu && viewLimit.trim()
        ? Number.parseInt(viewLimit.trim(), 10)
        : null;

    try {
      await onStartWarm(
        {
          version_id: version.id,
          game_id: game?.id ?? null,
          mode: chainPipelines ? "all" : mode,
          custom_hashes_file: !chainPipelines && mode === "hashes_file" ? hashesFile : null,
          precompile,
          validate,
          no_gpu: noGpu,
          host_wave: parsedWave,
          view_limit: parsedView,
          jobs: parsedJobs && parsedJobs > 0 ? parsedJobs : null,
          fast_shader_scan: fastShaderScan,
        },
        chainPipelines,
      );
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  if (!version) {
    return (
      <div className="flex h-full items-center justify-center px-6 text-xs text-zinc-400">
        Añade y selecciona primero una versión en{" "}
        <strong className="ml-1 text-zinc-200">Versiones</strong>.
      </div>
    );
  }

  const caps = version.capabilities;
  const isCoolFox = Boolean(caps.supports_shaders_cmd);
  const canAnyWarm =
    caps.supports_translate || Boolean(caps.supports_shaders_cmd) || Boolean(caps.supports_warm_cmd);
  const isWarming = activeTaskKind === "warm";
  const isBusyOther = activeTaskKind !== null && !isWarming;
  const rate =
    warmProgress &&
    warmProgress.elapsed_secs > 0.5 &&
    warmProgress.translated_so_far > 0
      ? Math.round(warmProgress.translated_so_far / warmProgress.elapsed_secs)
      : null;

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.2 }}
      className="flex h-full w-full flex-col overflow-y-auto border-t border-white/[0.06] px-8 py-6 pb-28"
    >
      <div className="mx-auto flex w-full max-w-5xl flex-col gap-6">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-white">
              Estudio de Shaders
            </h1>
            <p className="mt-1 text-xs text-zinc-400">
              Compila shaders por adelantado para{" "}
              <strong className="text-zinc-200">{version.name}</strong>{" "}
              {version.shared_cache_key
                ? "(caché compartida entre builds compatibles)."
                : "dentro de su caché aislada."}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {cacheStats && (
              <span className="rounded-xl border border-white/[0.08] bg-white/[0.03] px-3 py-2 text-[11px] text-zinc-300 tabular-nums">
                {cacheStats.shader_cache_files.toLocaleString()} shaders en caché ·{" "}
                {cacheStats.captured_pipelines_count.toLocaleString()} pipelines
                {cacheStats.known_shaders_kb > 0 ? ` · libro ${cacheStats.known_shaders_kb} KB` : ""}
              </span>
            )}
            {sandbox && (
              <button
                type="button"
                onClick={() => void api.openFolderInExplorer(sandbox.cache_dir)}
                className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3.5 py-2 text-xs text-zinc-200 transition hover:bg-white/[0.09]"
              >
                <FolderOpen className="h-3.5 w-3.5 text-zinc-400" />
                Caché ({sandbox.cache_mb} MB)
              </button>
            )}
          </div>
        </div>

        {!canAnyWarm ? (
          <div className="flex items-center gap-3 rounded-2xl border border-amber-500/25 bg-amber-500/10 p-5 text-xs text-amber-200">
            <AlertTriangle className="h-5 w-5 shrink-0 text-amber-400" />
            <span>
              Esta versión (<strong>{version.name}</strong>) no expone comandos
              de precalentado por CLI.
            </span>
          </div>
        ) : (
          <div className="grid gap-6 lg:grid-cols-[1fr_320px]">
            {/* Left Options Column */}
            <div className="space-y-5">
              <div className={`grid gap-3 ${caps.supports_warm_cmd ? "sm:grid-cols-3" : "sm:grid-cols-2"}`}>
                <button
                  type="button"
                  onClick={() => setMode("all")}
                  className={`rounded-2xl border p-4 text-left transition ${
                    mode === "all"
                      ? "border-white/25 bg-white/[0.09]"
                      : "border-white/[0.07] bg-white/[0.02] hover:bg-white/[0.05]"
                  }`}
                >
                  <div className="flex items-center gap-2 text-xs font-semibold text-white">
                    <Layers className="h-4 w-4 text-zinc-300" />
                    {isCoolFox ? "Shaders (shaders)" : "Juego completo"}
                  </div>
                  <p className="mt-1 text-[11px] text-zinc-400">
                    Traduce todo {game ? `(${game.name})` : "el título"}.
                  </p>
                </button>

                {caps.supports_warm_cmd && (
                  <button
                    type="button"
                    onClick={() => setMode("warm_pipelines")}
                    className={`rounded-2xl border p-4 text-left transition ${
                      mode === "warm_pipelines"
                        ? "border-white/25 bg-white/[0.09]"
                        : "border-white/[0.07] bg-white/[0.02] hover:bg-white/[0.05]"
                    }`}
                  >
                    <div className="flex items-center gap-2 text-xs font-semibold text-white">
                      <Cpu className="h-4 w-4 text-emerald-300" />
                      Pipelines (warm --used)
                    </div>
                    <p className="mt-1 text-[11px] text-zinc-400">
                      {(sandbox?.captured_pipelines_count ?? 0) > 0
                        ? `${sandbox?.captured_pipelines_count} pipelines capturados listos para precompilar.`
                        : "Compila los pipelines guardados tras abrir el juego."}
                    </p>
                  </button>
                )}

                <button
                  type="button"
                  disabled={!caps.supports_warm}
                  onClick={() => setMode("hashes_file")}
                  className={`rounded-2xl border p-4 text-left transition disabled:opacity-40 ${
                    mode === "hashes_file"
                      ? "border-white/25 bg-white/[0.09]"
                      : "border-white/[0.07] bg-white/[0.02] hover:bg-white/[0.05]"
                  }`}
                >
                  <div className="flex items-center gap-2 text-xs font-semibold text-white">
                    <Flame className="h-4 w-4 text-amber-300" />
                    Hashes desde log (.txt)
                  </div>
                  <p className="mt-1 text-[11px] text-zinc-400">
                    Solo hashes concretos que fallaron al jugar.
                  </p>
                </button>
              </div>

              {mode === "hashes_file" && (
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={hashesFile}
                    onChange={(e) => setHashesFile(e.target.value)}
                    placeholder="Ruta a hashes.txt"
                    className="flex-1 rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2.5 font-mono text-xs text-zinc-100 outline-none focus:border-white/25"
                  />
                  <button
                    type="button"
                    onClick={() => void handleBrowseHashes()}
                    className="rounded-xl border border-white/[0.1] bg-white/[0.06] px-4 py-2 text-xs font-medium text-zinc-100 hover:bg-white/[0.12]"
                  >
                    Elegir
                  </button>
                </div>
              )}

              <div className="space-y-2.5 border-t border-white/[0.06] pt-4">
                <ToggleSwitch
                  disabled={!caps.supports_precompile}
                  checked={precompile && caps.supports_precompile}
                  onChange={setPrecompile}
                  label="Precompilar pipelines en GPU"
                  description={
                    caps.supports_precompile
                      ? "Evita tirones al generar el PSO real del controlador gráfico."
                      : "No soportado por esta versión."
                  }
                />

                <ToggleSwitch
                  disabled={!caps.supports_no_gpu}
                  checked={noGpu && caps.supports_no_gpu}
                  onChange={setNoGpu}
                  label="Modo offline sin usar GPU (--no-gpu)"
                  description={
                    caps.supports_no_gpu
                      ? "Prepara DXIL sin abrir la tarjeta gráfica (ideal para compartir caché)."
                      : "No soportado por esta versión."
                  }
                />

                {caps.supports_validate && (
                  <ToggleSwitch
                    checked={validate}
                    onChange={setValidate}
                    label="Validar DXIL (--validate)"
                    description="Verificación adicional del shader traducido."
                  />
                )}

                {caps.supports_translate_paths !== false && (
                  <ToggleSwitch
                    checked={fastShaderScan}
                    tone="emerald"
                    onChange={setFastShaderScan}
                    label="Escaneo rápido (solo archivos de shaders)"
                    description="Apunta a shaders.rpf y ejecutables evitando leer decenas de GB de mapas y texturas (.ttpf / audio / levels)."
                  />
                )}
              </div>

              {(caps.supports_jobs || (noGpu && caps.supports_no_gpu)) && (
                <div className="grid gap-3 border-t border-white/[0.06] pt-4 sm:grid-cols-2">
                  {caps.supports_jobs && (
                    <div>
                      <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                        Hilos de compilación (`--jobs`)
                      </label>
                      <input
                        type="number"
                        min={1}
                        max={64}
                        value={jobs}
                        onChange={(e) => setJobs(e.target.value)}
                        placeholder="Automático"
                        className="w-full rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2.5 text-xs text-white outline-none tabular-nums"
                      />
                    </div>
                  )}

                  {noGpu && caps.supports_no_gpu && (
                    <div>
                      <label className="mb-1.5 flex items-center gap-1.5 text-xs font-medium text-zinc-300">
                        <Cpu className="h-3.5 w-3.5 text-zinc-400" />
                        Wave objetivo
                      </label>
                      <CustomSelect
                        value={hostWave}
                        onChange={setHostWave}
                        options={[
                          { value: "auto", label: "Automático" },
                          { value: "32", label: "Wave 32 (NVIDIA)" },
                          { value: "64", label: "Wave 64 (AMD)" },
                        ]}
                      />
                    </div>
                  )}

                  {noGpu && caps.supports_no_gpu && (
                    <div>
                      <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                        View limit (`VICTORY_VIEW_LIMIT`)
                      </label>
                      <input
                        type="number"
                        value={viewLimit}
                        onChange={(e) => setViewLimit(e.target.value)}
                        className="w-full rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2.5 text-xs text-white outline-none tabular-nums"
                      />
                    </div>
                  )}
                </div>
              )}

              {errorMsg && <p className="text-xs text-rose-300">{errorMsg}</p>}
            </div>

            {/* Right Progress Studio Card */}
            <aside className="surface-panel flex flex-col justify-between gap-6 rounded-3xl p-6">
              <div className="space-y-5">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-semibold tracking-wider text-zinc-400 uppercase">
                    Progreso
                  </span>
                  {warmProgress?.done && (
                    <span className="flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-medium text-emerald-300">
                      <CheckCircle2 className="h-3 w-3" />
                      Completado
                    </span>
                  )}
                </div>

                <div className="space-y-4 tabular-nums">
                  <div>
                    <span className="block text-[11px] text-zinc-500">
                      Shaders traducidos
                    </span>
                    <span className="mt-1 block text-4xl font-semibold tracking-tight text-white">
                      {warmProgress
                        ? warmProgress.translated_so_far.toLocaleString()
                        : "0"}
                    </span>
                  </div>

                  <div className="grid grid-cols-2 gap-3 border-t border-white/[0.06] pt-4">
                    <div>
                      <span className="block text-[10px] text-zinc-500 uppercase">
                        Tiempo
                      </span>
                      <span className="mt-0.5 block text-lg font-medium text-zinc-200">
                        {warmProgress
                          ? `${warmProgress.elapsed_secs.toFixed(0)}s`
                          : "—"}
                      </span>
                    </div>
                    <div>
                      <span className="block text-[10px] text-zinc-500 uppercase">
                        Velocidad
                      </span>
                      <span className="mt-0.5 block text-lg font-medium text-zinc-200">
                        {rate ? `${rate}/s` : "—"}
                      </span>
                    </div>
                  </div>
                </div>

                {isWarming && (
                  <div className="space-y-2">
                    <div className="relative h-1.5 overflow-hidden rounded-full bg-white/[0.08]">
                      <div
                        style={{ backgroundColor: "var(--accent)" }}
                        className="animate-shimmer h-full w-1/2 rounded-full opacity-90"
                      />
                    </div>
                    {(!warmProgress || warmProgress.translated_so_far === 0) && (
                      <p className="text-[11px] text-zinc-400">
                        Leyendo contenedores de shaders desde disco (5–15 s antes del primer millar)...
                      </p>
                    )}
                  </div>
                )}

                {warmProgress?.summary_line && (
                  <p className="rounded-xl bg-white/[0.04] px-3 py-2 font-mono text-[10px] text-zinc-300">
                    {warmProgress.summary_line}
                  </p>
                )}
              </div>

              {isWarming ? (
                <button
                  type="button"
                  onClick={() => void onCancelTask()}
                  className="flex w-full items-center justify-center gap-2 rounded-2xl border border-rose-400/35 bg-rose-500/20 py-3 text-xs font-semibold text-rose-100 hover:bg-rose-500/30"
                >
                  <Square className="h-3.5 w-3.5 fill-current" />
                  Cancelar tarea
                </button>
              ) : (
                <div className="space-y-2">
                  <button
                    type="button"
                    disabled={isBusyOther || (!game && mode === "all")}
                    onClick={() => void handleRunWarm(false)}
                    className="btn-accent flex w-full items-center justify-center gap-2 rounded-2xl py-3 text-xs font-semibold text-white transition disabled:opacity-40"
                  >
                    <Flame className="h-4 w-4" />
                    Iniciar precalentamiento
                  </button>

                  {isCoolFox && caps.supports_warm_cmd && (
                    <button
                      type="button"
                      disabled={isBusyOther || !game}
                      onClick={() => void handleRunWarm(true)}
                      className="flex w-full items-center justify-center gap-2 rounded-2xl border border-emerald-400/25 bg-emerald-500/12 py-2.5 text-xs font-medium text-emerald-100 transition hover:bg-emerald-500/20 disabled:opacity-40"
                    >
                      <Layers className="h-3.5 w-3.5 text-emerald-300" />
                      Traducir + Precompilar todo (1 clic)
                    </button>
                  )}
                </div>
              )}
            </aside>
          </div>
        )}

        {outputLines.length > 0 && (
          <ColorConsole lines={outputLines} title="Consola del traductor" />
        )}
      </div>
    </motion.div>
  );
}
