import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Loader2, UploadCloud } from "lucide-react";
import { useEffect, useState } from "react";
import { BottomDock } from "./components/BottomDock";
import { LogsView } from "./components/LogsView";
import { PlayView } from "./components/PlayView";
import { SettingsView } from "./components/SettingsView";
import { ShadersView } from "./components/ShadersView";
import { TopBar } from "./components/TopBar";
import { VersionsView } from "./components/VersionsView";
import {
  api,
  applyRecommendedPresetToVersion,
  formatError,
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
  "4": "settings",
  "5": "logs",
};

export default function App() {
  const [boot, setBoot] = useState<BootstrapState | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<DockTab>("play");
  const [sandbox, setSandbox] = useState<SandboxPaths | null>(null);

  const [activeTaskKind, setActiveTaskKind] = useState<string | null>(null);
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

  const [availableUpdate, setAvailableUpdate] = useState<LauncherUpdateInfo | null>(
    null,
  );
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<number | null>(null);
  const [openGeneralSettingsToken, setOpenGeneralSettingsToken] = useState(0);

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
  ) => {
    if (!versionId) {
      setSandbox(null);
      return;
    }
    try {
      setSandbox(await api.getSandboxInfo(versionId, gameId ?? null));
    } catch {
      setSandbox(null);
    }
  };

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
        void refreshSandbox(activeVersion?.id, activeGame?.id);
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
    const res = await api.startRunGame(
      activeVersion.id,
      activeGame.id,
      diagMode,
    );
    setActiveTaskKind("run");
    setLastLogPath(res.log_path);
    if (res.warnings.length > 0) setToast(res.warnings[0]);
  };

  const handleStartWarm = async (req: WarmRequest) => {
    setOutputLines([]);
    setWarmProgress(null);
    setToast(null);
    const res = await api.startWarmShaders(req);
    setActiveTaskKind("warm");
    setLastLogPath(res.log_path);
    if (res.warnings.length > 0) setToast(res.warnings[0]);
  };

  const handleCancelTask = async () => {
    await api.cancelActiveTask();
  };

  return (
    <div
      data-accent={config?.accent_theme || "indigo"}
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
            {activeTab === "play" && (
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
            )}

            {activeTab === "versions" && (
              <VersionsView
                config={config}
                onConfigChange={handleConfigChange}
              />
            )}

            {activeTab === "shaders" && (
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
            )}

            {activeTab === "settings" && (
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
            )}

            {activeTab === "logs" && (
              <LogsView
                activeVersion={activeVersion}
                activeGame={activeGame}
                preselectedLogPath={preselectedLogPath}
                onSendHashesToWarm={(hashesFile) => {
                  setSuggestedHashesPath(hashesFile);
                  setActiveTab("shaders");
                }}
                onNavigateShaders={() => setActiveTab("shaders")}
                onApplyRecommendedPreset={async () => {
                  if (!activeVersion) return;
                  const updated = await applyRecommendedPresetToVersion(
                    activeVersion,
                    boot.hardware,
                  );
                  handleConfigChange(updated);
                  setToast("Preset recomendado aplicado a la versión activa.");
                }}
              />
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
    </div>
  );
}
