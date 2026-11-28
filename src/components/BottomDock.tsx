import {
  Activity,
  Cpu,
  Flame,
  Layers,
  Play,
  SlidersHorizontal,
} from "lucide-react";
import { motion } from "motion/react";
import type { DockTab } from "../types/launcher";

interface BottomDockProps {
  activeTab: DockTab;
  onSelect: (tab: DockTab) => void;
  activeTaskKind: string | null;
  hasAttentionVersions?: boolean;
}

const ITEMS: {
  id: DockTab;
  label: string;
  shortcut: string;
  icon: typeof Play;
}[] = [
  { id: "play", label: "Jugar", shortcut: "Ctrl+1", icon: Play },
  { id: "versions", label: "Versiones", shortcut: "Ctrl+2", icon: Layers },
  { id: "shaders", label: "Shaders", shortcut: "Ctrl+3", icon: Flame },
  { id: "system", label: "Sistema", shortcut: "Ctrl+4", icon: Cpu },
  { id: "settings", label: "Ajustes", shortcut: "Ctrl+5", icon: SlidersHorizontal },
  { id: "logs", label: "Logs", shortcut: "Ctrl+6", icon: Activity },
];

export function BottomDock({
  activeTab,
  onSelect,
  activeTaskKind,
  hasAttentionVersions = false,
}: BottomDockProps) {
  return (
    <nav
      aria-label="Navegacion principal"
      className="pointer-events-none fixed inset-x-0 bottom-5 z-40 flex justify-center px-4"
    >
      <div className="glass-dock pointer-events-auto flex items-center gap-1 rounded-[22px] p-1.5">
        {ITEMS.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.id;
          const hasPulse =
            (item.id === "shaders" && activeTaskKind === "warm") ||
            (item.id === "play" && activeTaskKind === "run");
          const needsSetupDot = item.id === "versions" && hasAttentionVersions;

          return (
            <button
              key={item.id}
              type="button"
              title={`${item.label} (${item.shortcut})`}
              onClick={() => onSelect(item.id)}
              className={`group relative flex items-center gap-2 rounded-2xl px-4 py-2 text-xs font-medium transition-colors duration-150 ${
                active ? "text-white" : "text-zinc-400 hover:text-zinc-100"
              }`}
            >
              {active && (
                <motion.div
                  layoutId="dock-active-pill"
                  transition={{ type: "spring", stiffness: 460, damping: 36 }}
                  style={{
                    boxShadow:
                      "inset 0 1px 0 rgba(255,255,255,0.16), 0 8px 20px -10px var(--accent-glow)",
                  }}
                  className="absolute inset-0 rounded-2xl bg-white/[0.12]"
                />
              )}

              <Icon
                style={active ? { color: "var(--accent)" } : undefined}
                className={`relative z-10 h-4 w-4 transition-transform duration-200 group-hover:scale-110 ${
                  active ? "" : "text-zinc-400 group-hover:text-zinc-200"
                }`}
              />
              <span className="relative z-10">{item.label}</span>

              {hasPulse && (
                <span className="relative z-10 h-1.5 w-1.5 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.95)] animate-pulse" />
              )}
              {needsSetupDot && !hasPulse && (
                <span
                  style={{ backgroundColor: "var(--accent)" }}
                  className="relative z-10 h-1.5 w-1.5 rounded-full"
                />
              )}
            </button>
          );
        })}
      </div>
    </nav>
  );
}
