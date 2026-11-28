import {
  Archive,
  Check,
  Download,
  FileArchive,
  FolderOpen,
  FolderPlus,
  FolderSync,
  History,
  Layers,
  Loader2,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";
import {
  api,
  formatBytes,
  formatError,
  pickFile,
  pickFolder,
  pickSaveFile,
} from "../lib/tauri";
import type {
  LauncherConfig,
  SandboxPaths,
  SaveBackupInfo,
  ScriptPresetPreview,
  VersionEntry,
} from "../types/launcher";
import { CustomSelect } from "./ui/CustomSelect";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface VersionsViewProps {
  config: LauncherConfig;
  onConfigChange: (cfg: LauncherConfig) => void;
}

export function VersionsView({ config, onConfigChange }: VersionsViewProps) {
  const [selectedId, setSelectedId] = useState<string>(
    config.selected_version_id ?? config.versions[0]?.id ?? "",
  );
  const [busyImport, setBusyImport] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [sandbox, setSandbox] = useState<SandboxPaths | null>(null);
  const [exportTarget, setExportTarget] = useState<VersionEntry | null>(null);
  const [includePdb, setIncludePdb] = useState(false);
  const [diagDred, setDiagDred] = useState("faults");
  const [exporting, setExporting] = useState(false);
  const [scriptPreset, setScriptPreset] = useState<ScriptPresetPreview | null>(null);
  const [saveBackupsOpen, setSaveBackupsOpen] = useState(false);
  const [saveBackups, setSaveBackups] = useState<SaveBackupInfo[]>([]);
  const [restoringBackup, setRestoringBackup] = useState(false);

  const inspected =
    config.versions.find((v) => v.id === selectedId) ??
    config.versions[0] ??
    null;

  useEffect(() => {
    if (inspected && inspected.id !== selectedId) {
      setSelectedId(inspected.id);
    }
  }, [inspected?.id]);

  useEffect(() => {
    if (!inspected) {
      setScriptPreset(null);
      return;
    }
    let cancelled = false;
    void api
      .inspectVersionScriptPreset(inspected.id)
      .then((res) => {
        if (!cancelled) setScriptPreset(res);
      })
      .catch(() => {
        if (!cancelled) setScriptPreset(null);
      });
    return () => {
      cancelled = true;
    };
  }, [inspected?.id, inspected?.root_dir]);

  useEffect(() => {
    if (!inspected) {
      setSandbox(null);
      return;
    }
    let cancelled = false;
    void api
      .getSandboxInfo(inspected.id, config.selected_game_id)
      .then((sb) => {
        if (!cancelled) setSandbox(sb);
      })
      .catch(() => {
        if (!cancelled) setSandbox(null);
      });
    return () => {
      cancelled = true;
    };
  }, [inspected?.id, inspected?.share_data_dir, inspected?.shared_cache_key, config.selected_game_id]);

  const refreshSandboxNow = async (ver: VersionEntry) => {
    try {
      setSandbox(await api.getSandboxInfo(ver.id, config.selected_game_id));
    } catch {
      // ignore
    }
  };

  const handleImport = async (kind: "folder" | "exe" | "zip") => {
    setErrorMsg(null);
    setStatusMsg(null);
    const chosen =
      kind === "folder"
        ? await pickFolder("Selecciona la carpeta de Victory")
        : kind === "exe"
          ? await pickFile("Selecciona victory.exe", [
              { name: "Ejecutable", extensions: ["exe"] },
            ])
          : await pickFile("Selecciona paquete .zip de Victory", [
              { name: "ZIP", extensions: ["zip"] },
            ]);
    if (!chosen) return;
    setBusyImport(true);
    try {
      const updated = await api.importVictoryVersion(chosen, null);
      onConfigChange(updated);
      const latest = updated.versions[updated.versions.length - 1];
      if (latest) setSelectedId(latest.id);
      setStatusMsg(
        "Versión añadida en Modo Nativo puro con sandbox propio aislado.",
      );
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setBusyImport(false);
    }
  };

  const handleToggleShareSaves = async (ver: VersionEntry) => {
    try {
      const updated = await api.updateVersionConfig({
        versionId: ver.id,
        name: ver.name,
        profileMode: ver.profile_mode,
        presetId: ver.preset_id,
        customEnv: ver.custom_env,
        shareDataDir: !ver.share_data_dir,
        sharedCacheKey: ver.shared_cache_key,
        preserveNativeToml: ver.preserve_native_toml,
      });
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleToggleShareCache = async (ver: VersionEntry) => {
    try {
      const updated = await api.updateVersionConfig({
        versionId: ver.id,
        name: ver.name,
        profileMode: ver.profile_mode,
        presetId: ver.preset_id,
        customEnv: ver.custom_env,
        shareDataDir: ver.share_data_dir,
        sharedCacheKey: ver.shared_cache_key ? null : "shared-family",
        preserveNativeToml: ver.preserve_native_toml,
      });
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleToggleNativeToml = async (ver: VersionEntry) => {
    try {
      const updated = await api.updateVersionConfig({
        versionId: ver.id,
        name: ver.name,
        profileMode: ver.profile_mode,
        presetId: ver.preset_id,
        customEnv: ver.custom_env,
        shareDataDir: ver.share_data_dir,
        sharedCacheKey: ver.shared_cache_key,
        preserveNativeToml: !ver.preserve_native_toml,
      });
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleReprobe = async (ver: VersionEntry) => {
    setErrorMsg(null);
    try {
      const updated = await api.reprobeVersion(ver.id);
      onConfigChange(updated);
      setStatusMsg("Comandos soportados re-detectados.");
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleRelocate = async (ver: VersionEntry) => {
    setErrorMsg(null);
    setStatusMsg(null);
    const chosen = await pickFolder(`Reubicar carpeta de "${ver.name}"`);
    if (!chosen) return;
    try {
      const updated = await api.relocateVersion(ver.id, chosen);
      onConfigChange(updated);
      setStatusMsg("Ruta de versión actualizada conservando sandbox y partidas.");
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleApplyScriptPreset = async (ver: VersionEntry, script: ScriptPresetPreview) => {
    setErrorMsg(null);
    try {
      const updated = await api.updateVersionConfig({
        versionId: ver.id,
        name: ver.name,
        profileMode: "custom",
        presetId: null,
        customEnv: { ...script.env },
        shareDataDir: ver.share_data_dir,
        sharedCacheKey: ver.shared_cache_key,
        preserveNativeToml: ver.preserve_native_toml,
      });
      onConfigChange(updated);
      setStatusMsg(
        `Aplicados ${Object.keys(script.env).length} flags desde ${script.script_name} en Modo Manual.`,
      );
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleRemove = async (ver: VersionEntry) => {
    setErrorMsg(null);
    try {
      const updated = await api.removeVersion(ver.id, false);
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleExportZip = async () => {
    if (!exportTarget) return;
    const dest = await pickSaveFile(
      "Guardar paquete portable (.zip)",
      `${exportTarget.name.replace(/[^a-zA-Z0-9_-]+/g, "-")}.zip`,
      [{ name: "ZIP", extensions: ["zip"] }],
    );
    if (!dest) return;
    setExporting(true);
    setErrorMsg(null);
    try {
      const bytes = await api.exportVersionZip(
        exportTarget.id,
        dest,
        includePdb,
        diagDred,
      );
      setExportTarget(null);
      setStatusMsg(`Paquete exportado (${formatBytes(bytes)})`);
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setExporting(false);
    }
  };

  const handleExportCache = async (ver: VersionEntry) => {
    setErrorMsg(null);
    const dest = await pickSaveFile(
      "Exportar caché de shaders (.zip)",
      `shaders-${ver.name.replace(/[^a-zA-Z0-9_-]+/g, "-")}.zip`,
      [{ name: "ZIP", extensions: ["zip"] }],
    );
    if (!dest) return;
    try {
      const bytes = await api.exportShaderCache(ver.id, dest);
      setStatusMsg(`Caché de shaders exportada (${formatBytes(bytes)}).`);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleImportCache = async (ver: VersionEntry) => {
    setErrorMsg(null);
    const src = await pickFile("Importar caché de shaders (.zip)", [
      { name: "ZIP", extensions: ["zip"] },
    ]);
    if (!src) return;
    try {
      const files = await api.importShaderCache(ver.id, src);
      setStatusMsg(`Caché importada (${files} archivos añadidos al sandbox).`);
      await refreshSandboxNow(ver);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleBackupSaves = async (ver: VersionEntry) => {
    setErrorMsg(null);
    const dest = await pickSaveFile(
      "Guardar respaldo de partidas (.zip)",
      `saves-${ver.name.replace(/[^a-zA-Z0-9_-]+/g, "-")}.zip`,
      [{ name: "ZIP", extensions: ["zip"] }],
    );
    if (!dest) return;
    try {
      const bytes = await api.backupVersionSaves(ver.id, dest);
      setStatusMsg(`Respaldo de partidas guardado (${formatBytes(bytes)}).`);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleOpenSaveHistory = async (ver: VersionEntry) => {
    setErrorMsg(null);
    setSaveBackupsOpen(true);
    try {
      setSaveBackups(await api.listSaveBackups(ver.id));
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleRestoreSaveZip = async (ver: VersionEntry, zipPath: string) => {
    setRestoringBackup(true);
    setErrorMsg(null);
    try {
      const res = await api.restoreSaveBackup(ver.id, zipPath);
      setStatusMsg(
        `Restaurados ${res.files_restored} archivos de partida.${res.safety_backup_path ? " Se guardó respaldo previo automático." : ""}`,
      );
      setSaveBackups(await api.listSaveBackups(ver.id));
      await refreshSandboxNow(ver);
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setRestoringBackup(false);
    }
  };

  const handleImportExternalSavesZip = async (ver: VersionEntry) => {
    const src = await pickFile("Importar archivo ZIP de partidas verificadas", [
      { name: "ZIP", extensions: ["zip"] },
    ]);
    if (!src) return;
    await handleRestoreSaveZip(ver, src);
  };

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.2 }}
      className="flex h-full w-full overflow-hidden border-t border-white/[0.06]"
    >
      {/* Left Master Rail */}
      <aside className="flex w-72 shrink-0 flex-col border-r border-white/[0.06] bg-black/20">
        <div className="flex items-center justify-between px-4 py-3.5">
          <span className="text-xs font-semibold text-zinc-200">
            Versiones ({config.versions.length})
          </span>
          {busyImport && <Loader2 className="h-3.5 w-3.5 animate-spin text-zinc-400" />}
        </div>

        <div className="flex-1 space-y-1 overflow-y-auto px-2.5 pb-4">
          {config.versions.map((ver) => {
            const isInspected = inspected?.id === ver.id;
            const isActive = config.selected_version_id === ver.id;
            return (
              <button
                key={ver.id}
                type="button"
                data-context-version={ver.id}
                onClick={() => setSelectedId(ver.id)}
                className={`flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition ${
                  isInspected
                    ? "bg-white/[0.1] text-white"
                    : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
                }`}
              >
                {ver.icon_data_url ? (
                  <img
                    src={ver.icon_data_url}
                    alt=""
                    className="h-7 w-7 shrink-0 rounded-lg bg-black/40 p-0.5 object-contain"
                  />
                ) : (
                  <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-white/[0.06]">
                    {ver.source_kind === "imported_zip" ? (
                      <FileArchive className="h-3.5 w-3.5" />
                    ) : (
                      <Layers className="h-3.5 w-3.5" />
                    )}
                  </div>
                )}

                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="truncate text-xs font-medium text-zinc-100">
                      {ver.name}
                    </span>
                    {isActive && (
                      <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400" />
                    )}
                  </div>
                  <p className="mt-0.5 truncate text-[10px] text-zinc-500">
                    {ver.profile_mode === "native"
                      ? "Nativo puro"
                      : ver.profile_mode === "preset"
                        ? "Preset"
                        : "Manual"}{" "}
                    · {ver.sha256.slice(0, 7)}
                  </p>
                </div>
              </button>
            );
          })}

          {config.versions.length === 0 && (
            <p className="px-3 py-8 text-center text-xs text-zinc-500">
              Arrastra un .zip o añade una versión abajo.
            </p>
          )}
        </div>

        {/* Sticky Bottom Import Strip inside Rail */}
        <div className="border-t border-white/[0.06] p-3 pb-24">
          <div className="grid grid-cols-3 gap-1.5">
            <button
              type="button"
              disabled={busyImport}
              onClick={() => void handleImport("folder")}
              className="flex flex-col items-center gap-1 rounded-xl border border-white/[0.07] bg-white/[0.03] py-2 text-[10px] text-zinc-300 transition hover:bg-white/[0.08] hover:text-white"
            >
              <FolderPlus className="h-3.5 w-3.5" />
              Carpeta
            </button>
            <button
              type="button"
              disabled={busyImport}
              onClick={() => void handleImport("exe")}
              className="flex flex-col items-center gap-1 rounded-xl border border-white/[0.07] bg-white/[0.03] py-2 text-[10px] text-zinc-300 transition hover:bg-white/[0.08] hover:text-white"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              .exe
            </button>
            <button
              type="button"
              disabled={busyImport}
              onClick={() => void handleImport("zip")}
              className="flex flex-col items-center gap-1 rounded-xl border border-white/[0.07] bg-white/[0.03] py-2 text-[10px] text-zinc-300 transition hover:bg-white/[0.08] hover:text-white"
            >
              <FileArchive className="h-3.5 w-3.5" />
              .zip
            </button>
          </div>
        </div>
      </aside>

      {/* Right Detail Pane (Open, breathable, hairline dividers) */}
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

        {!inspected ? (
          <div className="flex h-full flex-col items-center justify-center text-center">
            <Layers className="mb-3 h-8 w-8 text-zinc-600" />
            <p className="text-sm font-medium text-zinc-300">
              Ninguna versión seleccionada
            </p>
            <p className="mt-1 max-w-sm text-xs text-zinc-500">
              Añade una carpeta de build, cualquier <code>victory.exe</code> o
              suelta un paquete <code>.zip</code> en esta ventana.
            </p>
          </div>
        ) : (
          <div className="max-w-2xl space-y-7">
            {/* Header */}
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-center gap-3.5">
                {inspected.icon_data_url ? (
                  <img
                    src={inspected.icon_data_url}
                    alt=""
                    className="h-12 w-12 rounded-2xl border border-white/[0.1] bg-black/40 p-1 object-contain"
                  />
                ) : (
                  <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-white/[0.1] bg-white/[0.05]">
                    <ShieldCheck className="h-6 w-6 text-emerald-400" />
                  </div>
                )}

                <div>
                  <h1 className="text-xl font-semibold tracking-tight text-white">
                    {inspected.name}
                  </h1>
                  <p className="mt-0.5 font-mono text-[11px] text-zinc-500">
                    {inspected.root_dir}
                  </p>
                </div>
              </div>

              <div className="flex items-center gap-2">
                {config.selected_version_id === inspected.id ? (
                  <span className="flex items-center gap-1.5 rounded-xl bg-emerald-500/15 px-3.5 py-2 text-xs font-medium text-emerald-300">
                    <Check className="h-3.5 w-3.5" />
                    Activa
                  </span>
                ) : (
                  <button
                    type="button"
                    onClick={() =>
                      void api
                        .setActiveSelection(
                          config.selected_game_id,
                          inspected.id,
                          config.on_game_launch,
                        )
                        .then(onConfigChange)
                    }
                    className="btn-accent rounded-xl px-4 py-2 text-xs font-semibold text-white"
                  >
                    Usar esta versión
                  </button>
                )}

                <button
                  type="button"
                  title="Abrir carpeta"
                  onClick={() => void api.openFolderInExplorer(inspected.root_dir)}
                  className="rounded-xl border border-white/[0.09] bg-white/[0.04] p-2 text-zinc-300 hover:bg-white/[0.09]"
                >
                  <FolderOpen className="h-4 w-4" />
                </button>
              </div>
            </div>

            {/* Capabilities */}
            <div className="border-t border-white/[0.06] pt-5">
              <h2 className="mb-2.5 text-[11px] font-semibold tracking-wider text-zinc-500 uppercase">
                Funciones compatibles
              </h2>
              <div className="flex flex-wrap gap-2">
                {[
                  (inspected.capabilities.supports_warm ||
                    inspected.capabilities.supports_shaders_cmd) &&
                    "Traductor de Shaders",
                  inspected.capabilities.supports_shaders_cmd && "Flujo cool_fox (shaders + warm)",
                  inspected.capabilities.supports_precompile && "Precompilado GPU",
                  inspected.capabilities.supports_no_gpu && "Offline sin GPU",
                  inspected.capabilities.supports_jobs && "Multihilo",
                  inspected.diag_exe && "Ejecutable Diagnóstico",
                  `SHA ${inspected.sha256.slice(0, 10)}`,
                ]
                  .filter(Boolean)
                  .map((txt) => (
                    <span
                      key={String(txt)}
                      className="rounded-full border border-white/[0.08] bg-white/[0.03] px-3 py-1 text-[11px] text-zinc-300"
                    >
                      {txt}
                    </span>
                  ))}
              </div>
            </div>

            {scriptPreset && (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-indigo-400/20 bg-indigo-500/10 px-4 py-3 text-xs">
                <div>
                  <p className="font-medium text-indigo-100">
                    Script local detectado: <code>{scriptPreset.script_name}</code>
                  </p>
                  <p className="mt-0.5 text-[11px] text-indigo-200/75">
                    {Object.keys(scriptPreset.env).length} variables de entorno listas para importar como perfil editable.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => void handleApplyScriptPreset(inspected, scriptPreset)}
                  className="btn-accent flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold text-white"
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  Importar flags
                </button>
              </div>
            )}

            {/* Sandbox & Fidelity Toggles */}
            <div className="space-y-2.5 border-t border-white/[0.06] pt-5">
              <h2 className="mb-2.5 text-[11px] font-semibold tracking-wider text-zinc-500 uppercase">
                Aislamiento y fidelidad
              </h2>

              <ToggleSwitch
                checked={inspected.share_data_dir}
                onChange={() => void handleToggleShareSaves(inspected)}
                label="Compartir partidas guardadas (saves)"
                description="Si lo activas, usará la misma carpeta de guardado del juego que otras versiones."
              />

              <ToggleSwitch
                checked={Boolean(inspected.shared_cache_key)}
                tone="emerald"
                onChange={() => void handleToggleShareCache(inspected)}
                label="Compartir caché de shaders (evita recalentar builds compatibles)"
                description="Reutiliza los shaders entre versiones con el mismo traductor. Si el traductor cambia (ej. cool_fox vs v3), Victory ignora los antiguos sin mezclarse."
              />

              {inspected.has_local_toml && (
                <ToggleSwitch
                  checked={inspected.preserve_native_toml}
                  tone="emerald"
                  onChange={() => void handleToggleNativeToml(inspected)}
                  label="Respetar su victory.toml propio en Modo Nativo"
                  description="Deja intacta la configuración que traía esta versión."
                />
              )}

              {sandbox && (
                <div className="flex items-center justify-between rounded-2xl border border-white/[0.06] bg-white/[0.02] px-4 py-3 text-xs tabular-nums">
                  <span className="text-zinc-400">
                    Sandbox aislado:{" "}
                    <strong className="text-zinc-200">{sandbox.cache_mb} MB</strong>{" "}
                    caché ·{" "}
                    <strong className="text-zinc-200">{sandbox.data_mb} MB</strong>{" "}
                    datos
                  </span>
                  <button
                    type="button"
                    onClick={() => void api.openFolderInExplorer(sandbox.root)}
                    className="text-[11px] font-medium text-zinc-200 underline-offset-4 hover:underline"
                  >
                    Abrir sandbox
                  </button>
                </div>
              )}
            </div>

            {/* Sharing & Shader Caches */}
            <div className="space-y-3 border-t border-white/[0.06] pt-5">
              <h2 className="text-[11px] font-semibold tracking-wider text-zinc-500 uppercase">
                Compartir y cachés de shaders
              </h2>

              <div className="flex flex-wrap gap-2.5">
                <button
                  type="button"
                  onClick={() => setExportTarget(inspected)}
                  className="flex items-center gap-2 rounded-xl border border-white/[0.1] bg-white/[0.04] px-4 py-2.5 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.09]"
                >
                  <Archive className="h-3.5 w-3.5" />
                  Exportar build (.zip)
                </button>

                <button
                  type="button"
                  onClick={() => void handleExportCache(inspected)}
                  className="flex items-center gap-2 rounded-xl border border-white/[0.1] bg-white/[0.04] px-4 py-2.5 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.09]"
                >
                  <Upload className="h-3.5 w-3.5" />
                  Exportar caché shaders
                </button>

                <button
                  type="button"
                  onClick={() => void handleImportCache(inspected)}
                  className="flex items-center gap-2 rounded-xl border border-white/[0.1] bg-white/[0.04] px-4 py-2.5 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.09]"
                >
                  <Download className="h-3.5 w-3.5" />
                  Importar caché shaders
                </button>

                <button
                  type="button"
                  onClick={() => void handleBackupSaves(inspected)}
                  className="flex items-center gap-2 rounded-xl border border-emerald-400/20 bg-emerald-500/10 px-4 py-2.5 text-xs font-medium text-emerald-100 transition hover:bg-emerald-500/20"
                >
                  <Archive className="h-3.5 w-3.5 text-emerald-300" />
                  Respaldar partidas (.zip)
                </button>

                <button
                  type="button"
                  onClick={() => void handleOpenSaveHistory(inspected)}
                  className="flex items-center gap-2 rounded-xl border border-white/[0.1] bg-white/[0.04] px-4 py-2.5 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.09]"
                >
                  <History className="h-3.5 w-3.5 text-zinc-300" />
                  Historial / Restaurar saves
                </button>
              </div>
            </div>

            {/* Quiet Maintenance Footer */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.06] pt-5 text-xs">
              <div className="flex flex-wrap items-center gap-4">
                <button
                  type="button"
                  onClick={() => void handleReprobe(inspected)}
                  className="flex items-center gap-1.5 text-zinc-400 transition hover:text-white"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  Re-sondear CLI
                </button>

                <button
                  type="button"
                  onClick={() => void handleRelocate(inspected)}
                  className="flex items-center gap-1.5 text-zinc-300 transition hover:text-white"
                >
                  <FolderSync className="h-3.5 w-3.5" />
                  Reubicar carpeta
                </button>
              </div>

              <button
                type="button"
                onClick={() => void handleRemove(inspected)}
                className="flex items-center gap-1.5 text-rose-300/80 transition hover:text-rose-300"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Quitar de la biblioteca
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Export Build ZIP Modal */}
      {exportTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-md">
          <div className="glass-popover w-full max-w-md rounded-3xl p-6">
            <div className="mb-4 flex items-center justify-between">
              <h2 className="text-base font-semibold text-white">
                Exportar paquete portable
              </h2>
              <button
                type="button"
                onClick={() => setExportTarget(null)}
                className="rounded-xl p-1.5 text-zinc-400 hover:bg-white/[0.07]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <p className="text-xs leading-relaxed text-zinc-400">
              Genera un <code>.zip</code> autónomo listo para pasar a otro PC
              con la configuración actual de{" "}
              <strong className="text-zinc-200">{exportTarget.name}</strong>.
            </p>

            <div className="mt-4 space-y-3">
              <ToggleSwitch
                checked={includePdb}
                onChange={setIncludePdb}
                label="Incluir símbolos (.pdb)"
                description="Desactívalo para enviar el paquete por Discord (< 10 MB)."
              />

              <div>
                <label className="mb-1.5 block text-xs font-medium text-zinc-300">
                  DRED en modo diagnóstico
                </label>
                <CustomSelect
                  value={diagDred}
                  onChange={setDiagDred}
                  options={[
                    { value: "faults", label: "faults (solo en error GPU)" },
                    { value: "off", label: "off (máximo rendimiento)" },
                    { value: "1", label: "1 (traza completa)" },
                  ]}
                />
              </div>
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setExportTarget(null)}
                className="rounded-xl px-4 py-2 text-xs text-zinc-400 hover:bg-white/[0.06]"
              >
                Cancelar
              </button>
              <button
                type="button"
                disabled={exporting}
                onClick={() => void handleExportZip()}
                className="btn-accent flex items-center gap-1.5 rounded-xl px-5 py-2 text-xs font-semibold text-white disabled:opacity-40"
              >
                {exporting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                Guardar .zip
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Save Backups & Safe Restore Modal */}
      {saveBackupsOpen && inspected && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-md">
          <div className="glass-popover w-full max-w-lg rounded-3xl p-6">
            <div className="mb-4 flex items-center justify-between">
              <div className="flex items-center gap-2">
                <History className="h-4 w-4 text-emerald-300" />
                <h2 className="text-base font-semibold text-white">
                  Partidas guardadas · {inspected.name}
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setSaveBackupsOpen(false)}
                className="rounded-xl p-1.5 text-zinc-400 hover:bg-white/[0.07]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <p className="text-xs leading-relaxed text-zinc-400">
              Xen guarda hasta 15 copias automáticas antes de jugar y verifica SHA-256 más cabeceras seguras al importar o restaurar.
            </p>

            <div className="mt-4 max-h-60 space-y-2 overflow-y-auto pr-1">
              {saveBackups.length === 0 ? (
                <p className="py-6 text-center text-xs text-zinc-500">
                  Aún no hay copias automáticas para esta versión.
                </p>
              ) : (
                saveBackups.map((bak) => (
                  <div
                    key={bak.path}
                    className="flex items-center justify-between gap-3 rounded-2xl border border-white/[0.07] bg-white/[0.02] px-3.5 py-2.5 text-xs tabular-nums"
                  >
                    <div className="min-w-0">
                      <p className="truncate font-medium text-zinc-100">{bak.file_name}</p>
                      <p className="text-[11px] text-zinc-400">
                        {formatBytes(bak.size_bytes)} ·{" "}
                        {new Date(bak.modified_epoch * 1000).toLocaleString()}
                      </p>
                    </div>
                    <button
                      type="button"
                      disabled={restoringBackup}
                      onClick={() => void handleRestoreSaveZip(inspected, bak.path)}
                      className="flex shrink-0 items-center gap-1 rounded-xl border border-emerald-400/25 bg-emerald-500/15 px-3 py-1.5 text-[11px] font-medium text-emerald-100 hover:bg-emerald-500/25"
                    >
                      <RotateCcw className="h-3 w-3" />
                      Restaurar
                    </button>
                  </div>
                ))
              )}
            </div>

            <div className="mt-5 flex items-center justify-between gap-3 border-t border-white/[0.06] pt-4">
              <button
                type="button"
                disabled={restoringBackup}
                onClick={() => void handleImportExternalSavesZip(inspected)}
                className="flex items-center gap-1.5 rounded-xl border border-white/[0.12] bg-white/[0.06] px-4 py-2 text-xs font-medium text-white hover:bg-white/[0.12]"
              >
                <Download className="h-3.5 w-3.5" />
                Importar ZIP externo...
              </button>
              <button
                type="button"
                onClick={() => setSaveBackupsOpen(false)}
                className="rounded-xl px-4 py-2 text-xs text-zinc-400 hover:bg-white/[0.06]"
              >
                Cerrar
              </button>
            </div>
          </div>
        </div>
      )}
    </motion.div>
  );
}
