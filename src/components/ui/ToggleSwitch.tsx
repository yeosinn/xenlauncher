interface ToggleSwitchProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
  disabled?: boolean;
  tone?: "accent" | "emerald";
}

export function ToggleSwitch({
  checked,
  onChange,
  label,
  description,
  disabled = false,
  tone = "accent",
}: ToggleSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => !disabled && onChange(!checked)}
      className={`group flex w-full items-center justify-between gap-4 rounded-2xl border border-white/[0.06] bg-white/[0.02] px-4 py-3 text-left transition ${
        disabled
          ? "cursor-not-allowed opacity-45"
          : "cursor-pointer hover:border-white/[0.12] hover:bg-white/[0.04]"
      }`}
    >
      <div className="min-w-0 flex-1">
        <span className="block text-xs font-medium text-zinc-100">{label}</span>
        {description && (
          <span className="mt-0.5 block text-[11px] leading-relaxed text-zinc-400">
            {description}
          </span>
        )}
      </div>

      <span
        style={
          checked
            ? {
                backgroundColor:
                  tone === "emerald" ? "#10b981" : "var(--accent)",
                boxShadow:
                  tone === "emerald"
                    ? "0 0 14px -2px rgba(16,185,129,0.75)"
                    : "0 0 14px -2px var(--accent-glow)",
              }
            : undefined
        }
        className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors duration-200 ${
          checked ? "" : "bg-white/[0.13]"
        }`}
      >
        <span
          className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white shadow-sm transition-transform duration-200 ${
            checked ? "translate-x-[19px]" : "translate-x-[3px]"
          }`}
        />
      </span>
    </button>
  );
}
