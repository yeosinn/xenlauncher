import {
  Activity,
  AlertTriangle,
  Copy,
  ExternalLink,
  FileDown,
  FileText,
  Flame,
  GitCompareArrows,
  RefreshCw,
  Save,
  Sparkles,
} from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import {
  api,
  buildLogMarkdownSummary,
  formatBytes,
  formatError,
  pickFile,
  pickSaveFile,
} from "../lib/tauri";
import type {
  FrameSample,
  GameEntry,
  LogFileItem,
  LogSummary,
  VersionEntry,
} from "../types/launcher";

interface LogsViewProps {
  activeVersion: VersionEntry | null;
  activeGame: GameEntry | null;
  preselectedLogPath: string | null;
  lastFinishedTaskEpoch?: string | null;
  onSendHashesToWarm: (hashesFilePath: string) => void;
  onNavigateShaders: () => void;
  onApplyRecommendedPreset: (presetOverride?: string) => Promise<void>;
}

function InteractiveFpsChart({ samples }: { samples: FrameSample[] }) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  if (samples.length < 2) return null;

  const width = 640;
  const height = 140;
  const padX = 8;
  const padY = 14;
  const maxFps = Math.max(30, ...samples.map((s) => s.fps)) * 1.1;

  const points = samples.map((s, idx) => {
    const x =
      padX + (idx / Math.max(1, samples.length - 1)) * (width - padX * 2);
    const y =
      height -
      padY -
      (Math.max(0, s.fps) / maxFps) * (height - padY * 2);
    return { x, y, sample: s };
  });

  const linePath = points
    .map((p, i) => `${i === 0 ? "M" : "L"}${p.x.toFixed(1)},${p.y.toFixed(1)}`)
    .join(" ");
  const areaPath = `${linePath} L${points[points.length - 1].x.toFixed(1)},${height - padY} L${points[0].x.toFixed(1)},${height - padY} Z`;

  const hovered = hoverIdx !== null ? points[hoverIdx] : null;

  return (
    <div className="space-y-3 border-t border-white/[0.06] pt-5">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <span className="font-medium text-zinc-200">
          Curva de FPS ({samples.length} muestras)
        </span>
        {hovered ? (
          <span className="font-mono text-[11px] text-zinc-200 tabular-nums">
            {hovered.sample.fps.toFixed(1)} FPS ·{" "}
            {hovered.sample.frame_ms.toFixed(1)} ms · GPU{" "}
            {hovered.sample.gpu_ms.toFixed(1)} ms · draws {hovered.sample.draws}
          </span>
        ) : (
          <span className="text-[11px] text-zinc-500 tabular-nums">
            Pasa el ratón para inspeccionar muestras
          </span>
        )}
      </div>

      <svg
        viewBox={`0 0 ${width} ${height}`}
        className="h-36 w-full cursor-crosshair overflow-visible"
        preserveAspectRatio="none"
        onMouseLeave={() => setHoverIdx(null)}
        onMouseMove={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          const relX = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
          const idx = Math.round(relX * (samples.length - 1));
          setHoverIdx(idx);
        }}
      >
        <defs>
          <linearGradient id="fpsEditorialFill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="var(--accent)" stopOpacity="0.35" />
            <stop offset="100%" stopColor="var(--accent)" stopOpacity="0.0" />
          </linearGradient>
        </defs>
        <line
          x1={padX}
          y1={height - padY}
          x2={width - padX}
          y2={height - padY}
          stroke="rgba(255,255,255,0.08)"
          strokeDasharray="4 4"
        />
        <path d={areaPath} fill="url(#fpsEditorialFill)" />
        <path
          d={linePath}
          fill="none"
          stroke="var(--accent)"
          strokeWidth="2.2"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
        {hovered && (
          <>
            <line
              x1={hovered.x}
              y1={padY}
              x2={hovered.x}
              y2={height - padY}
              stroke="rgba(255,255,255,0.2)"
              strokeDasharray="3 3"
            />
            <circle
              cx={hovered.x}
              cy={hovered.y}
              r="4"
              fill="#ffffff"
              stroke="var(--accent)"
              strokeWidth="2"
            />
          </>
        )}
      </svg>
    </div>
  );
}

