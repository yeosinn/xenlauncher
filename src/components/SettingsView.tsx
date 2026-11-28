import {
  AlertTriangle,
  ArrowUpCircle,
  Check,
  ChevronDown,
  Copy,
  Download,
  Palette,
  Plus,
  RefreshCw,
  Share2,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { api, formatError } from "../lib/tauri";
import {
  getInstalledVersion,
  type LauncherUpdateInfo,
} from "../lib/updater";
import type {
  AccentTheme,
  HardwareInfo,
  HardwarePreset,
  LaunchWindowAction,
  LauncherConfig,
  ProfileMode,
  ProfileSharePreview,
  VersionEntry,
} from "../types/launcher";
import { CustomSelect, type SelectOption } from "./ui/CustomSelect";
import { ToggleSwitch } from "./ui/ToggleSwitch";

interface SettingsViewProps {
  config: LauncherConfig;
  hardware: HardwareInfo | null;
  presets: HardwarePreset[];
  activeVersion: VersionEntry | null;
  onConfigChange: (cfg: LauncherConfig) => void;
  availableUpdate: LauncherUpdateInfo | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  updateProgress: number | null;
  openGeneralToken: number;
  onCheckUpdates: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
}

const ACCENTS: { id: AccentTheme; label: string; color: string }[] = [
  { id: "indigo", label: "Índigo", color: "#6366f1" },
  { id: "emerald", label: "Esmeralda", color: "#10b981" },
  { id: "amber", label: "Ámbar", color: "#f59e0b" },
  { id: "crimson", label: "Carmesí", color: "#f43f5e" },
];

export function SettingsView({
  config,
  hardware,
  presets,
  activeVersion,
  onConfigChange,
  availableUpdate,
  checkingUpdate,
  installingUpdate,
  updateProgress,
  openGeneralToken,
  onCheckUpdates,
  onInstallUpdate,
}: SettingsViewProps) {
  const [section, setSection] = useState<"general" | "version">(
    openGeneralToken > 0 ? "general" : "version",
  );
  const [appVersion, setAppVersion] = useState("0.4.0");
  const [targetId, setTargetId] = useState<string>(activeVersion?.id ?? "");
  const [profileMode, setProfileMode] = useState<ProfileMode>("native");
  const [presetId, setPresetId] = useState<string>("");
  const [customEnv, setCustomEnv] = useState<Record<string, string>>({});
  const [showRawPresetEnv, setShowRawPresetEnv] = useState(false);
  const [newKey, setNewKey] = useState("");
  const [newVal, setNewVal] = useState("");
  const [warnings, setWarnings] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [savedBanner, setSavedBanner] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [shareStatus, setShareStatus] = useState<string | null>(null);
  const [importModalOpen, setImportModalOpen] = useState(false);
  const [importCodeText, setImportCodeText] = useState("");
  const [importPreview, setImportPreview] = useState<ProfileSharePreview | null>(null);

  const editedVersion =
    config.versions.find((v) => v.id === targetId) ?? activeVersion;

  useEffect(() => {
    void getInstalledVersion().then(setAppVersion);
  }, []);

  useEffect(() => {
    if (openGeneralToken > 0) setSection("general");
  }, [openGeneralToken]);

  useEffect(() => {
    if (activeVersion && !config.versions.some((v) => v.id === targetId)) {
      setTargetId(activeVersion.id);
    }
  }, [activeVersion, config.versions, targetId]);

  useEffect(() => {
    if (!editedVersion) return;
    setProfileMode(editedVersion.profile_mode);
    setPresetId(
      editedVersion.preset_id ??
        hardware?.advisory_preset_id ??
        presets[0]?.id ??
        "",
    );
    setCustomEnv({ ...editedVersion.custom_env });
    setSavedBanner(false);
  }, [editedVersion?.id]);

  useEffect(() => {
    if (!editedVersion) {
      setWarnings([]);
      return;
    }
    const candidate: VersionEntry = {
      ...editedVersion,
      profile_mode: profileMode,
      preset_id: profileMode === "preset" ? presetId : null,
      custom_env: customEnv,
    };
    void api
      .previewEnvWarnings(candidate, false)
      .then(setWarnings)
      .catch(() => setWarnings([]));
  }, [editedVersion, profileMode, presetId, customEnv]);

  const handleSaveVersion = async () => {
    if (!editedVersion) return;
    setSaving(true);
    setErrorMsg(null);
    setSavedBanner(false);
    try {
      const updated = await api.updateVersionConfig({
        versionId: editedVersion.id,
        name: editedVersion.name,
        profileMode,
        presetId: profileMode === "preset" ? presetId || null : null,
        customEnv: profileMode === "native" ? editedVersion.custom_env : customEnv,
        shareDataDir: editedVersion.share_data_dir,
        sharedCacheKey: editedVersion.shared_cache_key,
        preserveNativeToml: editedVersion.preserve_native_toml,
      });
      onConfigChange(updated);
      setSavedBanner(true);
    } catch (e) {
      setErrorMsg(formatError(e));
    } finally {
      setSaving(false);
    }
  };

  const handleWindowAction = async (action: LaunchWindowAction) => {
    try {
      const updated = await api.setActiveSelection(
        config.selected_game_id,
        config.selected_version_id,
        action,
      );
      onConfigChange(updated);
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handleAccentChange = async (theme: AccentTheme) => {
    try {
      onConfigChange(await api.setAccentTheme(theme));
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const applyPresetToCustom = (id: string) => {
    const p = presets.find((x) => x.id === id);
    if (!p) return;
    setProfileMode("custom");
    setCustomEnv({ ...p.env });
  };

  const addEnvRow = () => {
    const k = newKey.trim();
    const v = newVal.trim();
    if (!k || !v) return;
    setCustomEnv((prev) => ({ ...prev, [k]: v }));
    setNewKey("");
    setNewVal("");
  };

  const setEnvToggle = (key: string, on: boolean, onVal = "1") => {
    if (profileMode === "native") setProfileMode("custom");
    setCustomEnv((prev) => {
      const next = { ...prev };
      if (on) {
        next[key] = onVal;
      } else {
        delete next[key];
      }
      return next;
    });
  };

  const setRenderScale = (scale: string) => {
    if (profileMode === "native") setProfileMode("custom");
    setCustomEnv((prev) => {
      const next = { ...prev };
      if (scale === "default" || scale === "1.0") {
        delete next.VICTORY_RENDER_SCALE;
        delete next.VICTORY_OWN_UPSCALER;
      } else {
        next.VICTORY_RENDER_SCALE = scale;
        next.VICTORY_OWN_UPSCALER = "1";
      }
      return next;
    });
  };

  const handleCopyShareCode = async () => {
    if (!editedVersion) return;
    setErrorMsg(null);
    try {
      const mergedEnv =
        profileMode === "preset"
          ? { ...(presets.find((p) => p.id === presetId)?.env ?? {}), ...customEnv }
          : customEnv;
      const candidate: VersionEntry = {
        ...editedVersion,
        profile_mode: profileMode,
        preset_id: profileMode === "preset" ? presetId || null : null,
        custom_env: mergedEnv,
      };
      const code = await api.exportProfileShareCode(candidate);
      await navigator.clipboard.writeText(code);
      setShareStatus("Código XEN1 copiado al portapapeles.");
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const handlePreviewCode = async () => {
    if (!editedVersion) return;
    setErrorMsg(null);
    try {
      const prev = await api.previewProfileShareCode(importCodeText, editedVersion);
      setImportPreview(prev);
    } catch (e) {
      setErrorMsg(formatError(e));
      setImportPreview(null);
    }
  };

  const handleApplyImportedPreview = () => {
    if (!importPreview) return;
    setProfileMode(importPreview.mode === "native" ? "custom" : importPreview.mode);
    setPresetId(importPreview.preset_id ?? presetId);
    setCustomEnv({ ...importPreview.env });
    setImportModalOpen(false);
    setImportPreview(null);
    setImportCodeText("");
    setShareStatus(`Perfil ${importPreview.format} cargado. Pulsa «Guardar ajustes» para fijarlo.`);
  };

  const handleToggleAutoPref = async (nextWarm: boolean, nextBak: boolean) => {
    try {
      onConfigChange(await api.updateLauncherPreferences(nextWarm, nextBak));
    } catch (e) {
      setErrorMsg(formatError(e));
    }
  };

  const versionOptions: SelectOption[] = config.versions.map((v) => ({
    value: v.id,
    label: v.name,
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
  }));

  const templateOptions: SelectOption[] = presets.map((p) => ({
    value: p.id,
    label: p.name,
    subtitle: p.subtitle,
  }));

  const activePresetObj = presets.find((p) => p.id === presetId);

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.2 }}
      className="flex h-full w-full overflow-hidden border-t border-white/[0.06]"
    >
      {/* Left Settings Sidebar */}
      <aside className="flex w-64 shrink-0 flex-col border-r border-white/[0.06] bg-black/20 p-3">
        <p className="px-3 py-2 text-[11px] font-semibold tracking-wider text-zinc-500 uppercase">
          Ajustes
        </p>

        <div className="space-y-1">
          <button
            type="button"
            onClick={() => setSection("version")}
            className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-xs font-medium transition ${
              section === "version"
                ? "bg-white/[0.1] text-white"
                : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
            }`}
          >
            <Sliders className="h-4 w-4" />
            Perfil por versión
          </button>

          <button
            type="button"
            onClick={() => setSection("general")}
            className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-xs font-medium transition ${
              section === "general"
                ? "bg-white/[0.1] text-white"
                : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
            }`}
          >
            <Palette className="h-4 w-4" />
            Launcher y aspecto
          </button>
        </div>
      </aside>

      {/* Right Inspector */}
      <div className="flex-1 overflow-y-auto px-8 py-6 pb-28">
        {section === "general" ? (
          <div className="max-w-xl space-y-7">
            <div>
              <h1 className="text-xl font-semibold text-white">
                Launcher y aspecto
              </h1>
              <p className="mt-1 text-xs text-zinc-400">
                Configuración global de ventana y tema del launcher.
              </p>
            </div>

            <div className="space-y-3 border-t border-white/[0.06] pt-5">
              <h2 className="text-xs font-semibold text-zinc-200">
                Color de acento
              </h2>
              <div className="flex flex-wrap gap-2.5">
                {ACCENTS.map((item) => {
                  const selected = (config.accent_theme || "indigo") === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => void handleAccentChange(item.id)}
                      className={`flex items-center gap-2 rounded-2xl border px-3.5 py-2 text-xs font-medium transition ${
                        selected
                          ? "border-white/30 bg-white/[0.1] text-white"
                          : "border-white/[0.07] bg-white/[0.02] text-zinc-400 hover:text-white"
                      }`}
                    >
                      <span
                        style={{ backgroundColor: item.color }}
                        className="h-3 w-3 rounded-full"
                      />
                      <span>{item.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="space-y-3 border-t border-white/[0.06] pt-5">
              <h2 className="text-xs font-semibold text-zinc-200">
                Comportamiento de la ventana al iniciar un juego
              </h2>
              <div className="space-y-2">
                {(
                  [
                    {
                      id: "minimize",
                      title: "Minimizar ventana",
                      desc: "Deja el launcher minimizado en la barra de tareas mientras juegas.",
                    },
                    {
                      id: "close_ui",
                      title: "Ocultar a la bandeja del sistema (0 MB WebView)",
                      desc: "Libera la memoria visual de la interfaz; puedes reabrirlo desde el icono junto al reloj.",
                    },
                    {
                      id: "stay",
                      title: "Mantener visible",
                      desc: "No oculta la ventana (útil para ver el registro en vivo en segundo monitor).",
                    },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => void handleWindowAction(opt.id)}
                    className={`flex w-full items-center justify-between rounded-2xl border px-4 py-3 text-left transition ${
                      config.on_game_launch === opt.id
                        ? "border-white/25 bg-white/[0.08] text-white"
                        : "border-white/[0.07] bg-white/[0.02] text-zinc-400 hover:bg-white/[0.05]"
                    }`}
                  >
                    <div>
                      <p className="text-xs font-medium text-zinc-100">
                        {opt.title}
                      </p>
                      <p className="mt-0.5 text-[11px] text-zinc-400">
                        {opt.desc}
                      </p>
                    </div>
                    {config.on_game_launch === opt.id && (
                      <Check className="h-4 w-4 shrink-0 text-white" />
                    )}
                  </button>
                ))}
              </div>
            </div>

            <div className="space-y-3 border-t border-white/[0.06] pt-5">
              <div>
                <h2 className="text-xs font-semibold text-zinc-200">
                  Automatización segura (100 % local)
                </h2>
                <p className="mt-0.5 text-[11px] text-zinc-500">
                  Opciones locales inspiradas en Xen / Cold sin telemetría ni subidas externas.
                </p>
              </div>
              <div className="grid gap-2.5 sm:grid-cols-2">
                <ToggleSwitch
                  label="Auto-precalentar tras cerrar juego"
                  description="Ejecuta warm --used si la sesión dejó shaders nuevos sin compilar."
                  checked={config.auto_warm_after_run !== false}
                  disabled={saving}
                  onChange={(next) =>
                    void handleToggleAutoPref(next, config.auto_backup_saves !== false)
                  }
                />
                <ToggleSwitch
                  label="Copia automática de guardados al jugar"
                  description="Crea respaldo local verificable (conserva hasta 15 copias) antes de lanzar Xen."
                  checked={config.auto_backup_saves !== false}
                  disabled={saving}
                  onChange={(next) =>
                    void handleToggleAutoPref(config.auto_warm_after_run !== false, next)
                  }
                />
              </div>
            </div>

            <div className="space-y-3 border-t border-white/[0.06] pt-5">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-xs font-semibold text-zinc-200">
                    Actualizaciones de Xen
                  </h2>
                  <p className="mt-0.5 text-[11px] text-zinc-400">
                    Versión instalada: <strong className="text-zinc-200">v{appVersion}</strong> · canal oficial{" "}
                    <span className="font-mono text-zinc-300">yeosinn/xenlauncher</span>
                  </p>
                </div>

                <button
                  type="button"
                  disabled={checkingUpdate || installingUpdate}
                  onClick={() => void onCheckUpdates()}
                  className="flex items-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.05] px-3.5 py-2 text-xs font-medium text-zinc-100 transition hover:bg-white/[0.1] disabled:opacity-40"
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
                  {checkingUpdate ? "Comprobando..." : "Buscar actualizaciones"}
                </button>
              </div>

              {availableUpdate && (
                <div className="space-y-3 rounded-2xl border border-emerald-400/25 bg-emerald-500/10 p-4 text-xs">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-2 text-emerald-200">
                      <ArrowUpCircle className="h-4 w-4 text-emerald-300" />
                      <span>
                        Disponible <strong>Xen v{availableUpdate.version}</strong>
                      </span>
                    </div>
                    <button
                      type="button"
                      disabled={installingUpdate}
                      onClick={() => void onInstallUpdate()}
                      className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-40"
                    >
                      <Download className="h-3.5 w-3.5" />
                      {installingUpdate
                        ? updateProgress !== null
                          ? `Descargando ${updateProgress}%`
                          : "Instalando..."
                        : "Instalar y reiniciar"}
                    </button>
                  </div>

                  {installingUpdate && (
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-black/40">
                      <div
                        className="h-full bg-emerald-400 transition-all duration-200"
                        style={{ width: `${updateProgress ?? 25}%` }}
                      />
                    </div>
                  )}

                  {availableUpdate.body && (
                    <p className="whitespace-pre-wrap text-[11px] leading-relaxed text-zinc-300">
                      {availableUpdate.body}
                    </p>
                  )}
                </div>
              )}
            </div>
          </div>
        ) : !editedVersion ? (
          <div className="flex h-full items-center justify-center text-xs text-zinc-400">
            Registra primero una versión en Versiones para ajustar su perfil.
          </div>
        ) : (
          <div className="max-w-2xl space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div>
                <h1 className="text-xl font-semibold text-white">
                  Perfil por versión
                </h1>
                <p className="mt-1 text-xs text-zinc-400">
                  Elige si esta versión se ejecuta tal cual o con ajustes de
                  hardware.
                </p>
              </div>
              <CustomSelect
                compact
                className="w-60"
                value={editedVersion.id}
                options={versionOptions}
                onChange={setTargetId}
              />
            </div>

            {/* Mode Cards */}
            <div className="grid gap-3 sm:grid-cols-3">
              {(
                [
                  {
                    id: "native",
                    title: "Nativo puro",
                    desc: "0 variables ocultas. Todo exactamente igual que en esa versión original.",
                    icon: ShieldCheck,
                    tone: "text-emerald-400",
                  },
                  {
                    id: "preset",
                    title: "Preset inteligente",
                    desc: "Ajusta márgenes VRAM, buffers e hilos según tu tarjeta y RAM.",
                    icon: Sparkles,
                    tone: "text-indigo-300",
                  },
                  {
                    id: "custom",
                    title: "Manual",
                    desc: "Edita variables VICTORY_* a medida con alertas anti-regresión.",
                    icon: Sliders,
                    tone: "text-amber-300",
                  },
                ] as const
              ).map((m) => {
                const Icon = m.icon;
                const active = profileMode === m.id;
                return (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => setProfileMode(m.id)}
                    className={`rounded-2xl border p-4 text-left transition ${
                      active
                        ? "border-white/25 bg-white/[0.09]"
                        : "border-white/[0.07] bg-white/[0.02] hover:bg-white/[0.05]"
                    }`}
                  >
                    <Icon className={`h-4 w-4 ${m.tone}`} />
                    <p className="mt-2.5 text-xs font-semibold text-white">
                      {m.title}
                    </p>
                    <p className="mt-1 text-[11px] leading-relaxed text-zinc-400">
                      {m.desc}
                    </p>
                  </button>
                );
              })}
            </div>

            {profileMode === "native" && (
              <div className="flex items-start gap-3 rounded-2xl border border-emerald-500/20 bg-emerald-500/10 p-4 text-xs text-emerald-100">
                <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-emerald-400" />
                <p className="leading-relaxed">
                  <strong>Modo Nativo activo:</strong> no se inyectará ninguna
                  variable oculta de tuning ni DRED/BVH al ejecutar{" "}
                  <strong>{editedVersion.name}</strong>.
                </p>
              </div>
            )}

            {profileMode === "preset" && (
              <div className="space-y-4 border-t border-white/[0.06] pt-4">
                {hardware && (
                  <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-white/[0.08] bg-white/[0.04] px-4 py-3 text-xs">
                    <span className="text-zinc-200">
                      Sugerido: <strong>{hardware.advisory_reason}</strong>
                    </span>
                    {presetId !== hardware.advisory_preset_id && (
                      <button
                        type="button"
                        onClick={() => setPresetId(hardware.advisory_preset_id)}
                        className="rounded-xl bg-white/[0.12] px-3 py-1 text-[11px] font-medium text-white hover:bg-white/[0.2]"
                      >
                        Aplicar
                      </button>
                    )}
                  </div>
                )}

                <div className="grid gap-2.5 sm:grid-cols-2">
                  {presets.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => setPresetId(p.id)}
                      className={`rounded-2xl border p-3.5 text-left transition ${
                        presetId === p.id
                          ? "border-white/25 bg-white/[0.09]"
                          : "border-white/[0.07] bg-white/[0.02] hover:bg-white/[0.05]"
                      }`}
                    >
                      <p className="text-xs font-semibold text-white">{p.name}</p>
                      <p className="mt-1 text-[11px] text-zinc-400">{p.subtitle}</p>
                    </button>
                  ))}
                </div>

                {activePresetObj && (
                  <div className="rounded-2xl border border-white/[0.06] bg-black/25 p-4 text-[11px]">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="text-zinc-300 tabular-nums">
                        Targets:{" "}
                        <strong className="text-white">
                          {activePresetObj.env.VICTORY_CARD_ROOM_FOR_TARGETS_MB ??
                            "auto"}{" "}
                          MB
                        </strong>{" "}
                        · Buffers:{" "}
                        <strong className="text-white">
                          {activePresetObj.env.VICTORY_CARD_BUFFERS_MB ?? "auto"}{" "}
                          MB
                        </strong>{" "}
                        · Workers:{" "}
                        <strong className="text-white">
                          {activePresetObj.env.VICTORY_PIPELINE_WORKERS ?? "auto"}
                        </strong>
                      </span>
                      <div className="flex items-center gap-3">
                        <button
                          type="button"
                          onClick={() => applyPresetToCustom(activePresetObj.id)}
                          className="text-zinc-200 underline-offset-4 hover:underline"
                        >
                          Personalizar...
                        </button>
                        <button
                          type="button"
                          onClick={() => setShowRawPresetEnv((v) => !v)}
                          className="flex items-center gap-1 text-zinc-400 hover:text-white"
                        >
                          <span>Variables</span>
                          <ChevronDown
                            className={`h-3 w-3 transition-transform ${
                              showRawPresetEnv ? "rotate-180" : ""
                            }`}
                          />
                        </button>
                      </div>
                    </div>
                    {showRawPresetEnv && (
                      <div className="selectable mt-3 flex flex-wrap gap-1.5 border-t border-white/[0.06] pt-3">
                        {Object.entries(activePresetObj.env).map(([k, v]) => (
                          <span
                            key={k}
                            className="rounded-md bg-white/[0.04] px-2 py-0.5 font-mono text-[10px] text-zinc-300"
                          >
                            {k}={v}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            {profileMode !== "native" && (
              <div className="space-y-4 border-t border-white/[0.06] pt-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h2 className="text-xs font-semibold text-zinc-200">
                      Controles rápidos Xen v0.3 / v0.4
                    </h2>
                    <p className="text-[11px] text-zinc-400">
                      Sobreponen el preset elegido o perfil manual sin tocar archivos del juego.
                    </p>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => void handleCopyShareCode()}
                      className="flex items-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[11px] text-zinc-200 hover:bg-white/[0.1]"
                    >
                      <Copy className="h-3 w-3" />
                      Copiar perfil XEN1
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setImportPreview(null);
                        setImportModalOpen(true);
                      }}
                      className="flex items-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[11px] text-zinc-200 hover:bg-white/[0.1]"
                    >
                      <Share2 className="h-3 w-3" />
                      Importar XEN1 / VI1
                    </button>
                  </div>
                </div>

                {shareStatus && (
                  <p className="rounded-xl border border-emerald-400/25 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-200">
                    {shareStatus}
                  </p>
                )}

                <div className="grid gap-3 sm:grid-cols-2">
                  <div>
                    <label className="mb-1 block text-[11px] font-medium text-zinc-400">
                      Escala interna 3D (`RENDER_SCALE`)
                    </label>
                    <CustomSelect
                      compact
                      value={
                        customEnv.VICTORY_RENDER_SCALE ??
                        activePresetObj?.env.VICTORY_RENDER_SCALE ??
                        "1.0"
                      }
                      onChange={setRenderScale}
                      options={[
                        { value: "1.0", label: "Nativa (1080p · 1.0)" },
                        { value: "0.75", label: "810p (0.75)" },
                        { value: "0.6666667", label: "720p (0.67 + Upscaler)" },
                        { value: "0.5", label: "540p (0.5 · Más FPS)" },
                        { value: "0.4", label: "432p (0.4 · Ultra Bajo)" },
                      ]}
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11px] font-medium text-zinc-400">
                      Límite tamaño textura (`TEXTURE_MAX`)
                    </label>
                    <CustomSelect
                      compact
                      value={
                        customEnv.VICTORY_TEXTURE_MAX ??
                        activePresetObj?.env.VICTORY_TEXTURE_MAX ??
                        "0"
                      }
                      onChange={(v) => setEnvToggle("VICTORY_TEXTURE_MAX", v !== "0", v)}
                      options={[
                        { value: "0", label: "Sin límite" },
                        { value: "2048", label: "2048 px (Recomendado 8 GB)" },
                        { value: "1024", label: "1024 px (Menos VRAM)" },
                        { value: "512", label: "512 px (Ultra Bajo 4 GB)" },
                      ]}
                    />
                  </div>
                </div>

                <div className="grid gap-2 sm:grid-cols-2">
                  <ToggleSwitch
                    checked={
                      (customEnv.VICTORY_SKIP_PIPELINES ??
                        activePresetObj?.env.VICTORY_SKIP_PIPELINES ??
                        "") !== ""
                    }
                    onChange={(on) =>
                      setEnvToggle("VICTORY_SKIP_PIPELINES", on, "@rt-off")
                    }
                    label="Saltar 1.034 shaders RT-Off"
                    description="Desactiva trazado de rayos pesado."
                  />
                  <ToggleSwitch
                    checked={
                      (customEnv.VICTORY_BORDERLESS ??
                        activePresetObj?.env.VICTORY_BORDERLESS) === "1"
                    }
                    onChange={(on) => setEnvToggle("VICTORY_BORDERLESS", on, "1")}
                    label="Ventana sin bordes"
                    description="Necesario para NVIDIA Smooth Motion."
                  />
                  <ToggleSwitch
                    checked={
                      (customEnv.VICTORY_FPS_MAX ??
                        activePresetObj?.env.VICTORY_FPS_MAX) === "60"
                    }
                    onChange={(on) => setEnvToggle("VICTORY_FPS_MAX", on, "60")}
                    label="Reloj a 60 FPS"
                    description="Permite pasar del límite consola 30 FPS."
                  />
                  <ToggleSwitch
                    checked={
                      (customEnv.VICTORY_FRAMEGEN ??
                        activePresetObj?.env.VICTORY_FRAMEGEN) === "1"
                    }
                    onChange={(on) => setEnvToggle("VICTORY_FRAMEGEN", on, "1")}
                    label="Frame Gen por Compute"
                    description="Genera fotogramas sin depender de RTX 40/50."
                  />
                  <ToggleSwitch
                    checked={
                      (customEnv.VICTORY_PANEL ??
                        activePresetObj?.env.VICTORY_PANEL) === "1"
                    }
                    onChange={(on) => setEnvToggle("VICTORY_PANEL", on, "1")}
                    label="Panel métricas F3 (solo Diag)"
                    description="Muestra FPS y estado en pantalla."
                  />
                  <ToggleSwitch
                    checked={
                      (customEnv.VICTORY_TEXTURE_DEAD ??
                        activePresetObj?.env.VICTORY_TEXTURE_DEAD) !== "0"
                    }
                    onChange={(on) =>
                      setEnvToggle("VICTORY_TEXTURE_DEAD", true, on ? "1" : "0")
                    }
                    label="Culling texturas muertas"
                    description="Libera texturas cuyo pagefile ya se desasignó."
                  />
                </div>
              </div>
            )}

            {profileMode === "custom" && (
              <div className="space-y-4 border-t border-white/[0.06] pt-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-xs font-medium text-zinc-300">
                    Variables manuales
                  </span>
                  <CustomSelect
                    compact
                    className="w-60"
                    value=""
                    placeholder="Cargar plantilla segura..."
                    options={templateOptions}
                    onChange={applyPresetToCustom}
                  />
                </div>

                <div className="flex gap-2">
                  <input
                    type="text"
                    value={newKey}
                    onChange={(e) => setNewKey(e.target.value)}
                    placeholder="VICTORY_VARIABLE"
                    className="flex-1 rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2 font-mono text-xs text-white outline-none"
                  />
                  <input
                    type="text"
                    value={newVal}
                    onChange={(e) => setNewVal(e.target.value)}
                    placeholder="valor"
                    className="w-32 rounded-xl border border-white/[0.09] bg-black/40 px-3 py-2 font-mono text-xs text-white outline-none"
                  />
                  <button
                    type="button"
                    onClick={addEnvRow}
                    className="flex items-center gap-1 rounded-xl border border-white/[0.1] bg-white/[0.06] px-3.5 py-2 text-xs text-white hover:bg-white/[0.12]"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    Añadir
                  </button>
                </div>

                <div className="max-h-52 space-y-1.5 overflow-y-auto pr-1">
                  {Object.entries(customEnv).map(([k, v]) => (
                    <div
                      key={k}
                      className="flex items-center gap-2 rounded-xl border border-white/[0.06] bg-black/25 px-3 py-1.5"
                    >
                      <span className="flex-1 truncate font-mono text-xs text-zinc-200">
                        {k}
                      </span>
                      <input
                        type="text"
                        value={v}
                        onChange={(e) =>
                          setCustomEnv((prev) => ({
                            ...prev,
                            [k]: e.target.value,
                          }))
                        }
                        className="w-24 rounded-lg border border-white/[0.08] bg-black/40 px-2 py-1 font-mono text-xs text-white outline-none"
                      />
                      <button
                        type="button"
                        onClick={() =>
                          setCustomEnv((prev) => {
                            const next = { ...prev };
                            delete next[k];
                            return next;
                          })
                        }
                        className="rounded-lg p-1 text-zinc-500 hover:text-rose-300"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {warnings.length > 0 && (
              <div className="space-y-2 rounded-2xl border border-amber-500/30 bg-amber-500/10 p-4 text-xs text-amber-200">
                {warnings.map((w) => (
                  <div key={w} className="flex items-start gap-2">
                    <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-amber-400" />
                    <span>{w}</span>
                  </div>
                ))}
              </div>
            )}

            {errorMsg && <p className="text-xs text-rose-300">{errorMsg}</p>}

            <div className="flex items-center justify-end gap-3 pt-2">
              {savedBanner && (
                <span className="flex items-center gap-1 text-xs text-emerald-300">
                  <Check className="h-3.5 w-3.5" />
                  Guardado
                </span>
              )}
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleSaveVersion()}
                className="btn-accent rounded-xl px-6 py-2.5 text-xs font-semibold text-white disabled:opacity-40"
              >
                Guardar ajustes
              </button>
            </div>
          </div>
        )}
      </div>

      {importModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-md">
          <div className="glass-popover w-full max-w-lg rounded-3xl p-6">
            <div className="mb-4 flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Share2 className="h-4 w-4 text-indigo-300" />
                <h2 className="text-base font-semibold text-white">
                  Importar perfil (XEN1-... o VI1-...)
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setImportModalOpen(false)}
                className="rounded-xl p-1.5 text-zinc-400 hover:bg-white/[0.07]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <p className="text-xs text-zinc-400">
              Pega un código compartido. Se valida la firma SHA-256 y solo se aceptan variables de tuning seguras antes de mostrar los cambios.
            </p>

            <div className="mt-3 flex gap-2">
              <input
                type="text"
                value={importCodeText}
                onChange={(e) => setImportCodeText(e.target.value)}
                placeholder="XEN1-... o VI1-..."
                className="flex-1 rounded-xl border border-white/[0.09] bg-black/40 px-3.5 py-2 font-mono text-xs text-white outline-none"
              />
              <button
                type="button"
                onClick={() => void handlePreviewCode()}
                className="rounded-xl border border-white/[0.12] bg-white/[0.08] px-4 py-2 text-xs font-medium text-white hover:bg-white/[0.14]"
              >
                Validar
              </button>
            </div>

            {importPreview && (
              <div className="mt-4 space-y-3">
                <p className="text-xs font-semibold text-emerald-300">
                  Código {importPreview.format} válido ({importPreview.diffs.length} cambios respecto a tu perfil actual)
                </p>
                <div className="max-h-48 space-y-1 overflow-y-auto rounded-2xl border border-white/[0.06] bg-black/30 p-3 font-mono text-[11px]">
                  {importPreview.diffs.length === 0 ? (
                    <span className="text-zinc-400">Sin diferencias respecto al perfil actual.</span>
                  ) : (
                    importPreview.diffs.map((d) => (
                      <div key={d.key} className="flex items-center justify-between gap-2">
                        <span className="truncate text-zinc-300">{d.key}</span>
                        <span className="shrink-0 text-zinc-400">
                          {d.old_value ?? "∅"} →{" "}
                          <strong className="text-emerald-300">{d.new_value ?? "∅"}</strong>
                        </span>
                      </div>
                    ))
                  )}
                </div>
                <div className="flex justify-end gap-2 pt-2">
                  <button
                    type="button"
                    onClick={() => setImportModalOpen(false)}
                    className="rounded-xl px-4 py-2 text-xs text-zinc-400 hover:bg-white/[0.06]"
                  >
                    Cancelar
                  </button>
                  <button
                    type="button"
                    onClick={handleApplyImportedPreview}
                    className="btn-accent rounded-xl px-5 py-2 text-xs font-semibold text-white"
                  >
                    Aplicar cambios
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}
    </motion.div>
  );
}
