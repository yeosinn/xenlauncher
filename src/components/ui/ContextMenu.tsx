import { motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

export type ContextMenuItem =
  | { type: "separator"; key: string }
  | { type: "header"; key: string; label: string }
  | {
      type: "action";
      key: string;
      label: string;
      hint?: string;
      icon?: ReactNode;
      tone?: "default" | "accent" | "emerald" | "danger";
      disabled?: boolean;
      onSelect: () => void | Promise<void>;
    };

interface ContextMenuProps {
  x: number;
  y: number;
  items: ContextMenuItem[];
  onClose: () => void;
}

export function ContextMenu({ x, y, items, onClose }: ContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({
    left: x,
    top: y,
  });

  useLayoutEffect(() => {
    const el = menuRef.current;
    const width = el?.offsetWidth ?? 232;
    const height = el?.offsetHeight ?? 260;
    const pad = 10;
    const maxLeft = Math.max(pad, window.innerWidth - width - pad);
    const maxTop = Math.max(pad, window.innerHeight - height - pad);
    setPos({
      left: Math.min(Math.max(pad, x), maxLeft),
      top: Math.min(Math.max(pad, y), maxTop),
    });
  }, [x, y, items]);

  useEffect(() => {
    const onMouseDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    const onBlur = () => onClose();
    const onScroll = () => onClose();

    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", onBlur);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [onClose]);

  return (
    <motion.div
      ref={menuRef}
      initial={{ opacity: 0, scale: 0.96 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.96 }}
      transition={{ duration: 0.12 }}
      style={{ left: pos.left, top: pos.top }}
      className="glass-popover fixed z-[100] w-60 overflow-hidden rounded-2xl p-1.5 text-xs"
      onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((item) => {
        if (item.type === "separator") {
          return (
            <div
              key={item.key}
              className="my-1 border-t border-white/[0.07]"
            />
          );
        }
        if (item.type === "header") {
          return (
            <div
              key={item.key}
              className="truncate px-2.5 py-1 text-[10px] font-semibold tracking-wider text-zinc-500 uppercase"
            >
              {item.label}
            </div>
          );
        }

        const toneCls =
          item.tone === "danger"
            ? "text-rose-200 hover:bg-rose-500/20"
            : item.tone === "emerald"
              ? "text-emerald-200 hover:bg-emerald-500/15"
              : item.tone === "accent"
                ? "text-indigo-200 hover:bg-indigo-500/20"
                : "text-zinc-200 hover:bg-white/[0.08]";

        return (
          <button
            key={item.key}
            type="button"
            disabled={item.disabled}
            onClick={() => {
              onClose();
              void item.onSelect();
            }}
            className={`flex w-full items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left transition disabled:opacity-40 ${toneCls}`}
          >
            {item.icon && (
              <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center opacity-85">
                {item.icon}
              </span>
            )}
            <span className="min-w-0 flex-1 truncate font-medium">
              {item.label}
            </span>
            {item.hint && (
              <span className="shrink-0 text-[10px] text-zinc-500">
                {item.hint}
              </span>
            )}
          </button>
        );
      })}
    </motion.div>
  );
}