function FrameTimeBreakdown({ summary }: { summary: LogSummary }) {
  const gpu = Math.max(0, summary.avg_gpu_ms);
  const copies = Math.max(0, summary.avg_copies_ms);
  const copyBack = Math.max(0, summary.avg_copy_back_ms);
  const heaps = Math.max(
    0,
    summary.avg_heap_buffers_ms + summary.avg_heap_textures_ms,
  );
  const total = Math.max(0.1, gpu + copies + copyBack + heaps);

  const segments = [
    { label: "GPU", ms: gpu, pct: (gpu / total) * 100, color: "#6366f1" },
    { label: "Copias entrada", ms: copies, pct: (copies / total) * 100, color: "#10b981" },
    { label: "Copy-back CPU", ms: copyBack, pct: (copyBack / total) * 100, color: "#f59e0b" },
    { label: "Heaps D3D12", ms: heaps, pct: (heaps / total) * 100, color: "#f43f5e" },
  ];

  return (
    <div className="space-y-3 border-t border-white/[0.06] pt-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="block text-xs font-medium text-zinc-200">
          Desglose medio por frame ({summary.avg_frame_ms.toFixed(1)} ms)
        </span>
        {((summary.avg_thin_ms ?? 0) >= 50 || (summary.peak_card_copies_mb ?? 0) > 0) && (
          <span className="text-[11px] font-mono text-amber-300/90">
            {(summary.avg_thin_ms ?? 0) >= 50
              ? `THIN CPU ${summary.avg_thin_ms!.toFixed(0)} ms`
              : ""}
            {(summary.avg_thin_ms ?? 0) >= 50 && (summary.peak_card_copies_mb ?? 0) > 0
              ? " · "
              : ""}
            {(summary.peak_card_copies_mb ?? 0) > 0
              ? `Copias GPU ${summary.peak_card_copies_mb} MB`
              : ""}
          </span>
        )}
      </div>

      <div className="flex h-2.5 w-full overflow-hidden rounded-full bg-white/[0.06]">
        {segments.map((seg) => (
          <div
            key={seg.label}
            style={{ width: `${seg.pct.toFixed(1)}%`, backgroundColor: seg.color }}
            className="transition-all duration-300"
            title={`${seg.label}: ${seg.ms.toFixed(1)} ms`}
          />
        ))}
      </div>

      <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-[11px] text-zinc-300 tabular-nums">
        {segments.map((seg) => (
          <span key={seg.label} className="flex items-center gap-1.5">
            <span
              style={{ backgroundColor: seg.color }}
              className="h-2 w-2 rounded-full"
            />
            <span className="text-zinc-400">{seg.label}:</span>
            <strong className="font-medium text-white">{seg.ms.toFixed(1)} ms</strong>
          </span>
        ))}
      </div>
    </div>
  );
}

