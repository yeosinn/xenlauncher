import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  ArrowUpCircle,
  Check,
  ClipboardPaste,
  Copy,
  FileText,
  Flame,
  FolderOpen,
  Gamepad2,
  Layers,
  Loader2,
  Pin,
  Play,
  ShieldCheck,
  Sparkles,
  Square,
  UploadCloud,
} from "lucide-react";
import { AnimatePresence } from "motion/react";
import { useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { BottomDock } from "./components/BottomDock";
import { LogsView } from "./components/LogsView";
import { PlayView } from "./components/PlayView";
import { SettingsView } from "./components/SettingsView";
import { ShadersView } from "./components/ShadersView";
import { SystemView } from "./components/SystemView";
import { TopBar } from "./components/TopBar";
import { ContextMenu, type ContextMenuItem } from "./components/ui/ContextMenu";
import { VersionsView } from "./components/VersionsView";
import {
  api,
  applyPresetToVersion,
  applyRecommendedPresetToVersion,
  formatError,
  launchWindowActionLabel,
  nextLaunchWindowAction,
  subscribeTaskEvents,
} from "./lib/tauri";
import {
  checkForUpdateSafe,
  checkForUpdateStrict,
  type LauncherUpdateInfo,
} from "./lib/updater";
import type {
  BootstrapState,
  DockTab,
  LauncherConfig,
  SandboxPaths,
  WarmProgressEvent,
  WarmRequest,
} from "./types/launcher";

const TAB_KEYS: Record<string, DockTab> = {
  "1": "play",
  "2": "versions",
  "3": "shaders",
  "4": "system",
  "5": "settings",
  "6": "logs",
};

export default function App() {
  const [boot, setBoot] = useState<BootstrapState | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<DockTab>("play");
  const [sandbox, setSandbox] = useState<SandboxPaths | null>(null);

  const [activeTaskKind, setActiveTaskKind] = useState<string | null>(null);
  const [visitedTabs, setVisitedTabs] = useState<DockTab[]>(["play"]);
  const [outputLines, setOutputLines] = useState<string[]>([]);
  const [warmProgress, setWarmProgress] = useState<WarmProgressEvent | null>(
    null,
  );
  const [lastLogPath, setLastLogPath] = useState<string | null>(null);
  const [preselectedLogPath, setPreselectedLogPath] = useState<string | null>(
    null,
  );
  const [suggestedHashesPath, setSuggestedHashesPath] = useState<string | null>(
    null,
  );
  const [toast, setToast] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const chainWarmRef = useRef<{ versionId: string; gameId: string | null; jobs: number | null } | null>(null);
  const preRunSessionRef = useRef<{ versionId: string; gameId: string; captured: number; supportsWarm: boolean; autoWarm: boolean } | null>(null);

  const [availableUpdate, setAvailableUpdate] = useState<LauncherUpdateInfo | null>(
    null,
  );
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<number | null>(null);
  const [openGeneralSettingsToken, setOpenGeneralSettingsToken] = useState(0);
  const [ctxMenu, setCtxMenu] = useState<{
    x: number;
    y: number;
    items: ContextMenuItem[];
  } | null>(null);

  const config = boot?.config ?? null;
  const activeVersion =
    config?.versions.find((v) => v.id === config.selected_version_id) ??
    config?.versions[0] ??
    null;
  const activeGame =
    config?.games.find((g) => g.id === config.selected_game_id) ??
    config?.games[0] ??
    null;

  const refreshSandbox = async (
    versionId: string | undefined,
    gameId: string | undefined,
    forceRefresh = false,
  ) => {
    if (!versionId) {
      setSandbox(null);
      return;
    }
    try {
      setSandbox(await api.getSandboxInfo(versionId, gameId ?? null, forceRefresh));
    } catch {
      setSandbox(null);
    }
  };

  useEffect(() => {
    setVisitedTabs((prev) =>
      prev.includes(activeTab) ? prev : [...prev, activeTab],
    );
  }, [activeTab]);

  useEffect(() => {
    void api
      .getBootstrapState()
      .then((state) => {
        setBoot(state);
        if (state.is_busy) setActiveTaskKind("run");
      })
      .catch((e) => setBootError(formatError(e)));
  }, []);

  useEffect(() => {
    let disposed = false;
    const timer = window.setTimeout(() => {
      void checkForUpdateSafe().then((upd) => {
        if (disposed) {
          if (upd) void upd.dispose();
          return;
        }
        if (upd) setAvailableUpdate(upd);
      });
    }, 2000);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
    };
  }, []);

  const handleCheckUpdates = async () => {
    setCheckingUpdate(true);
    try {
      const next = await checkForUpdateStrict();
      setAvailableUpdate((prev) => {
        if (prev && prev !== next) void prev.dispose();
        return next;
      });
      setToast(
        next
          ? `Nueva versión disponible: Xen v${next.version}`
          : "Ya estás en la última versión de Xen.",
      );
    } catch (e) {
      setToast(`No se pudo comprobar actualizaciones: ${formatError(e)}`);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!availableUpdate) return;
    setInstallingUpdate(true);
    setUpdateProgress(0);
    try {
      await availableUpdate.install((pct) => setUpdateProgress(pct));
    } catch (e) {
      setToast(`Error actualizando Xen: ${formatError(e)}`);
      setInstallingUpdate(false);
      setUpdateProgress(null);
    }
  };

  useEffect(() => {
    void refreshSandbox(activeVersion?.id, activeGame?.id);
  }, [
    activeVersion?.id,
    activeGame?.id,
    activeVersion?.share_data_dir,
    activeVersion?.shared_cache_key,
  ]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey) return;
      const mapped = TAB_KEYS[e.key];
      if (mapped) {
        e.preventDefault();
        setActiveTab(mapped);
      } else if (e.key === "Enter" && activeTab === "play") {
        if (activeTaskKind === "run") {
          e.preventDefault();
          void handleCancelTask();
        } else if (activeVersion && activeGame?.game_exe && !activeTaskKind) {
          e.preventDefault();
          void handleStartGame(false);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeTab, activeTaskKind, activeVersion?.id, activeGame?.id]);

  useEffect(() => {
    let unlistenDrag: (() => void) | null = null;
    void getCurrentWebview()
      .onDragDropEvent(async (event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setIsDragging(true);
          return;
        }
        setIsDragging(false);
        if (event.payload.type !== "drop") return;
        const firstPath = event.payload.paths?.[0];
        if (!firstPath) return;

        if (firstPath.toLowerCase().endsWith(".log")) {
          setPreselectedLogPath(firstPath);
          setActiveTab("logs");
          setToast(`Log cargado: ${firstPath.split(/[\\/]/).pop()}`);
          return;
        }

        try {
          const updated = await api.importVictoryVersion(firstPath, null);
          handleConfigChange(updated);
          setActiveTab("versions");
          setToast("Versión importada en Modo Nativo puro.");
        } catch (e) {
          setToast(`No se pudo importar: ${formatError(e)}`);
        }
      })
      .then((fn) => {
        unlistenDrag = fn;
      })
      .catch(() => {});

    return () => {
      if (unlistenDrag) unlistenDrag();
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unsubs: (() => void)[] = [];
    void subscribeTaskEvents({
      onOutput: (ev) => {
        setOutputLines((prev) => {
          const next = [...prev, ev.line];
          return next.length > 800 ? next.slice(-600) : next;
        });
      },
      onWarmProgress: (ev) => {
        setWarmProgress((prev) => ({
          ...ev,
          wave: ev.wave ?? prev?.wave ?? null,
          translated_so_far:
            ev.translated_so_far > 0
              ? ev.translated_so_far
              : (prev?.translated_so_far ?? 0),
          elapsed_secs:
            ev.elapsed_secs > 0 ? ev.elapsed_secs : (prev?.elapsed_secs ?? 0),
          summary_line: ev.summary_line ?? prev?.summary_line ?? null,
        }));
      },
      onFinished: (ev) => {
        setActiveTaskKind(null);
        if (ev.log_path) setLastLogPath(ev.log_path);
        const queuedWarm = ev.kind === "warm" && !ev.cancelled && ev.exit_code === 0 ? chainWarmRef.current : null;
        if (ev.cancelled || ev.exit_code !== 0) {
          chainWarmRef.current = null;
        }
        if (queuedWarm) {
          chainWarmRef.current = null;
          window.setTimeout(() => {
            void api
              .getSandboxInfo(queuedWarm.versionId, queuedWarm.gameId, true)
              .then((sb) => {
                const count = sb.captured_pipelines_count ?? 0;
                if (count <= 0) {
                  setToast(
                    "Shaders traducidos. Aún no hay pipelines usados capturados; entra al juego primero y luego pulsa Precalentar.",
                  );
                  return null;
                }
                setToast(
                  `Shaders traducidos; iniciando paso 2 (warm --used sobre ${count} pipelines)...`,
                );
                return api
                  .startWarmShaders({
                    version_id: queuedWarm.versionId,
                    game_id: queuedWarm.gameId,
                    mode: "warm_pipelines",
                    custom_hashes_file: null,
                    precompile: true,
                    validate: false,
                    no_gpu: false,
                    host_wave: null,
                    view_limit: null,
                    jobs: queuedWarm.jobs,
                    fast_shader_scan: true,
                  })
                  .then((res) => {
                    setActiveTaskKind("warm");
                    setLastLogPath(res.log_path);
                  });
              })
              .catch((e) => setToast(`Paso 2 omitido: ${formatError(e)}`));
          }, 150);
          return;
        }
        if (ev.cancelled) {
          setToast("Proceso detenido.");
        } else if (ev.kind === "warm") {
          setToast(
            ev.exit_code === 0
              ? "Precalentado de shaders completado."
              : `Precalentado finalizado (código ${ev.exit_code}).`,
          );
        } else {
          setToast(
            `Ejecución terminada (código ${ev.exit_code}). Puedes ver el análisis en Logs.`,
          );
        }
        const postRun = ev.kind === "run" ? preRunSessionRef.current : null;
        preRunSessionRef.current = null;
        void refreshSandbox(activeVersion?.id, activeGame?.id, true);
        if (postRun && postRun.autoWarm && postRun.supportsWarm && !ev.cancelled) {
          window.setTimeout(() => {
            void api
              .getSandboxInfo(postRun.versionId, postRun.gameId, true)
              .then((sb) => {
                const count = sb.captured_pipelines_count ?? 0;
                const needWarm =
                  count > 0 && (!sb.has_host_pipelines || count > postRun.captured);
                if (!needWarm) return null;
                setToast(
                  `Precompilando ${count} pipelines capturados de tu última partida...`,
                );
                return api
                  .startWarmShaders({
                    version_id: postRun.versionId,
                    game_id: postRun.gameId,
                    mode: "warm_pipelines",
                    custom_hashes_file: null,
                    precompile: true,
                    validate: false,
                    no_gpu: false,
                    host_wave: null,
                    view_limit: null,
                    jobs: null,
                    fast_shader_scan: true,
                  })
                  .then((res) => {
                    setActiveTaskKind("warm");
                    setLastLogPath(res.log_path);
                  });
              })
              .catch(() => {});
          }, 300);
        }
      },
    }).then((list) => {
      if (disposed) {
        for (const fn of list) fn();
      } else {
        unsubs = list;
      }
    });
    return () => {
      disposed = true;
      for (const fn of unsubs) fn();
    };
  }, [activeVersion?.id, activeGame?.id]);

  const handleConfigChange = (nextCfg: LauncherConfig) => {
    setBoot((prev) => (prev ? { ...prev, config: nextCfg } : prev));
  };

  const handleRefreshHardware = async () => {
    try {
      const hw = await api.refreshHardware();
      setBoot((prev) => (prev ? { ...prev, hardware: hw } : prev));
    } catch {
      // ignore
    }
  };

  const handleStartGame = async (diagMode: boolean) => {
    if (!activeVersion || !activeGame) return;
    setOutputLines([]);
    setToast(null);
    preRunSessionRef.current = {
      versionId: activeVersion.id,
      gameId: activeGame.id,
      captured: sandbox?.captured_pipelines_count ?? 0,
      supportsWarm: Boolean(activeVersion.capabilities.supports_warm_cmd),
      autoWarm: config?.auto_warm_after_run !== false,
    };
    const res = await api.startRunGame(
      activeVersion.id,
      activeGame.id,
      diagMode,
    );
    setActiveTaskKind("run");
    setLastLogPath(res.log_path);
    if (res.warnings.length > 0) setToast(res.warnings[0]);
  };

  const handleStartWarm = async (req: WarmRequest, chainWarmPipelines = false) => {
    setOutputLines([]);
    setWarmProgress(null);
    setToast(null);
    chainWarmRef.current = chainWarmPipelines
      ? { versionId: req.version_id, gameId: req.game_id, jobs: req.jobs }
      : null;
    try {
      const res = await api.startWarmShaders(req);
      setActiveTaskKind("warm");
      setLastLogPath(res.log_path);
      if (res.warnings.length > 0) setToast(res.warnings[0]);
    } catch (e) {
      chainWarmRef.current = null;
      throw e;
    }
  };

  const handleCancelTask = async () => {
    await api.cancelActiveTask();
  };

  const handleContextMenu = (e: ReactMouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (!boot || !config) return;

    const targetEl = e.target as HTMLElement | null;
    const editable =
      targetEl instanceof HTMLInputElement || targetEl instanceof HTMLTextAreaElement
        ? targetEl
        : null;
    const selectedText = window.getSelection()?.toString() ?? "";
    const ctxVersionId = targetEl
      ?.closest("[data-context-version]")
      ?.getAttribute("data-context-version");
    const targetVersion = ctxVersionId
      ? config.versions.find((v) => v.id === ctxVersionId) ?? null
      : null;

    const items: ContextMenuItem[] = [];

    if (selectedText) {
      items.push({
        type: "action",
        key: "copy",
        label: "Copiar texto",
        icon: <Copy className="h-3.5 w-3.5" />,
        onSelect: async () => {
          await navigator.clipboard.writeText(selectedText);
        },
      });
    }

    if (editable && !editable.readOnly && !editable.disabled) {
      items.push({
        type: "action",
        key: "paste",
        label: "Pegar",
        icon: <ClipboardPaste className="h-3.5 w-3.5" />,
        onSelect: async () => {
          const text = await navigator.clipboard.readText();
          if (!text) return;
          const start = editable.selectionStart ?? editable.value.length;
          const end = editable.selectionEnd ?? editable.value.length;
          const next =
            editable.value.slice(0, start) + text + editable.value.slice(end);
          const proto =
            editable instanceof HTMLTextAreaElement
              ? HTMLTextAreaElement.prototype
              : HTMLInputElement.prototype;
          Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(
            editable,
            next,
          );
          editable.dispatchEvent(new Event("input", { bubbles: true }));
        },
      });
    }

    if (targetVersion) {
      if (items.length > 0) items.push({ type: "separator", key: "sep-ed" });
      items.push({
        type: "header",
        key: `hdr-${targetVersion.id}`,
        label: targetVersion.name,
      });

      if (config.selected_version_id !== targetVersion.id) {
        items.push({
          type: "action",
          key: "use-ver",
          label: "Usar esta versión",
          tone: "emerald",
          icon: <Check className="h-3.5 w-3.5" />,
          onSelect: async () => {
            const updated = await api.setActiveSelection(
              config.selected_game_id,
              targetVersion.id,
              config.on_game_launch,
            );
            handleConfigChange(updated);
          },
        });
      }

      if (targetVersion.profile_mode === "native") {
        items.push({
          type: "action",
          key: "preset-ver",
          label: "Aplicar preset recomendado",
          tone: "accent",
          icon: <Sparkles className="h-3.5 w-3.5" />,
          onSelect: async () => {
            const updated = await applyRecommendedPresetToVersion(
              targetVersion,
              boot.hardware,
            );
            handleConfigChange(updated);
            setToast(`Preset aplicado a ${targetVersion.name}.`);
          },
        });
      } else {
        items.push({
          type: "action",
          key: "native-ver",
          label: "Cambiar a Modo Nativo puro",
          icon: <ShieldCheck className="h-3.5 w-3.5" />,
          onSelect: async () => {
            const updated = await api.updateVersionConfig({
              versionId: targetVersion.id,
              name: targetVersion.name,
              profileMode: "native",
              presetId: null,
              customEnv: targetVersion.custom_env,
              shareDataDir: targetVersion.share_data_dir,
              sharedCacheKey: targetVersion.shared_cache_key,
              preserveNativeToml: targetVersion.preserve_native_toml,
            });
            handleConfigChange(updated);
            setToast(`${targetVersion.name} ahora usa Modo Nativo puro.`);
          },
        });
      }

      if (
        targetVersion.capabilities.supports_translate ||
        targetVersion.capabilities.supports_shaders_cmd ||
        targetVersion.capabilities.supports_warm_cmd
      ) {
        items.push({
          type: "action",
          key: "warm-ver",
          label: "Precalentar shaders",
          icon: <Flame className="h-3.5 w-3.5 text-amber-300" />,
          onSelect: async () => {
            const updated = await api.setActiveSelection(
              config.selected_game_id,
              targetVersion.id,
              config.on_game_launch,
            );
            handleConfigChange(updated);
            setActiveTab("shaders");
          },
        });
      }

      items.push({
        type: "action",
        key: "dir-ver",
        label: "Abrir carpeta de build",
        icon: <FolderOpen className="h-3.5 w-3.5" />,
        onSelect: () => api.openFolderInExplorer(targetVersion.root_dir),
      });
    } else if (!editable) {
      if (items.length > 0) items.push({ type: "separator", key: "sep-play" });
      if (activeTaskKind) {
        items.push({
          type: "action",
          key: "stop-task",
          label: "Detener proceso actual",
          tone: "danger",
          icon: <Square className="h-3.5 w-3.5 fill-current" />,
          onSelect: handleCancelTask,
        });
      } else if (activeVersion && activeGame?.game_exe) {
        items.push({
          type: "action",
          key: "play-game",
          label: `Iniciar ${activeGame.name}`,
          hint: activeVersion.name,
          tone: "accent",
          icon: <Play className="h-3.5 w-3.5 fill-current" />,
          onSelect: () => handleStartGame(false),
        });
      }

      const nextLaunch = nextLaunchWindowAction(config.on_game_launch);
      items.push({
        type: "action",
        key: "cycle-window",
        label: `Al jugar: ${launchWindowActionLabel(config.on_game_launch)}`,
        hint: `→ ${launchWindowActionLabel(nextLaunch)}`,
        icon: <Pin className="h-3.5 w-3.5" />,
        onSelect: async () => {
          const updated = await api.setActiveSelection(
            activeGame?.id ?? null,
            activeVersion?.id ?? null,
            nextLaunch,
          );
          handleConfigChange(updated);
        },
      });

      items.push({ type: "separator", key: "sep-nav" });

      if (activeTab !== "play") {
        items.push({
          type: "action",
          key: "nav-play",
          label: "Ir a Portada",
          icon: <Gamepad2 className="h-3.5 w-3.5" />,
          onSelect: () => setActiveTab("play"),
        });
      }
      if (activeTab !== "versions") {
        items.push({
          type: "action",
          key: "nav-versions",
          label: "Ir a Versiones",
          icon: <Layers className="h-3.5 w-3.5" />,
          onSelect: () => setActiveTab("versions"),
        });
      }
      if (activeTab !== "shaders") {
        items.push({
          type: "action",
          key: "nav-shaders",
          label: "Ir a Estudio de Shaders",
          icon: <Flame className="h-3.5 w-3.5" />,
          onSelect: () => setActiveTab("shaders"),
        });
      }
      if (activeTab !== "logs") {
        items.push({
          type: "action",
          key: "nav-logs",
          label: "Ir a Logs y diagnóstico",
          icon: <FileText className="h-3.5 w-3.5" />,
          onSelect: () => setActiveTab("logs"),
        });
      }

      if (sandbox) {
        items.push({ type: "separator", key: "sep-dirs" });
        items.push({
          type: "action",
          key: "open-cache",
          label: "Abrir carpeta de caché",
          hint: `${sandbox.cache_mb} MB`,
          icon: <FolderOpen className="h-3.5 w-3.5" />,
          onSelect: () => api.openFolderInExplorer(sandbox.cache_dir),
        });
        items.push({
          type: "action",
          key: "open-logs",
          label: "Abrir carpeta de logs",
          icon: <FolderOpen className="h-3.5 w-3.5" />,
          onSelect: () => api.openFolderInExplorer(sandbox.logs_dir),
        });
      }

      items.push({ type: "separator", key: "sep-upd" });
      items.push({
        type: "action",
        key: "check-updates",
        label: availableUpdate
          ? `Instalar Xen v${availableUpdate.version}`
          : "Buscar actualizaciones",
        tone: availableUpdate ? "emerald" : "default",
        icon: <ArrowUpCircle className="h-3.5 w-3.5" />,
        onSelect: () => {
          if (availableUpdate) {
            setOpenGeneralSettingsToken((t) => t + 1);
            setActiveTab("settings");
            return;
          }
          return handleCheckUpdates();
        },
      });
    }

    if (items.length > 0) {
      setCtxMenu({ x: e.clientX, y: e.clientY, items });
    } else {
      setCtxMenu(null);
    }
  };

  return (
    <div
      data-accent={config?.accent_theme || "indigo"}
      onContextMenu={handleContextMenu}
      className="editorial-bg relative flex h-screen w-screen flex-col overflow-hidden text-zinc-100"
    >
      <TopBar
        hardware={boot?.hardware ?? null}
        activeTaskKind={activeTaskKind}
        availableUpdate={availableUpdate}
        onRefreshHardware={() => void handleRefreshHardware()}
        onOpenUpdates={() => {
          setOpenGeneralSettingsToken((t) => t + 1);
          setActiveTab("settings");
        }}
        onOpenSystem={() => setActiveTab("system")}
      />

      {isDragging && (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-md">
          <div className="glass-popover flex flex-col items-center gap-3 rounded-3xl border-2 border-dashed border-white/30 px-10 py-8 text-center">
            <UploadCloud className="h-10 w-10 text-zinc-200" />
            <p className="text-sm font-semibold text-white">
              Suelta para importar o analizar
            </p>
            <p className="text-xs text-zinc-400">
              Paquetes <code>.zip</code>, carpetas de Victory,{" "}
              <code>victory.exe</code> o archivos <code>.log</code>
            </p>
          </div>
        </div>
      )}

      {toast && (
        <div className="glass-popover fixed right-5 top-14 z-50 flex max-w-sm items-center gap-3 rounded-2xl px-4 py-2.5 text-xs text-zinc-100">
          <span className="flex-1">{toast}</span>
          <button
            type="button"
            onClick={() => setToast(null)}
            className="text-[11px] font-medium text-zinc-400 hover:text-white"
          >
            Cerrar
          </button>
        </div>
      )}

      <main className="relative flex-1 overflow-hidden">
        {bootError ? (
          <div className="flex h-full items-center justify-center p-6">
            <div className="surface-panel max-w-md rounded-3xl p-6 text-xs text-rose-200">
              Error al iniciar Xen: {bootError}
            </div>
          </div>
        ) : !boot || !config ? (
          <div className="flex h-full items-center justify-center gap-2 text-xs text-zinc-400">
            <Loader2 className="h-4 w-4 animate-spin" />
            <span>Iniciando...</span>
          </div>
        ) : (
          <>
            <div className={activeTab === "play" ? "h-full w-full" : "hidden"}>
              <PlayView
                config={config}
                hardware={boot.hardware}
                presets={boot.presets}
                activeVersion={activeVersion}
                activeGame={activeGame}
                sandbox={sandbox}
                activeTaskKind={activeTaskKind}
                recentLines={outputLines}
                lastLogPath={lastLogPath}
                onConfigChange={handleConfigChange}
                onStartGame={handleStartGame}
                onCancelTask={handleCancelTask}
                onNavigate={setActiveTab}
                onOpenLastLog={(path) => {
                  setPreselectedLogPath(path);
                  setActiveTab("logs");
                }}
              />
            </div>

            {visitedTabs.includes("versions") && (
              <div className={activeTab === "versions" ? "h-full w-full" : "hidden"}>
                <VersionsView
                  config={config}
                  onConfigChange={handleConfigChange}
                />
              </div>
            )}

            {visitedTabs.includes("shaders") && (
              <div className={activeTab === "shaders" ? "h-full w-full" : "hidden"}>
                <ShadersView
                  version={activeVersion}
                  game={activeGame}
                  hardware={boot.hardware}
                  sandbox={sandbox}
                  activeTaskKind={activeTaskKind}
                  warmProgress={warmProgress}
                  outputLines={outputLines}
                  suggestedHashesPath={suggestedHashesPath}
                  onStartWarm={handleStartWarm}
                  onCancelTask={handleCancelTask}
                />
              </div>
            )}

            {visitedTabs.includes("system") && (
              <div className={activeTab === "system" ? "h-full w-full" : "hidden"}>
                <SystemView
                  config={config}
                  homeDir={boot.home_dir}
                  activeVersion={activeVersion}
                  activeGame={activeGame}
                  activeTaskKind={activeTaskKind}
                  onConfigChange={handleConfigChange}
                  onToast={(msg) => setToast(msg)}
                />
              </div>
            )}

            {visitedTabs.includes("settings") && (
              <div className={activeTab === "settings" ? "h-full w-full" : "hidden"}>
                <SettingsView
                  config={config}
                  hardware={boot.hardware}
                  presets={boot.presets}
                  activeVersion={activeVersion}
                  onConfigChange={handleConfigChange}
                  availableUpdate={availableUpdate}
                  checkingUpdate={checkingUpdate}
                  installingUpdate={installingUpdate}
                  updateProgress={updateProgress}
                  openGeneralToken={openGeneralSettingsToken}
                  onCheckUpdates={handleCheckUpdates}
                  onInstallUpdate={handleInstallUpdate}
                />
              </div>
            )}

            {visitedTabs.includes("logs") && (
              <div className={activeTab === "logs" ? "h-full w-full" : "hidden"}>
                <LogsView
                  activeVersion={activeVersion}
                  activeGame={activeGame}
                  preselectedLogPath={preselectedLogPath}
                  lastFinishedTaskEpoch={lastLogPath}
                  onSendHashesToWarm={(hashesFile) => {
                    setSuggestedHashesPath(hashesFile);
                    setActiveTab("shaders");
                  }}
                  onNavigateShaders={() => setActiveTab("shaders")}
                  onApplyRecommendedPreset={async (presetOverride) => {
                    if (!activeVersion) return;
                    const updated = presetOverride
                      ? await applyPresetToVersion(activeVersion, presetOverride)
                      : await applyRecommendedPresetToVersion(
                          activeVersion,
                          boot.hardware,
                        );
                    handleConfigChange(updated);
                    setToast("Preset recomendado aplicado a la versión activa.");
                  }}
                />
              </div>
            )}
          </>
        )}
      </main>

      <BottomDock
        activeTab={activeTab}
        onSelect={setActiveTab}
        activeTaskKind={activeTaskKind}
        hasAttentionVersions={Boolean(config && config.versions.length === 0)}
      />

      <AnimatePresence>
        {ctxMenu && (
          <ContextMenu
            x={ctxMenu.x}
            y={ctxMenu.y}
            items={ctxMenu.items}
            onClose={() => setCtxMenu(null)}
          />
        )}
      </AnimatePresence>
    </div>
  );
}
