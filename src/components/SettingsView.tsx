import {
  AlertTriangle,
  ArrowUpCircle,
  Check,
  ChevronDown,
  Download,
  Palette,
  Plus,
  RefreshCw,
  ShieldCheck,
  Sliders,
  Sparkles,
  Trash2,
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
  VersionEntry,
} from "../types/launcher";
import { CustomSelect, type SelectOption } from "./ui/CustomSelect";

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
  const [appVersion, setAppVersion] = useState("0.1.0");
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
    </motion.div>
  );
}
