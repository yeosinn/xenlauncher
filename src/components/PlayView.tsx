import {
  AlertTriangle,
  Check,
  CheckCircle2,
  EyeOff,
  Flame,
  FolderOpen,
  Gamepad2,
  ImagePlus,
  Loader2,
  Minus,
  MoreHorizontal,
  Pencil,
  Pin,
  Play,
  Plus,
  Radar,
  ShieldCheck,
  Square,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import viceHero from "../assets/vice-hero.jpg";
import {
  api,
  applyRecommendedPresetToVersion,
  formatError,
  nextLaunchWindowAction,
  pickFile,
  pickFolder,
} from "../lib/tauri";
import { extractLiveGameTelemetry } from "../lib/liveMetrics";
import type {
  DockTab,
  GameEntry,
  HardwareInfo,
  HardwarePreset,
  LaunchWindowAction,
  LauncherConfig,
  LocalDiscoveryResult,
  SandboxPaths,
  VersionEntry,
} from "../types/launcher";
import { ColorConsole } from "./ui/ColorConsole";
import { CustomSelect, type SelectOption } from "./ui/CustomSelect";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface PlayViewProps {
  config: LauncherConfig;
  hardware: HardwareInfo | null;
  presets: HardwarePreset[];
  activeVersion: VersionEntry | null;
  activeGame: GameEntry | null;
  sandbox: SandboxPaths | null;
  activeTaskKind: string | null;
  recentLines: string[];
  lastLogPath: string | null;
  onConfigChange: (cfg: LauncherConfig) => void;
  onStartGame: (diagMode: boolean) => Promise<void>;
  onCancelTask: () => Promise<void>;
  onNavigate: (tab: DockTab) => void;
  onOpenLastLog: (path: string) => void;
}

const EMPTY_GAME: GameEntry = {
  id: "",
  name: "",
  game_dir: "",
  game_exe: null,
  console_model: "series-x",
  extra_args: "",
  strict: false,
  cover_path: null,
  icon_data_url: null,
};

export function PlayView({
  config,
  hardware,
  presets,
  activeVersion,
  activeGame,
  sandbox,
  activeTaskKind,
  recentLines,
  lastLogPath,
  onConfigChange,
  onStartGame,
  onCancelTask,
  onNavigate,
  onOpenLastLog,
}: PlayViewProps) {
  const [diagMode, setDiagMode] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [editorOpen, setEditorOpen] = useState(false);
  const [draft, setDraft] = useState<GameEntry>(EMPTY_GAME);
  const [detectedExes, setDetectedExes] = useState<string[]>([]);
  const [repoWarning, setRepoWarning] = useState(false);
  const [savingGame, setSavingGame] = useState(false);
  const [showConsole, setShowConsole] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [coverUrl, setCoverUrl] = useState<string | null>(null);

  const [discoveryOpen, setDiscoveryOpen] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [discovered, setDiscovered] = useState<LocalDiscoveryResult | null>(null);
  const [isHung, setIsHung] = useState(false);

  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (activeTaskKind === "run") {
      setShowConsole(true);
    } else {
      setIsHung(false);
    }
  }, [activeTaskKind]);

  useEffect(() => {
    if (activeTaskKind !== "run") return;
    const poll = window.setInterval(() => {
      void api
        .getActiveTaskStatus()
        .then((st) => setIsHung(Boolean(st.hung)))
        .catch(() => {});
    }, 2500);
    return () => window.clearInterval(poll);
  }, [activeTaskKind]);

  useEffect(() => {
    let cancelled = false;
    if (!activeGame?.cover_path) {
      setCoverUrl(null);
      return;
    }
    void api
      .getGameCoverData(activeGame.cover_path)
      .then((url) => {
        if (!cancelled) setCoverUrl(url);
      })
      .catch(() => {
        if (!cancelled) setCoverUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activeGame?.id, activeGame?.cover_path]);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [menuOpen]);

  const openNewGame = () => {
    setDraft(EMPTY_GAME);
    setDetectedExes([]);
    setRepoWarning(false);
    setErrorMsg(null);
    setEditorOpen(true);
  };

  const openEditGame = async () => {
    if (!activeGame) return;
    setDraft({ ...activeGame });
    setErrorMsg(null);
    setMenuOpen(false);
    setEditorOpen(true);
    try {
      const scan = await api.scanGameExes(activeGame.game_dir);
      setDetectedExes(scan.exes);
      setRepoWarning(scan.inside_victory_repo);
    } catch {
      setDetectedExes(activeGame.game_exe ? [activeGame.game_exe] : []);
    }
  };

  const handleBrowseGameDir = async () => {
    const dir = await pickFolder("Selecciona la carpeta raiz del juego");
    if (!dir) return;
    setErrorMsg(null);
    try {
      const scan = await api.scanGameExes(dir);
      setDetectedExes(scan.exes);
      setRepoWarning(scan.inside_victory_repo);
      const folderName = dir.split(/[\\/]/).filter(Boolean).pop() ?? "Juego";
      setDraft((prev) => ({
        ...prev,
        name: prev.name.trim() ? prev.name : folderName,
        game_dir: dir,
        game_exe: scan.exes[0] ?? prev.game_exe,
      }));
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleSaveGame = async () => {
    setSavingGame(true);
    setErrorMsg(null);
    try {
      const updated = await api.upsertGame(draft);
      onConfigChange(updated);
      setEditorOpen(false);
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setSavingGame(false);
    }
  };

  const handleDeleteGame = async (id: string) => {
    try {
      const updated = await api.removeGame(id);
      onConfigChange(updated);
      setEditorOpen(false);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handlePickCover = async () => {
    if (!activeGame) return;
    setMenuOpen(false);
    const img = await pickFile("Selecciona una portada o captura del juego", [
      { name: "Imagen", extensions: ["png", "jpg", "jpeg", "webp"] },
    ]);
    if (!img) return;
    try {
      const updated = await api.setGameCover(activeGame.id, img);
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleClearCover = async () => {
    if (!activeGame) return;
    setMenuOpen(false);
    const updated = await api.setGameCover(activeGame.id, null);
    onConfigChange(updated);
  };

  const handleRunDiscovery = async () => {
    setDiscoveryOpen(true);
    setDiscovering(true);
    try {
      const res = await api.discoverLocalBuilds();
      setDiscovered(res);
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setDiscovering(false);
    }
  };

  const handleSelection = async (
    gameId: string | null,
    versionId: string | null,
    launchAction?: LaunchWindowAction,
  ) => {
    try {
      const updated = await api.setActiveSelection(
        gameId,
        versionId,
        launchAction ?? config.on_game_launch,
      );
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const cycleLaunchBehavior = () => {
    void handleSelection(
      activeGame?.id ?? null,
      activeVersion?.id ?? null,
      nextLaunchWindowAction(config.on_game_launch),
    );
  };

  const versionOptions: SelectOption[] = config.versions.map((v) => ({
    value: v.id,
    label: v.name,
    subtitle: `SHA ${v.sha256.slice(0, 7)} · ${v.source_kind === "imported_zip" ? "ZIP" : "Enlazada"}`,
    badge:
      v.profile_mode === "native"
        ? "Nativo"
        : v.profile_mode === "preset"
          ? "Preset"
          : "Manual",
    badgeTone:
      v.profile_mode === "native"
        ? "emerald"
        : v.profile_mode === "preset"
          ? "indigo"
          : "amber",
    iconUrl: v.icon_data_url,
  }));

  const exeOptions: SelectOption[] = detectedExes.map((exe) => ({
    value: exe,
    label: exe.split(/[\\/]/).pop() ?? exe,
    subtitle: exe,
  }));

  const modeLabel = (() => {
    if (!activeVersion) return null;
    if (activeVersion.profile_mode === "native") return "Nativo puro";
    if (activeVersion.profile_mode === "preset") {
      return (
        presets.find((p) => p.id === activeVersion.preset_id)?.name ?? "Preset"
      );
    }
    return "Perfil manual";
  })();

  const isRunning = activeTaskKind === "run";
  const isBusyOther = activeTaskKind !== null && !isRunning;
  const liveTelemetry = isRunning ? extractLiveGameTelemetry(recentLines) : null;
  const canLaunch =
    Boolean(activeVersion) &&
    Boolean(activeGame?.game_exe) &&
    !isBusyOther &&
    !isRunning;

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.22 }}
      className="relative flex h-full w-full flex-col overflow-hidden"
    >
      {/* Full-bleed Backdrop Layer: custom game cover or built-in Vice Dusk GTA VI artwork */}
      <div className="pointer-events-none absolute inset-x-0 top-0 h-[78%] overflow-hidden">
        <img
          src={coverUrl ?? viceHero}
          alt=""
          className="h-full w-full scale-[1.03] object-cover opacity-60"
        />
        <div className="absolute inset-0 bg-gradient-to-b from-[#060609]/30 via-[#060609]/55 to-[#060609]" />
        <div className="absolute inset-0 bg-gradient-to-r from-[#060609]/92 via-[#060609]/35 to-transparent" />
      </div>

      {/* Top Game Switcher Strip */}
      <div className="relative z-10 flex items-center justify-between gap-4 px-8 pt-4">
        <div className="flex flex-wrap items-center gap-2">
          {config.games.map((g) => {
            const active = g.id === activeGame?.id;
            return (
              <button
                key={g.id}
                type="button"
                onClick={() =>
                  void handleSelection(g.id, activeVersion?.id ?? null)
                }
                className={`flex items-center gap-2 rounded-full px-3.5 py-1.5 text-xs font-medium transition ${
                  active
                    ? "bg-white/[0.14] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.16)] backdrop-blur-md"
                    : "bg-white/[0.04] text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-200"
                }`}
              >
                {g.icon_data_url ? (
                  <img
                    src={g.icon_data_url}
                    alt=""
                    className="h-3.5 w-3.5 rounded-[3px] object-contain"
                  />
                ) : (
                  <Gamepad2 className="h-3.5 w-3.5 opacity-70" />
                )}
                <span>{g.name}</span>
              </button>
            );
          })}

          <button
            type="button"
            onClick={openNewGame}
            className="flex items-center gap-1 rounded-full border border-dashed border-white/[0.16] px-3 py-1.5 text-xs text-zinc-400 transition hover:border-white/30 hover:text-white"
          >
            <Plus className="h-3.5 w-3.5" />
            Juego
          </button>
        </div>

        <button
          type="button"
          onClick={() => void handleRunDiscovery()}
          className="flex items-center gap-1.5 rounded-full border border-white/[0.08] bg-black/30 px-3 py-1.5 text-[11px] text-zinc-300 backdrop-blur-md transition hover:border-white/[0.18] hover:text-white"
        >
          <Radar className="h-3.5 w-3.5 text-zinc-400" />
          Detectar en PC
        </button>
      </div>

      {/* Main Bottom-Anchored Hero Foreground */}
      <div className="relative z-10 mt-auto flex flex-col gap-6 px-8 pb-28">
        {!activeGame || !activeVersion ? (
          /* Clean First-Run Onboarding without nested boxes */
          <div className="max-w-xl space-y-5">
            <div>
              <p className="text-[11px] font-medium tracking-[0.22em] text-zinc-300 uppercase">
                Bienvenido a Xen
              </p>
              <h1 className="mt-2 text-4xl font-semibold tracking-tight text-white">
                Prepara tu primera partida
              </h1>
              <p className="mt-2 text-sm leading-relaxed text-zinc-400">
                Cada versión funciona aislada en su propia caché y arranca 100 %
                nativa por defecto. Arrastra un <code>.zip</code> aquí o usa la
                detección automática.
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <button
                type="button"
                onClick={() => void handleRunDiscovery()}
                className="btn-accent flex items-center gap-2 rounded-2xl px-6 py-3 text-xs font-semibold text-white transition"
              >
                <Radar className="h-4 w-4" />
                Detectar en este PC
              </button>

              {!activeVersion && (
                <button
                  type="button"
                  onClick={() => onNavigate("versions")}
                  className="rounded-2xl border border-white/[0.12] bg-white/[0.05] px-5 py-3 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.1]"
                >
                  Añadir versión ({config.versions.length})
                </button>
              )}

              {!activeGame && (
                <button
                  type="button"
                  onClick={openNewGame}
                  className="rounded-2xl border border-white/[0.12] bg-white/[0.05] px-5 py-3 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.1]"
                >
                  Añadir juego
                </button>
              )}
            </div>
          </div>
        ) : (
          /* Clean Active Game Stage */
          <div className="flex flex-col gap-6">
            <div className="flex flex-wrap items-end gap-4">
              {activeGame.icon_data_url ? (
                <img
                  src={activeGame.icon_data_url}
                  alt=""
                  className="h-14 w-14 rounded-2xl border border-white/[0.12] bg-black/50 p-1.5 object-contain shadow-2xl"
                />
              ) : (
                <div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-white/[0.12] bg-white/[0.06] text-zinc-300">
                  <Gamepad2 className="h-7 w-7" />
                </div>
              )}

              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2.5 text-[11px] text-zinc-400">
                  <span className="font-semibold tracking-widest text-zinc-300 uppercase">
                    {activeGame.console_model === "series-s"
                      ? "Xbox Series S"
                      : "Xbox Series X"}
                  </span>
                  <span>·</span>
                  {sandbox && (
                    <span className="flex items-center gap-1.5 tabular-nums">
                      <span
                        className={`h-1.5 w-1.5 rounded-full ${
                          sandbox.cache_mb > 0 ? "bg-emerald-400" : "bg-amber-400"
                        }`}
                      />
                      {sandbox.cache_mb > 0
                        ? `Caché lista (${sandbox.cache_mb} MB)`
                        : "Sin caché precalentada"}
                    </span>
                  )}
                  {diagMode && (
                    <>
                      <span>·</span>
                      <span className="font-medium text-amber-300">
                        Modo Diagnóstico activo
                      </span>
                    </>
                  )}
                </div>

                <h1 className="mt-1 truncate text-4xl font-semibold tracking-tight text-white sm:text-5xl">
                  {activeGame.name}
                </h1>

                <div className="mt-1.5 flex flex-wrap items-center gap-2.5 text-xs text-zinc-400">
                  <span className="truncate font-mono text-[11px] text-zinc-400">
                    {activeGame.game_exe?.split(/[\\/]/).pop()}
                  </span>
                  <span>·</span>
                  <button
                    type="button"
                    onClick={() => onNavigate("settings")}
                    className="inline-flex items-center gap-1 text-zinc-300 transition hover:text-white"
                  >
                    <ShieldCheck
                      className={`h-3.5 w-3.5 ${
                        activeVersion.profile_mode === "native"
                          ? "text-emerald-400"
                          : "text-indigo-300"
                      }`}
                    />
                    <span>{modeLabel}</span>
                  </button>
                </div>
              </div>
            </div>

            {activeVersion.capabilities.supports_shaders_cmd &&
            activeVersion.profile_mode === "native" ? (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-indigo-400/20 bg-black/50 px-4 py-2 text-xs text-zinc-200 backdrop-blur-md">
                <span>
                  Build en <strong className="text-white">Modo Nativo</strong> · Activar su preset evita copias lentas por CPU y habilita 720p/VRAM reservada.
                </span>
                <button
                  type="button"
                  onClick={() =>
                    void applyRecommendedPresetToVersion(activeVersion, hardware)
                      .then(onConfigChange)
                      .catch((e) => setErrorMsg(formatError(e)))
                  }
                  className="rounded-xl bg-indigo-500/25 px-3 py-1 text-[11px] font-semibold text-indigo-100 transition hover:bg-indigo-500/40"
                >
                  Activar preset recomendado
                </button>
              </div>
            ) : activeVersion.capabilities.supports_warm_cmd &&
              sandbox &&
              (sandbox.captured_pipelines_count ?? 0) > 0 &&
              !sandbox.has_host_pipelines ? (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-emerald-400/20 bg-black/50 px-4 py-2 text-xs text-zinc-200 backdrop-blur-md">
                <span>
                  <strong className="text-emerald-300">
                    {sandbox.captured_pipelines_count}
                  </strong>{" "}
                  pipelines capturados de tu partida · precompílalos para reducir tirones.
                </span>
                <button
                  type="button"
                  onClick={() => onNavigate("shaders")}
                  className="rounded-xl bg-emerald-500/25 px-3 py-1 text-[11px] font-semibold text-emerald-100 transition hover:bg-emerald-500/40"
                >
                  Ir a Shaders
                </button>
              </div>
            ) : null}

            {/* Clean Inline Play Action Bar */}
            <div className="flex flex-wrap items-center gap-3">
              <CustomSelect
                direction="up"
                compact
                className="w-64"
                value={activeVersion.id}
                options={versionOptions}
                onChange={(vid) => void handleSelection(activeGame.id, vid)}
              />

              {(activeVersion.capabilities.supports_translate ||
                activeVersion.capabilities.supports_shaders_cmd ||
                activeVersion.capabilities.supports_warm_cmd) && (
                <button
                  type="button"
                  onClick={() => onNavigate("shaders")}
                  className="flex items-center gap-2 rounded-2xl border border-white/[0.11] bg-white/[0.05] px-4 py-3 text-xs font-medium text-zinc-100 backdrop-blur-md transition hover:bg-white/[0.1]"
                >
                  <Flame className="h-3.5 w-3.5 text-amber-300" />
                  <span>Precalentar</span>
                </button>
              )}

              <button
                type="button"
                onClick={cycleLaunchBehavior}
                title="Qué hace Xen al pulsar Jugar (clic para alternar)"
                className={`flex items-center gap-1.5 rounded-2xl border px-3.5 py-3 text-xs font-medium backdrop-blur-md transition ${
                  config.on_game_launch === "stay"
                    ? "border-emerald-400/30 bg-emerald-500/15 text-emerald-200 hover:bg-emerald-500/25"
                    : "border-white/[0.1] bg-white/[0.05] text-zinc-300 hover:bg-white/[0.1]"
                }`}
              >
                {config.on_game_launch === "stay" ? (
                  <>
                    <Pin className="h-3.5 w-3.5 text-emerald-300" />
                    <span>Mantener abierto</span>
                  </>
                ) : config.on_game_launch === "minimize" ? (
                  <>
                    <Minus className="h-3.5 w-3.5" />
                    <span>Minimizar</span>
                  </>
                ) : (
                  <>
                    <EyeOff className="h-3.5 w-3.5" />
                    <span>Ocultar en bandeja</span>
                  </>
                )}
              </button>

              {isRunning ? (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void onCancelTask()}
                    className="flex items-center gap-2 rounded-2xl border border-rose-400/35 bg-rose-500/20 px-7 py-3 text-sm font-semibold text-rose-100 transition hover:bg-rose-500/30"
                  >
                    <Square className="h-4 w-4 fill-current" />
                    Detener
                  </button>
                  {isHung && (
                    <button
                      type="button"
                      onClick={() => void onCancelTask()}
                      className="flex items-center gap-1.5 rounded-2xl border border-amber-400/40 bg-amber-500/20 px-4 py-3 text-xs font-semibold text-amber-100 transition hover:bg-amber-500/35"
                      title="Windows detecta que la ventana del juego no responde"
                    >
                      <AlertTriangle className="h-3.5 w-3.5 text-amber-300" />
                      Cerrar bloqueado
                    </button>
                  )}
                </div>
              ) : (
                <button
                  type="button"
                  disabled={!canLaunch}
                  onClick={() => void onStartGame(diagMode)}
                  className="btn-accent flex items-center gap-2.5 rounded-2xl px-8 py-3 text-sm font-semibold text-white transition active:scale-[0.98] disabled:opacity-35"
                >
                  <Play className="h-4 w-4 fill-current" />
                  Jugar
                </button>
              )}

              {/* Secondary Context Popover */}
              <div ref={menuRef} className="relative">
                <button
                  type="button"
                  onClick={() => setMenuOpen((o) => !o)}
                  aria-label="Mas opciones"
                  className="flex h-11 w-11 items-center justify-center rounded-2xl border border-white/[0.1] bg-white/[0.04] text-zinc-300 transition hover:bg-white/[0.1] hover:text-white"
                >
                  <MoreHorizontal className="h-4 w-4" />
                </button>

                <AnimatePresence>
                  {menuOpen && (
                    <motion.div
                      initial={{ opacity: 0, y: 6, scale: 0.97 }}
                      animate={{ opacity: 1, y: 0, scale: 1 }}
                      exit={{ opacity: 0, y: 6, scale: 0.97 }}
                      transition={{ duration: 0.14 }}
                      className="glass-popover absolute bottom-full right-0 z-50 mb-2 w-60 rounded-2xl p-1.5 text-xs"
                    >
                      <button
                        type="button"
                        onClick={() => {
                          setDiagMode((d) => !d);
                          setMenuOpen(false);
                        }}
                        disabled={
                          !activeVersion.diag_exe &&
                          activeVersion.profile_mode === "native"
                        }
                        className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-zinc-200 transition hover:bg-white/[0.07] disabled:opacity-40"
                      >
                        <span>Iniciar en Diagnóstico</span>
                        {diagMode && <Check className="h-3.5 w-3.5 text-amber-300" />}
                      </button>

                      <button
                        type="button"
                        onClick={() => void handlePickCover()}
                        className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-zinc-200 transition hover:bg-white/[0.07]"
                      >
                        <ImagePlus className="h-3.5 w-3.5 text-zinc-400" />
                        <span>Cambiar portada...</span>
                      </button>

                      {activeGame.cover_path && (
                        <button
                          type="button"
                          onClick={() => void handleClearCover()}
                          className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-zinc-400 transition hover:bg-white/[0.07] hover:text-zinc-200"
                        >
                          <X className="h-3.5 w-3.5" />
                          <span>Quitar portada</span>
                        </button>
                      )}

                      <button
                        type="button"
                        onClick={() => void openEditGame()}
                        className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-zinc-200 transition hover:bg-white/[0.07]"
                      >
                        <Pencil className="h-3.5 w-3.5 text-zinc-400" />
                        <span>Editar juego</span>
                      </button>

                      {recentLines.length > 0 && (
                        <button
                          type="button"
                          onClick={() => {
                            setShowConsole((v) => !v);
                            setMenuOpen(false);
                          }}
                          className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-zinc-200 transition hover:bg-white/[0.07]"
                        >
                          <Terminal className="h-3.5 w-3.5 text-zinc-400" />
                          <span>
                            {showConsole ? "Ocultar consola" : "Mostrar consola"}
                          </span>
                        </button>
                      )}
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </div>
          </div>
        )}

        {errorMsg && (
          <div className="flex items-center gap-2 rounded-2xl border border-rose-500/30 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-200">
            <AlertTriangle className="h-4 w-4 shrink-0 text-rose-400" />
            <span>{errorMsg}</span>
          </div>
        )}

        {isRunning && (
          <div className="flex flex-wrap items-center gap-4 rounded-2xl border border-emerald-400/20 bg-black/55 px-4 py-2.5 text-xs backdrop-blur-md tabular-nums">
            <span className="flex items-center gap-1.5 font-semibold text-emerald-300">
              <span className="h-2 w-2 rounded-full bg-emerald-400 animate-pulse" />
              En vivo
            </span>
            {liveTelemetry ? (
              <>
                <span className="text-zinc-200">
                  <strong className="text-white">
                    {liveTelemetry.fps !== null ? liveTelemetry.fps.toFixed(1) : "—"}
                  </strong>{" "}
                  FPS
                </span>
                <span className="text-zinc-400">
                  Frame{" "}
                  <strong className="text-zinc-200">
                    {liveTelemetry.frameMs !== null ? `${liveTelemetry.frameMs.toFixed(1)} ms` : "—"}
                  </strong>
                </span>
                <span className="text-zinc-400">
                  GPU{" "}
                  <strong className="text-zinc-200">
                    {liveTelemetry.gpuMs !== null ? `${liveTelemetry.gpuMs.toFixed(1)} ms` : "—"}
                  </strong>
                </span>
                <span className="text-zinc-400">
                  Copy-back{" "}
                  <strong
                    className={
                      (liveTelemetry.copyBackMs ?? 0) >= 60
                        ? "text-amber-300"
                        : "text-zinc-200"
                    }
                  >
                    {liveTelemetry.copyBackMs !== null
                      ? `${liveTelemetry.copyBackMs.toFixed(1)} ms`
                      : "—"}
                  </strong>
                </span>
                {liveTelemetry.droppedPipeline !== null && (
                  <span className="text-zinc-400">
                    Descartados{" "}
                    <strong className="text-zinc-200">
                      {liveTelemetry.droppedPipeline}
                    </strong>
                  </span>
                )}
                {(liveTelemetry.freeRamMb !== null || liveTelemetry.memoryPressure) && (
                  <span className="flex items-center gap-1.5 text-zinc-400">
                    RAM libre{" "}
                    <strong
                      className={
                        liveTelemetry.memoryPressure || (liveTelemetry.freeRamMb ?? 9999) < 2200
                          ? "text-rose-300"
                          : "text-zinc-200"
                      }
                    >
                      {liveTelemetry.freeRamMb !== null
                        ? `${(liveTelemetry.freeRamMb / 1024).toFixed(1)} GB`
                        : "Presión"}
                    </strong>
                    {(liveTelemetry.memoryPressure || (liveTelemetry.freeRamMb ?? 9999) < 2200) && (
                      <span className="rounded-md bg-rose-500/20 px-1.5 py-0.5 text-[10px] font-medium text-rose-200">
                        Riesgo OOM
                      </span>
                    )}
                  </span>
                )}
              </>
            ) : (
              <span className="text-zinc-400">
                Esperando métricas del primer frame...
              </span>
            )}
          </div>
        )}

        {showConsole && recentLines.length > 0 && (
          <ColorConsole
            lines={recentLines}
            title="Salida en vivo"
            maxHeightClass="max-h-40"
            headerRight={
              lastLogPath && (
                <button
                  type="button"
                  onClick={() => onOpenLastLog(lastLogPath)}
                  className="rounded-lg bg-white/[0.08] px-2.5 py-1 text-[10px] text-zinc-200 hover:bg-white/[0.14]"
                >
                  Analizar log
                </button>
              )
            }
          />
        )}
      </div>

      {/* Game Editor Modal */}
      {editorOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-md">
          <div className="glass-popover w-full max-w-lg rounded-3xl p-6">
            <div className="mb-5 flex items-center justify-between">
              <h2 className="text-base font-semibold text-white">
                {draft.id ? "Editar juego" : "Añadir juego"}
              </h2>
              <button
                type="button"
                onClick={() => setEditorOpen(false)}
                className="rounded-xl p-1.5 text-zinc-400 hover:bg-white/[0.07] hover:text-white"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="space-y-4">
              <div>
                <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                  Carpeta del juego
                </label>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={draft.game_dir}
                    onChange={(e) =>
                      setDraft((d) => ({ ...d, game_dir: e.target.value }))
                    }
                    placeholder="D:\Juegos\Americas"
                    className="flex-1 rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2.5 text-xs text-zinc-100 outline-none focus:border-white/25"
                  />
                  <button
                    type="button"
                    onClick={() => void handleBrowseGameDir()}
                    className="flex items-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.06] px-4 py-2 text-xs font-medium text-zinc-100 hover:bg-white/[0.12]"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    Buscar
                  </button>
                </div>
                {repoWarning && (
                  <p className="mt-1.5 text-[11px] text-rose-300">
                    Esta carpeta está dentro de un repositorio Xen/Victory.
                  </p>
                )}
              </div>

              <div className="grid gap-3 sm:grid-cols-2">
                <div>
                  <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                    Nombre
                  </label>
                  <input
                    type="text"
                    value={draft.name}
                    onChange={(e) =>
                      setDraft((d) => ({ ...d, name: e.target.value }))
                    }
                    className="w-full rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2.5 text-xs text-zinc-100 outline-none focus:border-white/25"
                  />
                </div>
                <div>
                  <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                    Consola
                  </label>
                  <CustomSelect
                    value={draft.console_model}
                    onChange={(val) =>
                      setDraft((d) => ({ ...d, console_model: val }))
                    }
                    options={[
                      { value: "series-x", label: "Xbox Series X" },
                      { value: "series-s", label: "Xbox Series S" },
                    ]}
                  />
                </div>
              </div>

              <div>
                <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                  Ejecutable (`.exe`)
                </label>
                {exeOptions.length > 0 ? (
                  <CustomSelect
                    value={draft.game_exe ?? ""}
                    options={exeOptions}
                    onChange={(val) =>
                      setDraft((d) => ({ ...d, game_exe: val }))
                    }
                  />
                ) : (
                  <input
                    type="text"
                    value={draft.game_exe ?? ""}
                    onChange={(e) =>
                      setDraft((d) => ({ ...d, game_exe: e.target.value }))
                    }
                    placeholder="Ruta al .exe"
                    className="w-full rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2.5 text-xs text-zinc-100 outline-none"
                  />
                )}
              </div>

              <ToggleSwitch
                checked={draft.strict}
                onChange={(checked) =>
                  setDraft((d) => ({ ...d, strict: checked }))
                }
                label="Modo estricto (--strict)"
                description="Opcional si la versión elegida lo soporta."
              />

              <div className="flex items-center justify-between pt-2">
                {draft.id ? (
                  <button
                    type="button"
                    onClick={() => void handleDeleteGame(draft.id)}
                    className="flex items-center gap-1.5 rounded-xl px-3 py-2 text-xs text-rose-300 hover:bg-rose-500/15"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    Eliminar
                  </button>
                ) : (
                  <span />
                )}

                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => setEditorOpen(false)}
                    className="rounded-xl px-4 py-2 text-xs text-zinc-400 hover:bg-white/[0.06]"
                  >
                    Cancelar
                  </button>
                  <button
                    type="button"
                    disabled={savingGame || repoWarning}
                    onClick={() => void handleSaveGame()}
                    className="btn-accent flex items-center gap-1.5 rounded-xl px-5 py-2 text-xs font-semibold text-white disabled:opacity-40"
                  >
                    <Check className="h-3.5 w-3.5" />
                    Guardar
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Auto-Discovery Modal */}
      {discoveryOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-md">
          <div className="glass-popover w-full max-w-lg rounded-3xl p-6">
            <div className="mb-4 flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Radar className="h-4 w-4 text-zinc-300" />
                <h2 className="text-base font-semibold text-white">
                  Detección local automática
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setDiscoveryOpen(false)}
                className="rounded-xl p-1.5 text-zinc-400 hover:bg-white/[0.07]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            {discovering ? (
              <div className="flex items-center justify-center gap-2 py-12 text-xs text-zinc-400">
                <Loader2 className="h-4 w-4 animate-spin" />
                <span>Buscando builds y juegos en rutas habituales...</span>
              </div>
            ) : !discovered ||
              (discovered.versions.length === 0 &&
                discovered.games.length === 0) ? (
              <p className="py-8 text-center text-xs text-zinc-400">
                No se detectaron builds ni juegos sin añadir en las carpetas
                comunes. Usa los botones manuales o arrastra la carpeta/ZIP.
              </p>
            ) : (
              <div className="max-h-80 space-y-4 overflow-y-auto pr-1 text-xs">
                {discovered.versions.length > 0 && (
                  <div className="space-y-2">
                    <p className="text-[11px] font-medium text-zinc-400">
                      Versiones encontradas
                    </p>
                    {discovered.versions.map((v) => (
                      <div
                        key={v.path}
                        className="flex items-center justify-between gap-3 rounded-2xl border border-white/[0.07] bg-white/[0.03] px-3.5 py-2.5"
                      >
                        <div className="min-w-0 flex-1">
                          <p className="truncate font-medium text-white">
                            {v.name}
                          </p>
                          <p className="truncate font-mono text-[10px] text-zinc-500">
                            {v.path}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            void api
                              .importVictoryVersion(v.path, v.name)
                              .then((cfg) => {
                                onConfigChange(cfg);
                                setDiscovered((prev) =>
                                  prev
                                    ? {
                                        ...prev,
                                        versions: prev.versions.filter(
                                          (x) => x.path !== v.path,
                                        ),
                                      }
                                    : null,
                                );
                              })
                          }
                          className="rounded-xl bg-white/[0.1] px-3 py-1.5 text-[11px] font-medium text-white hover:bg-white/[0.18]"
                        >
                          Añadir
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                {discovered.games.length > 0 && (
                  <div className="space-y-2">
                    <p className="text-[11px] font-medium text-zinc-400">
                      Juegos encontrados
                    </p>
                    {discovered.games.map((g) => (
                      <div
                        key={g.game_dir}
                        className="flex items-center justify-between gap-3 rounded-2xl border border-white/[0.07] bg-white/[0.03] px-3.5 py-2.5"
                      >
                        <div className="min-w-0 flex-1">
                          <p className="truncate font-medium text-white">
                            {g.name}
                          </p>
                          <p className="truncate font-mono text-[10px] text-zinc-500">
                            {g.game_dir}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            void api
                              .upsertGame({
                                id: "",
                                name: g.name,
                                game_dir: g.game_dir,
                                game_exe: g.game_exe,
                                console_model: "series-x",
                                extra_args: "",
                                strict: false,
                                cover_path: null,
                                icon_data_url: null,
                              })
                              .then((cfg) => {
                                onConfigChange(cfg);
                                setDiscovered((prev) =>
                                  prev
                                    ? {
                                        ...prev,
                                        games: prev.games.filter(
                                          (x) => x.game_dir !== g.game_dir,
                                        ),
                                      }
                                    : null,
                                );
                              })
                          }
                          className="rounded-xl bg-white/[0.1] px-3 py-1.5 text-[11px] font-medium text-white hover:bg-white/[0.18]"
                        >
                          Añadir
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            <div className="mt-5 flex justify-end">
              <button
                type="button"
                onClick={() => setDiscoveryOpen(false)}
                className="flex items-center gap-1.5 rounded-xl bg-white/[0.08] px-4 py-2 text-xs font-medium text-white hover:bg-white/[0.14]"
              >
                <CheckCircle2 className="h-3.5 w-3.5" />
                Listo
              </button>
            </div>
          </div>
        </div>
      )}
    </motion.div>
  );
}
