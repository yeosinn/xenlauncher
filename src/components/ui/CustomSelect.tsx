import { Check, ChevronDown } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";

export interface SelectOption {
  value: string;
  label: string;
  subtitle?: string;
  badge?: string;
  badgeTone?: "emerald" | "indigo" | "amber" | "zinc";
  iconUrl?: string | null;
}

interface CustomSelectProps {
  value: string;
  options: SelectOption[];
  placeholder?: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  className?: string;
  direction?: "down" | "up";
  compact?: boolean;
}

const BADGE_CLASSES: Record<NonNullable<SelectOption["badgeTone"]>, string> = {
  emerald: "bg-emerald-500/15 text-emerald-300 border-emerald-400/25",
  indigo: "bg-indigo-500/15 text-indigo-300 border-indigo-400/25",
  amber: "bg-amber-500/15 text-amber-300 border-amber-400/25",
  zinc: "bg-white/[0.06] text-zinc-400 border-white/[0.08]",
};

export function CustomSelect({
  value,
  options,
  placeholder = "Seleccionar...",
  onChange,
  disabled = false,
  className = "",
  direction = "down",
  compact = false,
}: CustomSelectProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  const selected = options.find((o) => o.value === value) ?? null;

  useEffect(() => {
    if (!open) return;
    const handleClick = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", handleClick);
    document.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleClick);
      document.removeEventListener("keydown", handleKey);
    };
  }, [open]);

  const popoverPos = direction === "up" ? "bottom-full mb-2" : "top-full mt-2";

  return (
    <div ref={rootRef} className={`relative ${className}`}>
      <button
        type="button"
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        className={`flex w-full items-center justify-between gap-2.5 rounded-xl border text-left transition ${
          compact ? "px-3 py-2" : "px-3.5 py-2.5"
        } ${
          open
            ? "border-white/25 bg-white/[0.09]"
            : "border-white/[0.09] bg-black/40 hover:border-white/[0.18] hover:bg-white/[0.05]"
        } disabled:cursor-not-allowed disabled:opacity-45`}
      >
        {selected?.iconUrl && (
          <img
            src={selected.iconUrl}
            alt=""
            className="h-4 w-4 shrink-0 rounded-[4px] object-contain"
          />
        )}
        <div className="min-w-0 flex-1">
          {selected ? (
            <div className="flex items-center gap-2">
              <span className="truncate text-xs font-medium text-zinc-100">
                {selected.label}
              </span>
              {selected.badge && (
                <span
                  className={`shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-medium ${
                    BADGE_CLASSES[selected.badgeTone ?? "zinc"]
                  }`}
                >
                  {selected.badge}
                </span>
              )}
            </div>
          ) : (
            <span className="text-xs text-zinc-500">{placeholder}</span>
          )}
          {selected?.subtitle && !compact && (
            <p className="mt-0.5 truncate text-[10px] text-zinc-500">
              {selected.subtitle}
            </p>
          )}
        </div>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-zinc-400 transition-transform duration-200 ${
            open ? "rotate-180 text-white" : ""
          }`}
        />
      </button>

      <AnimatePresence>
        {open && options.length > 0 && (
          <motion.div
            initial={{ opacity: 0, y: direction === "up" ? 6 : -6, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: direction === "up" ? 6 : -6, scale: 0.98 }}
            transition={{ duration: 0.16, ease: "easeOut" }}
            className={`glass-popover absolute left-0 right-0 z-50 max-h-64 overflow-y-auto rounded-2xl p-1.5 ${popoverPos}`}
          >
            {options.map((opt) => {
              const isSelected = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  className={`flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2 text-left transition ${
                    isSelected
                      ? "bg-white/[0.11] text-white"
                      : "text-zinc-300 hover:bg-white/[0.06] hover:text-white"
                  }`}
                >
                  {opt.iconUrl && (
                    <img
                      src={opt.iconUrl}
                      alt=""
                      className="h-4 w-4 shrink-0 rounded-[4px] object-contain"
                    />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-xs font-medium">
                        {opt.label}
                      </span>
                      {opt.badge && (
                        <span
                          className={`shrink-0 rounded-full border px-1.5 py-0.5 text-[10px] ${
                            BADGE_CLASSES[opt.badgeTone ?? "zinc"]
                          }`}
                        >
                          {opt.badge}
                        </span>
                      )}
                    </div>
                    {opt.subtitle && (
                      <p className="mt-0.5 truncate text-[10px] text-zinc-500">
                        {opt.subtitle}
                      </p>
                    )}
                  </div>
                  {isSelected && (
                    <Check className="h-3.5 w-3.5 shrink-0 text-white" />
                  )}
                </button>
              );
            })}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
