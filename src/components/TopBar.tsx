import { ArrowUpCircle, Cpu, Loader2, Minus, RefreshCw, Square, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import xenIcon from "../assets/xen-badge.png";
import { windowControls } from "../lib/tauri";
import type { LauncherUpdateInfo } from "../lib/updater";
import type { HardwareInfo } from "../types/launcher";

interface TopBarProps {
  hardware: HardwareInfo | null;
  activeTaskKind: string | null;
  availableUpdate: LauncherUpdateInfo | null;
  onRefreshHardware: () => void;
  onOpenUpdates: () => void;
  onOpenSystem?: () => void;
}

export function TopBar({
  hardware,
  activeTaskKind,
  availableUpdate,
  onRefreshHardware,
  onOpenUpdates,
  onOpenSystem,
}: TopBarProps) {
  const [hwOpen, setHwOpen] = useState(false);
  const popRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!hwOpen) return;
    const onDown = (e: MouseEvent) => {
      if (popRef.current && !popRef.current.contains(e.target as Node)) {
        setHwOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [hwOpen]);

  const gpu = hardware?.primary_gpu;
  const gpuShort = gpu
    ? gpu.name
        .replace(/^NVIDIA GeForce /i, "")
        .replace(/^AMD Radeon /i, "Radeon ")
        .replace(/\s+\d+GB$/i, "")
    : "PC";
  const ramGb = hardware ? Math.round(hardware.total_ram_mb / 1024) : 0;

  return (
    <header className="relative z-40 flex h-11 shrink-0 items-center justify-between px-4">
      <div
        data-tauri-drag-region
        className="flex flex-1 items-center gap-2.5 py-2 pr-4"
      >
        <img
          src={xenIcon}
          alt="Xen"
          data-tauri-drag-region
          className="pointer-events-none h-5 w-5 rounded-md object-contain drop-shadow-[0_0_8px_rgba(124,58,237,0.45)]"
        />

        <span
          data-tauri-drag-region
          className="text-[11px] font-semibold tracking-[0.24em] text-zinc-200 uppercase"
        >
          Xen
        </span>
      </div>

      <div className="flex items-center gap-2">
        {availableUpdate && (
          <button
            type="button"
            onClick={onOpenUpdates}
            className="flex items-center gap-1.5 rounded-full border border-emerald-400/30 bg-emerald-500/15 px-2.5 py-1 text-[11px] font-medium text-emerald-200 transition hover:bg-emerald-500/25"
            title="Ir a Ajustes para actualizar Xen"
          >
            <ArrowUpCircle className="h-3.5 w-3.5 text-emerald-300" />
            <span>v{availableUpdate.version}</span>
          </button>
        )}

        {activeTaskKind && (
          <div className="flex items-center gap-1.5 rounded-full border border-white/[0.1] bg-white/[0.06] px-2.5 py-1 text-[11px] font-medium text-zinc-100">
            <Loader2
              style={{ color: "var(--accent)" }}
              className="h-3 w-3 animate-spin"
            />
            <span>
              {activeTaskKind === "warm"
                ? "Precalentando"
                : "Jugando"}
            </span>
          </div>
        )}

        <div ref={popRef} className="relative">
          <button
            type="button"
            onClick={() => setHwOpen((v) => !v)}
            className="hidden items-center gap-1.5 rounded-full border border-white/[0.07] bg-white/[0.03] px-2.5 py-1 text-[11px] text-zinc-400 transition hover:border-white/[0.15] hover:text-zinc-200 sm:flex"
          >
            <Cpu className="h-3 w-3 text-zinc-500" />
            <span className="max-w-[200px] truncate tabular-nums">
              {hardware ? `${gpuShort} · ${ramGb} GB` : "..."}
            </span>
          </button>

          <AnimatePresence>
            {hwOpen && hardware && (
              <motion.div
                initial={{ opacity: 0, y: -6, scale: 0.97 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: -6, scale: 0.97 }}
                transition={{ duration: 0.16 }}
                className="glass-popover absolute right-0 top-9 z-50 w-72 rounded-2xl p-4 text-xs"
              >
                <div className="mb-3 flex items-center justify-between">
                  <span className="font-semibold text-white">Equipo detectado</span>
                  <button
                    type="button"
                    onClick={onRefreshHardware}
                    className="flex items-center gap-1 rounded-lg px-2 py-1 text-[10px] text-zinc-300 hover:bg-white/[0.07]"
                  >
                    <RefreshCw className="h-3 w-3" />
                    Refrescar
                  </button>
                </div>
                <div className="space-y-2 text-[11px] tabular-nums">
                  {gpu && (
                    <div className="rounded-xl border border-white/[0.06] bg-black/30 p-3">
                      <p className="font-medium text-zinc-100">{gpu.name}</p>
                      <p className="mt-1 text-zinc-400">
                        VRAM {(gpu.dedicated_vram_mb / 1024).toFixed(1)} GB ·{" "}
                        {gpu.wave_hint}
                      </p>
                    </div>
                  )}
                  <div className="grid grid-cols-2 gap-2">
                    <div className="rounded-xl border border-white/[0.06] bg-black/25 p-2.5">
                      <span className="block text-[10px] text-zinc-500">RAM</span>
                      <span className="font-medium text-zinc-200">
                        {(hardware.avail_ram_mb / 1024).toFixed(1)} /{" "}
                        {(hardware.total_ram_mb / 1024).toFixed(0)} GB
                      </span>
                    </div>
                    <div className="rounded-xl border border-white/[0.06] bg-black/25 p-2.5">
                      <span className="block text-[10px] text-zinc-500">CPU</span>
                      <span className="font-medium text-zinc-200">
                        {hardware.logical_cpus} hilos
                      </span>
                    </div>
                  </div>
                  {onOpenSystem && (
                    <button
                      type="button"
                      onClick={() => {
                        setHwOpen(false);
                        onOpenSystem();
                      }}
                      className="w-full rounded-xl border border-white/[0.08] bg-white/[0.05] py-2 text-center text-[11px] font-medium text-zinc-200 hover:bg-white/[0.1]"
                    >
                      Abrir Doctor Windows y VRAM →
                    </button>
                  )}
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>

        <div className="flex items-center gap-0.5 rounded-full p-0.5">
          <button
            type="button"
            onClick={() => void windowControls.minimize()}
            aria-label="Minimizar"
            className="flex h-6 w-7 items-center justify-center rounded-full text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
          >
            <Minus className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void windowControls.toggleMaximize()}
            aria-label="Maximizar"
            className="flex h-6 w-7 items-center justify-center rounded-full text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
          >
            <Square className="h-2.5 w-2.5" />
          </button>
          <button
            type="button"
            onClick={() => void windowControls.close()}
            aria-label="Cerrar"
            className="flex h-6 w-7 items-center justify-center rounded-full text-zinc-400 transition hover:bg-rose-500/25 hover:text-rose-200"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </header>
  );
}