export function LogsView({
  activeVersion,
  activeGame,
  preselectedLogPath,
  lastFinishedTaskEpoch,
  onSendHashesToWarm,
  onNavigateShaders,
  onApplyRecommendedPreset,
}: LogsViewProps) {
  const [viewMode, setViewMode] = useState<"single" | "compare">("single");
  const [logs, setLogs] = useState<LogFileItem[]>([]);
  const [selectedPath, setSelectedPath] = useState<string>("");
  const [summary, setSummary] = useState<LogSummary | null>(null);
  const [compareAPath, setCompareAPath] = useState<string>("");
  const [compareBPath, setCompareBPath] = useState<string>("");
  const [compareASummary, setCompareASummary] = useState<LogSummary | null>(null);
  const [compareBSummary, setCompareBSummary] = useState<LogSummary | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const summaryCacheRef = useRef<Map<string, LogSummary>>(new Map());

  const analyzeCached = async (path: string, bypassCache = false): Promise<LogSummary> => {
    if (!bypassCache) {
      const hit = summaryCacheRef.current.get(path);
      if (hit) return hit;
    }
    const parsed = await api.analyzeLog(path);
    summaryCacheRef.current.set(path, parsed);
    return parsed;
  };

  const runAnalyze = async (path: string, bypassCache = false) => {
    setSelectedPath(path);
    const hit = !bypassCache ? summaryCacheRef.current.get(path) : undefined;
    if (hit) {
      setSummary(hit);
      setErrorMsg(null);
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      setSummary(await analyzeCached(path, bypassCache));
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setLoading(false);
    }
  };

  const loadLogList = async () => {
    try {
      const items = await api.listVersionLogs(activeVersion?.id ?? null);
      setLogs(items);
      if (items[0] && (!selectedPath || !items.some((x) => x.path === selectedPath)) && !preselectedLogPath) {
        void runAnalyze(items[0].path);
      }
      if (!compareAPath && items[1]) {
        setCompareAPath(items[1].path);
      } else if (!compareAPath && items[0]) {
        setCompareAPath(items[0].path);
      }
      if (!compareBPath && items[0]) {
        setCompareBPath(items[0].path);
      }
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  useEffect(() => {
    setSelectedPath("");
    void loadLogList();
  }, [activeVersion?.id, lastFinishedTaskEpoch]);

  useEffect(() => {
    if (viewMode !== "compare") return;
    if (compareAPath) {
      void analyzeCached(compareAPath)
        .then(setCompareASummary)
        .catch((e) => setErrorMsg(formatError(e)));
    }
    if (compareBPath) {
      void analyzeCached(compareBPath)
        .then(setCompareBSummary)
        .catch((e) => setErrorMsg(formatError(e)));
    }
  }, [viewMode, compareAPath, compareBPath]);

  useEffect(() => {
    if (preselectedLogPath) {
      void runAnalyze(preselectedLogPath);
    }
  }, [preselectedLogPath]);

  const handleOpenExternal = async () => {
    const picked = await pickFile("Abrir archivo .log", [
      { name: "Logs", extensions: ["log", "txt"] },
    ]);
    if (picked) void runAnalyze(picked);
  };

  const handleSaveHashes = async (andOpenWarm: boolean) => {
    if (!summary || summary.shader_hashes_to_warm.length === 0) return;
    const dest = await pickSaveFile(
      "Guardar hashes para --warm",
      "hashes-from-log.txt",
      [{ name: "Texto", extensions: ["txt"] }],
    );
    if (!dest) return;
    try {
      const count = await api.saveHashesFile(dest, summary.shader_hashes_to_warm);
      setStatusMsg(`Guardados ${count} hashes únicos.`);
      if (andOpenWarm) onSendHashesToWarm(dest);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleCopyMarkdown = async () => {
    if (!summary) return;
    const md = buildLogMarkdownSummary(
      summary,
      activeVersion?.name ?? "Desconocida",
      activeGame?.name ?? "Sin juego",
    );
    try {
      await navigator.clipboard.writeText(md);
      setStatusMsg("Resumen copiado al portapapeles.");
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleOpenCrash = async () => {
    if (!summary?.crash_log_path || !activeVersion) return;
    setErrorMsg(null);
    try {
      await api.openCrashLog(
        activeVersion.id,
        activeGame?.id ?? null,
        summary.crash_log_path,
      );
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleExportBundle = async () => {
    if (!summary || !selectedPath || !activeVersion) return;
    const base = summary.file_name.replace(/\.log$/i, "");
    const dest = await pickSaveFile(
      "Exportar paquete diagnóstico (.zip)",
      `diag-${base}.zip`,
      [{ name: "ZIP", extensions: ["zip"] }],
    );
    if (!dest) return;
    setErrorMsg(null);
    try {
      const bytes = await api.exportDiagnosticBundle(
        activeVersion.id,
        activeGame?.id ?? null,
        selectedPath,
        dest,
      );
      setStatusMsg(`Paquete diagnóstico exportado (${formatBytes(bytes)}).`);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.2 }}
      className="flex h-full w-full overflow-hidden border-t border-white/[0.06]"
    >
      {/* Left History Rail */}
      <aside className="flex w-72 shrink-0 flex-col border-r border-white/[0.06] bg-black/20">
        <div className="flex items-center justify-between px-4 py-3.5">
          <span className="text-xs font-semibold text-zinc-200">
            Sesiones ({logs.length})
          </span>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setViewMode((m) => (m === "single" ? "compare" : "single"))}
              title="Comparar dos sesiones A vs B"
              className={`flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium transition ${
                viewMode === "compare"
                  ? "bg-indigo-500/25 text-indigo-100"
                  : "text-zinc-300 hover:bg-white/[0.08]"
              }`}
            >
              <GitCompareArrows className="h-3.5 w-3.5" />
              A/B
            </button>
            <button
              type="button"
              onClick={() => {
                summaryCacheRef.current.clear();
                void loadLogList();
                if (selectedPath) void runAnalyze(selectedPath, true);
              }}
              title="Refrescar"
              className="rounded-lg p-1.5 text-zinc-400 hover:bg-white/[0.07] hover:text-white"
            >
              <RefreshCw className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => void handleOpenExternal()}
              title="Abrir archivo .log"
              className="rounded-lg bg-white/[0.08] px-2.5 py-1 text-[11px] font-medium text-zinc-100 hover:bg-white/[0.15]"
            >
              Abrir...
            </button>
          </div>
        </div>

        <div className="flex-1 space-y-1 overflow-y-auto px-2.5 pb-24">
          {logs.map((l) => {
            const selected = viewMode === "single" && selectedPath === l.path;
            const isA = viewMode === "compare" && compareAPath === l.path;
            const isB = viewMode === "compare" && compareBPath === l.path;
            return (
              <button
                key={l.path}
                type="button"
                onClick={() => {
                  if (viewMode === "compare") {
                    if (!compareAPath) setCompareAPath(l.path);
                    else if (compareBPath !== l.path) {
                      setCompareAPath(compareBPath);
                      setCompareBPath(l.path);
                    }
                  } else {
                    void runAnalyze(l.path);
                  }
                }}
                className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left transition ${
                  selected || isA || isB
                    ? "bg-white/[0.1] text-white"
                    : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
                }`}
              >
                <FileText className="h-3.5 w-3.5 shrink-0 opacity-70" />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-xs font-medium">{l.name}</p>
                  <p className="truncate text-[10px] text-zinc-500 tabular-nums">
                    {formatBytes(l.size_bytes)}
                    {isA ? " · A" : isB ? " · B" : ""}
                  </p>
                </div>
              </button>
            );
          })}

          {logs.length === 0 && (
            <p className="px-3 py-8 text-center text-xs text-zinc-500">
              Arrastra un .log aquí o abre uno con &quot;Abrir...&quot;.
            </p>
          )}
        </div>
      </aside>

      {/* Right Diagnostic Canvas */}
      <div className="flex-1 overflow-y-auto px-8 py-6 pb-28">
        {statusMsg && (
          <div className="mb-4 rounded-2xl border border-emerald-500/25 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200">
            {statusMsg}
          </div>
        )}
        {errorMsg && (
          <div className="mb-4 rounded-2xl border border-rose-500/25 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-200">
            {errorMsg}
          </div>
        )}

        {viewMode === "compare" ? (
          <div className="max-w-3xl space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h1 className="text-lg font-semibold text-white">
                  Comparador A vs B
                </h1>
                <p className="mt-0.5 text-xs text-zinc-400">
                  Elige dos sesiones en la lista o abajo para comparar FPS, copy-back y descartes.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setViewMode("single")}
                className="rounded-xl border border-white/[0.1] bg-white/[0.05] px-3.5 py-2 text-xs text-zinc-200 hover:bg-white/[0.1]"
              >
                Volver a análisis
              </button>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <label className="block space-y-1.5 text-xs">
                <span className="font-medium text-zinc-400">Sesión A (Base)</span>
                <select
                  value={compareAPath}
                  onChange={(e) => setCompareAPath(e.target.value)}
                  className="w-full rounded-xl border border-white/[0.1] bg-black/50 px-3 py-2 text-xs text-white outline-none"
                >
                  {logs.map((l) => (
                    <option key={l.path} value={l.path}>
                      {l.name} ({formatBytes(l.size_bytes)})
                    </option>
                  ))}
                </select>
              </label>

              <label className="block space-y-1.5 text-xs">
                <span className="font-medium text-zinc-400">Sesión B (Nueva)</span>
                <select
                  value={compareBPath}
                  onChange={(e) => setCompareBPath(e.target.value)}
                  className="w-full rounded-xl border border-white/[0.1] bg-black/50 px-3 py-2 text-xs text-white outline-none"
                >
                  {logs.map((l) => (
                    <option key={l.path} value={l.path}>
                      {l.name} ({formatBytes(l.size_bytes)})
                    </option>
                  ))}
                </select>
              </label>
            </div>

            {compareASummary && compareBSummary ? (
              <div className="overflow-hidden rounded-3xl border border-white/[0.08] bg-white/[0.03] text-xs tabular-nums">
                <div className="grid grid-cols-4 border-b border-white/[0.06] px-5 py-3 font-semibold text-zinc-400">
                  <span>Métrica</span>
                  <span>A · {compareASummary.file_name}</span>
                  <span>B · {compareBSummary.file_name}</span>
                  <span>Diferencia (B vs A)</span>
                </div>
                {(
                  [
                    {
                      label: "FPS promedio",
                      a: compareASummary.avg_fps,
                      b: compareBSummary.avg_fps,
                      unit: " FPS",
                      higherBetter: true,
                    },
                    {
                      label: "Frame medio",
                      a: compareASummary.avg_frame_ms,
                      b: compareBSummary.avg_frame_ms,
                      unit: " ms",
                      higherBetter: false,
                    },
                    {
                      label: "GPU media",
                      a: compareASummary.avg_gpu_ms,
                      b: compareBSummary.avg_gpu_ms,
                      unit: " ms",
                      higherBetter: false,
                    },
                    {
                      label: "Copy-back medio",
                      a: compareASummary.avg_copy_back_ms,
                      b: compareBSummary.avg_copy_back_ms,
                      unit: " ms",
                      higherBetter: false,
                    },
                    {
                      label: "Espera card máx",
                      a: compareASummary.card_wait_ms ?? 0,
                      b: compareBSummary.card_wait_ms ?? 0,
                      unit: " ms",
                      higherBetter: false,
                    },
                    {
                      label: "Draws descartados",
                      a: compareASummary.max_dropped_pipeline,
                      b: compareBSummary.max_dropped_pipeline,
                      unit: "",
                      higherBetter: false,
                      integer: true,
                    },
                    {
                      label: "VRAM pico",
                      a: compareASummary.peak_vram_used_mb,
                      b: compareBSummary.peak_vram_used_mb,
                      unit: " MB",
                      higherBetter: false,
                      integer: true,
                    },
                  ] as {
                    label: string;
                    a: number;
                    b: number;
                    unit: string;
                    higherBetter: boolean;
                    integer?: boolean;
                  }[]
                ).map((row) => {
                  const diff = row.b - row.a;
                  const good = row.higherBetter ? diff > 0.05 : diff < -0.05;
                  const bad = row.higherBetter ? diff < -0.05 : diff > 0.05;
                  const fmt = (n: number) =>
                    row.integer ? Math.round(n).toLocaleString() : n.toFixed(1);
                  const sign = diff > 0 ? "+" : "";
                  return (
                    <div
                      key={row.label}
                      className="grid grid-cols-4 items-center border-b border-white/[0.05] px-5 py-3 last:border-b-0"
                    >
                      <span className="text-zinc-400">{row.label}</span>
                      <span className="text-zinc-200">
                        {fmt(row.a)}
                        {row.unit}
                      </span>
                      <span className="font-medium text-white">
                        {fmt(row.b)}
                        {row.unit}
                      </span>
                      <span
                        className={`font-semibold ${
                          good
                            ? "text-emerald-300"
                            : bad
                              ? "text-rose-300"
                              : "text-zinc-400"
                        }`}
                      >
                        {sign}
                        {fmt(diff)}
                        {row.unit}
                      </span>
                    </div>
                  );
                })}
              </div>
            ) : (
              <p className="py-12 text-center text-xs text-zinc-400">
                Selecciona dos archivos de log arriba para comparar.
              </p>
            )}
          </div>
        ) : !summary ? (
          <div className="flex h-full flex-col items-center justify-center text-center">
            <Activity className="mb-3 h-8 w-8 text-zinc-600" />
            <p className="text-sm font-medium text-zinc-300">
              {loading ? "Analizando archivo..." : "Selecciona o suelta un .log"}
            </p>
            <p className="mt-1 max-w-sm text-xs text-zinc-500">
              Diagnóstico automático de cuellos CPU/GPU, memoria y extracción de
              shaders para recalentar.
            </p>
          </div>
        ) : (
          <div className="max-w-3xl space-y-6">
            {/* Crash / Memory Alert */}
            {summary.crash_detected && (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-3xl border border-rose-500/35 bg-rose-500/12 px-5 py-4 text-xs text-rose-100">
                <div className="flex items-start gap-3">
                  <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-rose-400" />
                  <div>
                    <p className="font-semibold text-white">
                      {summary.crash_reason ?? "Cierre inesperado / Crash detectado"}
                    </p>
                    <p className="mt-0.5 font-mono text-[11px] text-rose-200/80">
                      {summary.crash_log_path ?? summary.crash_dump_path ?? "BacktraceBreakpad registrado"}
                    </p>
                  </div>
                </div>
                {summary.crash_log_path && activeVersion && (
                  <button
                    type="button"
                    onClick={() => void handleOpenCrash()}
                    className="flex items-center gap-1.5 rounded-xl border border-rose-400/35 bg-rose-500/20 px-3.5 py-2 text-xs font-medium text-white hover:bg-rose-500/35"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    Abrir crash.log
                  </button>
                )}
              </div>
            )}

            {/* Automatic Plain-Spanish Verdict */}
            <div className="rounded-3xl border border-white/[0.08] bg-white/[0.03] p-5">
              <div className="flex items-start gap-3">
                <Sparkles
                  style={{ color: "var(--accent)" }}
                  className="mt-0.5 h-5 w-5 shrink-0"
                />
                <div className="min-w-0 flex-1">
                  <h1 className="text-base font-semibold text-white">
                    {summary.headline}
                  </h1>
                  {summary.findings.length > 0 && (
                    <ul className="mt-2 space-y-1 text-xs text-zinc-300">
                      {summary.findings.map((f) => (
                        <li key={f}>· {f}</li>
                      ))}
                    </ul>
                  )}
                  {(summary.engine_warnings?.length ?? 0) > 0 && (
                    <div className="mt-2.5 flex flex-wrap gap-1.5">
                      {summary.engine_warnings!.map((w) => (
                        <span
                          key={w}
                          className="rounded-lg border border-amber-400/25 bg-amber-500/10 px-2.5 py-1 text-[11px] text-amber-200"
                        >
                          {w}
                        </span>
                      ))}
                    </div>
                  )}
                  <p className="mt-2.5 text-xs font-medium text-zinc-200">
                    Siguiente paso: {summary.recommendation}
                  </p>
                </div>
              </div>
            </div>

            {/* Clean Hairline KPIs (No stacked boxes) */}
            <div className="grid grid-cols-2 gap-6 border-t border-white/[0.06] pt-5 sm:grid-cols-4 tabular-nums">
              <div>
                <p className="text-[11px] text-zinc-500">
                  {(summary.gameplay_samples_count ?? 0) >= 3
                    ? "FPS en juego"
                    : "FPS promedio"}
                </p>
                <p className="mt-1 text-2xl font-semibold text-white">
                  {summary.samples.length > 0
                    ? ((summary.gameplay_samples_count ?? 0) >= 3 && summary.gameplay_avg_fps
                        ? summary.gameplay_avg_fps
                        : summary.avg_fps
                      ).toFixed(1)
                    : "—"}
                </p>
                <p className="mt-0.5 text-[11px] text-zinc-400">
                  {summary.samples.length > 0
                    ? (summary.gameplay_samples_count ?? 0) >= 3 &&
                      Math.abs((summary.gameplay_avg_fps ?? summary.avg_fps) - summary.avg_fps) > 1.0
                      ? `Global ${summary.avg_fps.toFixed(1)} · ${summary.min_fps.toFixed(1)}–${summary.max_fps.toFixed(1)}`
                      : `${summary.min_fps.toFixed(1)} – ${summary.max_fps.toFixed(1)}`
                    : "Sin frames"}
                </p>
              </div>

              <div>
                <p className="text-[11px] text-zinc-500">VRAM pico</p>
                <p className="mt-1 text-2xl font-semibold text-white">
                  {summary.peak_vram_used_mb > 0
                    ? `${summary.peak_vram_used_mb} MB`
                    : "—"}
                </p>
                <p className="mt-0.5 text-[11px] text-zinc-400">
                  Shared {summary.peak_shared_mb} MB
                </p>
              </div>

              <div>
                <p className="text-[11px] text-zinc-500">Draws descartados</p>
                <p className="mt-1 text-2xl font-semibold text-white">
                  {summary.max_dropped_pipeline}
                </p>
                <p className="mt-0.5 text-[11px] text-zinc-400">
                  early{" "}
                  {summary.early_pipelines_total ??
                    summary.early_pipelines_started_max}
                </p>
              </div>

              <div>
                <p className="text-[11px] text-zinc-500">Fallos shader/PSO</p>
                <p className="mt-1 text-2xl font-semibold text-white">
                  {summary.untranslated_shaders.length +
                    summary.refused_psos.length}
                </p>
                <p className="mt-0.5 text-[11px] text-zinc-400">
                  RAM libre mín {summary.min_free_ram_mb} MB
                </p>
              </div>
            </div>

            {summary.samples.length > 1 && (
              <InteractiveFpsChart samples={summary.samples} />
            )}
            {summary.samples.length > 0 && (
              <FrameTimeBreakdown summary={summary} />
            )}

            {/* Action Strip */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-5 text-xs">
              <span className="text-zinc-500 tabular-nums">
                {summary.file_name} · {summary.total_lines.toLocaleString()} líneas
              </span>

              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => void handleCopyMarkdown()}
                  className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3.5 py-2 text-xs text-zinc-200 hover:bg-white/[0.09]"
                >
                  <Copy className="h-3.5 w-3.5" />
                  Copiar resumen
                </button>

                {selectedPath && activeVersion && (
                  <button
                    type="button"
                    onClick={() => void handleExportBundle()}
                    className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3.5 py-2 text-xs text-zinc-200 hover:bg-white/[0.09]"
                  >
                    <FileDown className="h-3.5 w-3.5" />
                    Exportar diagnóstico (.zip)
                  </button>
                )}

                {summary.suggested_fix === "apply_16gb_safe_preset" && activeVersion && (
                  <button
                    type="button"
                    onClick={() =>
                      void onApplyRecommendedPreset("xen-16gb-safe")
                        .then(() =>
                          setStatusMsg(
                            "Preset 'Xen · 16 GB RAM Anticolapso' aplicado a la versión activa.",
                          ),
                        )
                        .catch((e) => setErrorMsg(formatError(e)))
                    }
                    className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white"
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    Aplicar preset 16 GB Seguro
                  </button>
                )}

                {summary.suggested_fix === "apply_coolfox_preset" && activeVersion && (
                  <button
                    type="button"
                    onClick={() =>
                      void onApplyRecommendedPreset()
                        .then(() => setStatusMsg("Preset recomendado aplicado a la versión activa."))
                        .catch((e) => setErrorMsg(formatError(e)))
                    }
                    className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white"
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    Aplicar preset cool_fox
                  </button>
                )}

                {summary.suggested_fix === "warm_pipelines" && (
                  <button
                    type="button"
                    onClick={onNavigateShaders}
                    className="flex items-center gap-1.5 rounded-xl border border-emerald-400/30 bg-emerald-500/15 px-3.5 py-2 text-xs font-medium text-emerald-200 hover:bg-emerald-500/25"
                  >
                    <Flame className="h-3.5 w-3.5" />
                    Precompilar en Shaders
                  </button>
                )}

                {summary.shader_hashes_to_warm.length > 0 && (
                  <>
                    <button
                      type="button"
                      onClick={() => void handleSaveHashes(false)}
                      className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3.5 py-2 text-xs text-zinc-200 hover:bg-white/[0.09]"
                    >
                      <Save className="h-3.5 w-3.5" />
                      Guardar hashes ({summary.shader_hashes_to_warm.length})
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleSaveHashes(true)}
                      className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white"
                    >
                      <Flame className="h-3.5 w-3.5" />
                      Guardar y precalentar
                    </button>
                  </>
                )}
              </div>
            </div>

            {(summary.refused_psos.length > 0 ||
              summary.untranslated_shaders.length > 0 ||
              summary.driver_errors.length > 0) && (
              <div className="grid gap-5 border-t border-white/[0.06] pt-5 lg:grid-cols-2">
                {summary.refused_psos.length > 0 && (
                  <div>
                    <h2 className="mb-2.5 text-xs font-semibold text-amber-200">
                      PSOs rechazados ({summary.refused_psos.length})
                    </h2>
                    <div className="selectable max-h-52 space-y-2 overflow-y-auto pr-1 text-[11px]">
                      {summary.refused_psos.map((p, idx) => (
                        <div
                          key={`${p.shaders}-${idx}`}
                          className="rounded-xl border border-white/[0.06] bg-black/30 p-3"
                        >
                          <p className="font-mono text-zinc-200">[{p.shaders}]</p>
                          <p className="mt-0.5 text-rose-300">{p.error}</p>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {(summary.untranslated_shaders.length > 0 ||
                  summary.driver_errors.length > 0) && (
                  <div>
                    <h2 className="mb-2.5 text-xs font-semibold text-rose-200">
                      Shaders sin traducir / Driver
                    </h2>
                    <div className="selectable max-h-52 space-y-2 overflow-y-auto pr-1 text-[11px]">
                      {summary.untranslated_shaders.map((s, idx) => (
                        <div
                          key={`${s.hash}-${idx}`}
                          className="rounded-xl border border-white/[0.06] bg-black/30 p-3"
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <p className="font-mono text-zinc-200">
                              {s.stage || "shader"} · {s.hash}
                            </p>
                            <span
                              className={`rounded-md px-1.5 py-0.5 text-[10px] font-medium ${
                                s.warmable === false
                                  ? "bg-zinc-700/60 text-zinc-300"
                                  : "bg-emerald-500/20 text-emerald-200"
                              }`}
                            >
                              {s.warmable === false ? "Wave64 (motor)" : "Precalentable"}
                            </span>
                          </div>
                          <p className="mt-0.5 text-zinc-400">{s.error}</p>
                        </div>
                      ))}
                      {summary.driver_errors.map((err, idx) => (
                        <div
                          key={`drv-${idx}`}
                          className="rounded-xl border border-rose-500/20 bg-rose-500/10 p-3 font-mono text-rose-200"
                        >
                          {err}
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </motion.div>
  );
}
