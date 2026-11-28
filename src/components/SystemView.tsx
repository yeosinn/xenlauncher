import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  Download,
  FolderSync,
  HardDrive,
  Loader2,
  Power,
  RefreshCw,
  Shield,
  ShieldAlert,
  Sparkles,
  Trash2,
  Wrench,
} from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { api, formatBytes, formatError, pickFolder } from "../lib/tauri";
import type {
  GameEntry,
  GameIntegrityReport,
  LauncherConfig,
  SystemHealthReport,
  VersionEntry,
  VramSnapshot,
  DiskVolumeInfo,
} from "../types/launcher";

interface SystemViewProps {
  config: LauncherConfig;
  homeDir: string;
  activeVersion: VersionEntry | null;
  activeGame: GameEntry | null;
  activeTaskKind: string | null;
  onConfigChange: (cfg: LauncherConfig) => void;
  onToast: (msg: string) => void;
}

export function SystemView({
  config,
  homeDir,
  activeVersion,
  activeGame,
  activeTaskKind,
  onConfigChange,
  onToast,
}: SystemViewProps) {
  const [section, setSection] = useState<"doctor" | "vram" | "storage">("doctor");
  const [health, setHealth] = useState<SystemHealthReport | null>(null);
  const [loadingHealth, setLoadingHealth] = useState(false);
  const [busyAction, setBusyAction] = useState<string | null>(null);

  const [vram, setVram] = useState<VramSnapshot | null>(null);
  const [closingPid, setClosingPid] = useState<number | null>(null);

  const [disks, setDisks] = useState<DiskVolumeInfo[]>([]);
  const [integrity, setIntegrity] = useState<GameIntegrityReport | null>(null);
  const [checkingIntegrity, setCheckingIntegrity] = useState(false);
  const [migratingStorage, setMigratingStorage] = useState(false);

  const [confirmRebootUefi, setConfirmRebootUefi] = useState(false);

  const loadHealth = async () => {
    setLoadingHealth(true);
    try {
      const rep = await api.getSystemHealth(activeVersion?.id ?? null);
      setHealth(rep);
    } catch (e) {
      onToast(formatError(e));
    } finally {
      setLoadingHealth(false);
    }
  };

  const loadVram = async () => {
    try {
      setVram(await api.getVramSnapshot());
    } catch {
      // ignore background tick failures
    }
  };

  const loadStorage = async () => {
    try {
      setDisks(await api.listDiskVolumes());
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    void loadHealth();
    void loadVram();
    void loadStorage();
  }, [activeVersion?.id, activeVersion?.release_exe]);

  useEffect(() => {
    if (section !== "vram") return;
    void loadVram();
    const timer = window.setInterval(() => {
      void loadVram();
    }, 2500);
    return () => window.clearInterval(timer);
  }, [section]);

  const handleAction = async (action: string) => {
    setBusyAction(action);
    try {
      const res = await api.applyWindowsAction(activeVersion?.id ?? null, action);
      onToast(res.message);
      await loadHealth();
    } catch (e) {
      onToast(formatError(e));
    } finally {
      setBusyAction(null);
      setConfirmRebootUefi(false);
    }
  };

  const handleCloseConsumer = async (pid: number) => {
    setClosingPid(pid);
    try {
      const res = await api.closeVramProcess(pid);
      onToast(res.message);
      await loadVram();
    } catch (e) {
      onToast(formatError(e));
    } finally {
      setClosingPid(null);
    }
  };

  const handleCheckIntegrity = async () => {
    if (!activeGame) return;
    setCheckingIntegrity(true);
    try {
      setIntegrity(
        await api.checkGameDumpIntegrity(activeGame.game_dir, activeGame.game_exe),
      );
    } catch (e) {
      onToast(formatError(e));
    } finally {
      setCheckingIntegrity(false);
    }
  };

  const handleMigrateStorage = async () => {
    if (activeTaskKind !== null) {
      onToast("Detén primero el juego o el precalentado antes de mover las carpetas.");
      return;
    }
    const chosen = await pickFolder("Elige una carpeta SSD/NVMe de destino para cachés y partidas");
    if (!chosen) return;
    setMigratingStorage(true);
    try {
      const res = await api.migrateSandboxesLocation(chosen);
      const boot = await api.getBootstrapState();
      onConfigChange(boot.config);
      onToast(
        `Almacenamiento movido (${res.files_copied} archivos, ${formatBytes(res.bytes_copied)}) a ${res.dest_path}.`,
      );
      await loadStorage();
    } catch (e) {
      onToast(formatError(e));
    } finally {
      setMigratingStorage(false);
    }
  };

  const currentSandboxBase = config.sandbox_root_override || homeDir;

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      transition={{ duration: 0.2 }}
      className="flex h-full w-full overflow-hidden border-t border-white/[0.06]"
    >
      {/* Left Sidebar */}
      <aside className="flex w-64 shrink-0 flex-col border-r border-white/[0.06] bg-black/20 p-3">
        <p className="px-3 py-2 text-[11px] font-semibold tracking-wider text-zinc-500 uppercase">
          Sistema y Rendimiento
        </p>
        <div className="space-y-1">
          {(
            [
              { id: "doctor", label: "Doctor Windows y ReBAR", icon: Wrench },
              { id: "vram", label: "Monitor VRAM / RAM", icon: Cpu },
              { id: "storage", label: "Discos e Integridad", icon: HardDrive },
            ] as const
          ).map((item) => {
            const Icon = item.icon;
            const active = section === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setSection(item.id)}
                className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-xs font-medium transition ${
                  active
                    ? "bg-white/[0.1] text-white"
                    : "text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>

        <div className="mt-auto rounded-2xl border border-white/[0.06] bg-white/[0.02] p-3 text-[11px] text-zinc-400">
          <p className="font-medium text-zinc-200">100 % Local</p>
          <p className="mt-1 leading-relaxed">
            Sin telemetría ni envíos externos. NVAPI y Registro se aplican solo en tu equipo.
          </p>
        </div>
      </aside>

      {/* Right Content */}
      <div className="flex-1 overflow-y-auto px-8 py-6 pb-28">
        {section === "doctor" && (
          <div className="max-w-3xl space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div>
                <h1 className="text-xl font-semibold text-white">
                  Doctor Windows, ReBAR y Drivers
                </h1>
                <p className="mt-1 text-xs text-zinc-400">
                  Comprueba y corrige paginación, plan de energía, D3D12 Agility SDK y perfil NVIDIA DRS.
                </p>
              </div>
              <button
                type="button"
                disabled={loadingHealth}
                onClick={() => void loadHealth()}
                className="flex items-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.05] px-3.5 py-2 text-xs text-zinc-200 hover:bg-white/[0.1]"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loadingHealth ? "animate-spin" : ""}`} />
                Reanalizar
              </button>
            </div>

            {!health ? (
              <div className="flex items-center gap-2 text-xs text-zinc-400">
                <Loader2 className="h-4 w-4 animate-spin" />
                Inspeccionando sistema...
              </div>
            ) : (
              <div className="space-y-4">
                {/* Agility SDK Check (critical if D3D12SDKVersion exported) */}
                {(!health.agility_dll_present || !health.agility_dll_sha_ok || health.needs_agility_sdk) && (
                  <div
                    className={`flex flex-wrap items-center justify-between gap-3 rounded-2xl border p-4 text-xs ${
                      health.agility_dll_present && health.agility_dll_sha_ok
                        ? "border-emerald-500/25 bg-emerald-500/10 text-emerald-100"
                        : "border-amber-500/35 bg-amber-500/15 text-amber-100"
                    }`}
                  >
                    <div className="space-y-0.5">
                      <p className="font-semibold">
                        D3D12 Agility SDK 1.620.2 ({health.windows_display})
                      </p>
                      <p className="text-[11px] opacity-85">
                        {health.agility_dll_present && health.agility_dll_sha_ok
                          ? "D3D12\\D3D12Core.dll presente y verificado por SHA-256 junto a tus ejecutables."
                          : "Falta D3D12\\D3D12Core.dll junto a algún ejecutable de Xen v0.3+ (necesario para crear el dispositivo D3D12)."}
                      </p>
                    </div>
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() => void handleAction("agility_install")}
                      className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-40"
                    >
                      {busyAction === "agility_install" ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Download className="h-3.5 w-3.5" />
                      )}
                      {health.agility_dll_present ? "Reverificar SDK" : "Instalar Agility SDK"}
                    </button>
                  </div>
                )}

                {/* Health Check Cards */}
                <div className="grid gap-3 sm:grid-cols-2">
                  {/* Pagefile / Virtual Memory */}
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-3">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <p className="text-xs font-semibold text-white">
                          Memoria y Pagefile (Commit)
                        </p>
                        <p className="mt-1 text-[11px] text-zinc-400 tabular-nums">
                          RAM: {(health.total_ram_mb / 1024).toFixed(0)} GB · Pagefile: {(health.pagefile_only_mb / 1024).toFixed(1)} GB · Commit libre: {(health.avail_commit_mb / 1024).toFixed(1)} GB
                        </p>
                      </div>
                      {health.pagefile_ok ? (
                        <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
                      ) : (
                        <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" />
                      )}
                    </div>
                    {!health.pagefile_ok && (
                      <button
                        type="button"
                        disabled={busyAction !== null}
                        onClick={() => void handleAction("pagefile_safe")}
                        className="rounded-xl border border-amber-400/30 bg-amber-500/15 px-3 py-1.5 text-[11px] font-medium text-amber-100 hover:bg-amber-500/25"
                      >
                        Fijar 24–36 GB (UAC + Reinicio)
                      </button>
                    )}
                  </div>

                  {/* Power Plan */}
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-3">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <p className="text-xs font-semibold text-white">Plan de energía</p>
                        <p className="mt-1 text-[11px] text-zinc-400">
                          Activo: <strong className="text-zinc-200">{health.power_scheme_name}</strong>
                        </p>
                      </div>
                      {health.power_is_high_or_ultimate ? (
                        <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
                      ) : (
                        <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" />
                      )}
                    </div>
                    {!health.power_is_high_or_ultimate && (
                      <button
                        type="button"
                        disabled={busyAction !== null}
                        onClick={() => void handleAction("power_high")}
                        className="rounded-xl border border-white/[0.12] bg-white/[0.06] px-3 py-1.5 text-[11px] font-medium text-zinc-100 hover:bg-white/[0.12]"
                      >
                        Activar Alto Rendimiento
                      </button>
                    )}
                  </div>

                  {/* Windows High-Perf GPU Preference */}
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-3">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <p className="text-xs font-semibold text-white">
                          Preferencia GPU Windows
                        </p>
                        <p className="mt-1 text-[11px] text-zinc-400">
                          {health.gpu_preference_set
                            ? "Asignado a GPU de Alto Rendimiento en el Registro (HKCU)."
                            : "Sin preferencia explícita; portátiles pueden usar gráficos integrados."}
                        </p>
                      </div>
                      {health.gpu_preference_set ? (
                        <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
                      ) : (
                        <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" />
                      )}
                    </div>
                    {!health.gpu_preference_set && (
                      <button
                        type="button"
                        disabled={busyAction !== null || health.checked_exes.length === 0}
                        onClick={() => void handleAction("gpu_pref")}
                        className="rounded-xl border border-white/[0.12] bg-white/[0.06] px-3 py-1.5 text-[11px] font-medium text-zinc-100 hover:bg-white/[0.12]"
                      >
                        Forzar GPU dedicada
                      </button>
                    )}
                  </div>

                  {/* Boot / UEFI & Resizable BAR */}
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4 space-y-2">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <p className="text-xs font-semibold text-white">
                          Resizable BAR & Boot Firmware
                        </p>
                        <p className="mt-1 text-[11px] text-zinc-400">
                          Boot:{" "}
                          <strong className="text-zinc-200">
                            {health.is_uefi === true ? "UEFI" : health.is_uefi === false ? "Legacy (CSM)" : "Desconocido"}
                          </strong>
                          {health.nvidia_bar1_total_mb !== null && (
                            <> · BAR1: <strong className="text-zinc-200">{health.nvidia_bar1_total_mb} MB</strong></>
                          )}
                          {health.runtime_rebar_heap !== null && (
                            <> · D3D12 Upload Heap: <strong className={health.runtime_rebar_heap ? "text-emerald-300" : "text-amber-300"}>{health.runtime_rebar_heap ? "Activo" : "Inactivo"}</strong></>
                          )}
                        </p>
                      </div>
                      {health.runtime_rebar_heap || health.nvidia_bar1_large ? (
                        <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
                      ) : (
                        <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400" />
                      )}
                    </div>
                  </div>
                </div>

                {/* NVIDIA Controls (Smooth Motion & ReBAR DRS) */}
                {health.nvidia_present && (
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.03] p-5 space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <h2 className="text-xs font-semibold text-white">
                          Perfil NVIDIA DRS (Xen Runtime · System32 seguro)
                        </h2>
                        <p className="mt-0.5 text-[11px] text-zinc-400">
                          Driver {health.nvidia_driver_version ?? "detectado"} · Carga estricta desde System32 sin DLLs externas ni versión clonada.
                        </p>
                      </div>
                    </div>

                    <div className="grid gap-3 sm:grid-cols-2">
                      {/* ReBAR Profile Toggle */}
                      <div className="flex items-center justify-between rounded-xl border border-white/[0.07] bg-black/25 px-3.5 py-3 text-xs">
                        <div>
                          <p className="font-medium text-zinc-100">Perfil ReBAR NVIDIA</p>
                          <p className="text-[11px] text-zinc-400">
                            Estado DRS:{" "}
                            <strong>
                              {health.nvidia_rebar_profile_set === true
                                ? "Activado (4 GB / Allowlist)"
                                : "Desactivado / Sin perfil"}
                            </strong>
                          </p>
                        </div>
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          onClick={() =>
                            void handleAction(
                              health.nvidia_rebar_profile_set ? "rebar_off" : "rebar_on",
                            )
                          }
                          className={`rounded-xl px-3 py-1.5 text-[11px] font-semibold transition ${
                            health.nvidia_rebar_profile_set
                              ? "border border-emerald-400/30 bg-emerald-500/20 text-emerald-200 hover:bg-emerald-500/30"
                              : "btn-accent text-white"
                          }`}
                        >
                          {health.nvidia_rebar_profile_set ? "Desactivar" : "Activar ReBAR"}
                        </button>
                      </div>

                      {/* Smooth Motion Toggle */}
                      <div className="flex items-center justify-between rounded-xl border border-white/[0.07] bg-black/25 px-3.5 py-3 text-xs">
                        <div>
                          <p className="font-medium text-zinc-100">
                            NVIDIA Smooth Motion
                          </p>
                          <p className="text-[11px] text-zinc-400">
                            Estado: <strong>{health.smooth_motion_status}</strong>{" "}
                            {!health.is_rtx_40_or_50 && "· Requiere RTX 40/50"}
                          </p>
                        </div>
                        <button
                          type="button"
                          disabled={busyAction !== null || !health.is_rtx_40_or_50}
                          title={
                            health.is_rtx_40_or_50
                              ? "Activa Smooth Motion por driver para D3D12 (requiere Ventana Sin Bordes)"
                              : "Disponible oficialmente en tarjetas NVIDIA RTX Serie 40 y 50"
                          }
                          onClick={() =>
                            void handleAction(
                              health.smooth_motion_status === "on" ? "smooth_off" : "smooth_on",
                            )
                          }
                          className={`rounded-xl px-3 py-1.5 text-[11px] font-semibold transition disabled:opacity-35 ${
                            health.smooth_motion_status === "on"
                              ? "border border-emerald-400/30 bg-emerald-500/20 text-emerald-200 hover:bg-emerald-500/30"
                              : "border border-white/[0.14] bg-white/[0.08] text-white hover:bg-white/[0.15]"
                          }`}
                        >
                          {health.smooth_motion_status === "on" ? "Desactivar" : "Activar"}
                        </button>
                      </div>
                    </div>
                  </div>
                )}

                {/* ReBAR BIOS Guide */}
                {(!health.nvidia_bar1_large || !health.runtime_rebar_heap) && (
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-5 space-y-3">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div>
                        <p className="text-xs font-semibold text-white">
                          {health.rebar_guide_title}
                        </p>
                        <p className="text-[11px] text-zinc-400">
                          Placa detectada: {health.motherboard_maker} {health.motherboard_model}
                        </p>
                      </div>
                      {!confirmRebootUefi ? (
                        <button
                          type="button"
                          onClick={() => setConfirmRebootUefi(true)}
                          className="flex items-center gap-1.5 rounded-xl border border-white/[0.12] bg-white/[0.05] px-3 py-1.5 text-[11px] text-zinc-200 hover:bg-white/[0.1]"
                        >
                          <Power className="h-3.5 w-3.5 text-amber-300" />
                          Reiniciar en BIOS UEFI
                        </button>
                      ) : (
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => void handleAction("reboot_uefi")}
                            className="rounded-xl bg-rose-500/25 px-3 py-1.5 text-[11px] font-semibold text-rose-100 hover:bg-rose-500/40"
                          >
                            Confirmar reinicio (5 s)
                          </button>
                          <button
                            type="button"
                            onClick={() => setConfirmRebootUefi(false)}
                            className="rounded-xl px-2 py-1.5 text-[11px] text-zinc-400 hover:text-white"
                          >
                            Cancelar
                          </button>
                        </div>
                      )}
                    </div>
                    <ul className="space-y-1 text-[11px] text-zinc-300">
                      {health.rebar_guide_steps.map((s) => (
                        <li key={s}>{s}</li>
                      ))}
                    </ul>
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {section === "vram" && (
          <div className="max-w-3xl space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div>
                <h1 className="text-xl font-semibold text-white">
                  Monitor de VRAM y RAM por Aplicación
                </h1>
                <p className="mt-1 text-xs text-zinc-400">
                  Identifica navegadores, overlays o launchers que roban memoria de vídeo antes de jugar.
                </p>
              </div>
              <button
                type="button"
                onClick={() => void loadVram()}
                className="flex items-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.05] px-3.5 py-2 text-xs text-zinc-200 hover:bg-white/[0.1]"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                Actualizar ahora
              </button>
            </div>

            {vram && (
              <>
                <div className="grid gap-3 sm:grid-cols-3 tabular-nums">
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4">
                    <p className="text-[11px] text-zinc-400">VRAM dedicada usada (GPU)</p>
                    <p className="mt-1 text-2xl font-semibold text-white">
                      {vram.adapter_vram_used_mb} MB
                    </p>
                  </div>
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4">
                    <p className="text-[11px] text-zinc-400">RAM física libre</p>
                    <p className="mt-1 text-2xl font-semibold text-white">
                      {(vram.avail_ram_mb / 1024).toFixed(1)} GB
                    </p>
                  </div>
                  <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-4">
                    <p className="text-[11px] text-zinc-400">Commit libre</p>
                    <p className="mt-1 text-2xl font-semibold text-white">
                      {(vram.free_commit_mb / 1024).toFixed(1)} GB
                    </p>
                  </div>
                </div>

                <div className="space-y-2 border-t border-white/[0.06] pt-4">
                  {vram.top_processes.length === 0 ? (
                    <p className="text-xs text-zinc-500">
                      Ninguna otra aplicación está consumiendo VRAM dedicada significativa (&ge; 16 MB).
                    </p>
                  ) : (
                    vram.top_processes.map((proc) => (
                      <div
                        key={proc.pid}
                        className="flex items-center justify-between gap-4 rounded-2xl border border-white/[0.07] bg-white/[0.02] px-4 py-3 text-xs tabular-nums"
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="truncate font-semibold text-white">
                              {proc.display_name}
                            </span>
                            <span className="font-mono text-[10px] text-zinc-500">
                              PID {proc.pid}
                            </span>
                            {proc.protected && (
                              <span className="inline-flex items-center gap-1 rounded-full bg-white/[0.08] px-2 py-0.5 text-[10px] text-zinc-300">
                                <Shield className="h-2.5 w-2.5 text-emerald-300" />
                                Protegido
                              </span>
                            )}
                          </div>
                          <p className="mt-0.5 text-[11px] text-zinc-400">
                            VRAM: <strong className="text-zinc-200">{proc.vram_mb} MB</strong> · RAM:{" "}
                            <strong className="text-zinc-200">{proc.ram_mb} MB</strong>
                          </p>
                        </div>

                        {!proc.protected && (
                          <button
                            type="button"
                            disabled={closingPid === proc.pid}
                            onClick={() => void handleCloseConsumer(proc.pid)}
                            className="flex shrink-0 items-center gap-1.5 rounded-xl border border-rose-400/25 bg-rose-500/15 px-3 py-1.5 text-[11px] font-medium text-rose-100 hover:bg-rose-500/25 disabled:opacity-40"
                          >
                            {closingPid === proc.pid ? (
                              <Loader2 className="h-3 w-3 animate-spin" />
                            ) : (
                              <Trash2 className="h-3 w-3" />
                            )}
                            Cerrar app
                          </button>
                        )}
                      </div>
                    ))
                  )}
                </div>
              </>
            )}
          </div>
        )}

        {section === "storage" && (
          <div className="max-w-3xl space-y-6">
            <div>
              <h1 className="text-xl font-semibold text-white">
                Almacenamiento, Cachés e Integridad del Juego
              </h1>
              <p className="mt-1 text-xs text-zinc-400">
                Mueve las cachés pesadas de shaders y saves a un SSD con espacio de sobra, y valida el volcado del juego.
              </p>
            </div>

            {/* Sandbox Migration Card */}
            <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-5 space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <p className="text-xs font-semibold text-white">
                    Ubicación actual de Sandboxes, Cachés y Partidas
                  </p>
                  <p className="mt-1 font-mono text-[11px] text-zinc-400">
                    {currentSandboxBase}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={migratingStorage}
                  onClick={() => void handleMigrateStorage()}
                  className="btn-accent flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-40"
                >
                  {migratingStorage ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <FolderSync className="h-3.5 w-3.5" />
                  )}
                  Mover a otra carpeta/disco...
                </button>
              </div>

              <div className="grid gap-2.5 sm:grid-cols-3 tabular-nums">
                {disks.map((d) => (
                  <div
                    key={d.root_path}
                    className="rounded-xl border border-white/[0.07] bg-black/25 px-3.5 py-2.5 text-xs"
                  >
                    <div className="flex items-center justify-between">
                      <strong className="text-white">{d.root_path}</strong>
                      <span className="text-[10px] text-zinc-400">{d.drive_kind}</span>
                    </div>
                    <p className="mt-1 text-[11px] text-zinc-300">
                      {(d.free_mb / 1024).toFixed(0)} GB libres / {(d.total_mb / 1024).toFixed(0)} GB
                    </p>
                  </div>
                ))}
              </div>
            </div>

            {/* Game Dump Integrity Check */}
            <div className="rounded-2xl border border-white/[0.08] bg-white/[0.02] p-5 space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <p className="text-xs font-semibold text-white">
                    Verificación del volcado del juego
                  </p>
                  <p className="mt-0.5 text-[11px] text-zinc-400">
                    {activeGame ? activeGame.game_dir : "Selecciona un juego en Jugar."}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={!activeGame || checkingIntegrity}
                  onClick={() => void handleCheckIntegrity()}
                  className="flex items-center gap-1.5 rounded-xl border border-white/[0.12] bg-white/[0.06] px-4 py-2 text-xs font-medium text-white hover:bg-white/[0.12] disabled:opacity-40"
                >
                  {checkingIntegrity ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Sparkles className="h-3.5 w-3.5 text-indigo-300" />
                  )}
                  Comprobar archivos
                </button>
              </div>

              {integrity && (
                <div className="space-y-3 border-t border-white/[0.06] pt-4 text-xs">
                  <div className="flex items-center gap-2">
                    {integrity.ok && integrity.warnings.length === 0 ? (
                      <>
                        <CheckCircle2 className="h-4 w-4 text-emerald-400" />
                        <span className="font-semibold text-emerald-200">
                          Volcado íntegro ({integrity.dump_size_gb.toFixed(1)} GB · exe {integrity.game_exe_size_mb} MB · disco con {integrity.drive_free_gb.toFixed(1)} GB libres)
                        </span>
                      </>
                    ) : (
                      <>
                        <ShieldAlert className="h-4 w-4 text-amber-400" />
                        <span className="font-semibold text-amber-200">
                          Revisión completada ({integrity.dump_size_gb.toFixed(1)} GB · {integrity.file_count_sampled} archivos muestreados)
                        </span>
                      </>
                    )}
                  </div>
                  {integrity.warnings.map((w) => (
                    <p key={w} className="rounded-xl bg-amber-500/10 px-3 py-2 text-[11px] text-amber-200">
                      {w}
                    </p>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </motion.div>
  );
}
