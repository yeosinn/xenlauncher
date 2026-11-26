import { Check, Copy, Terminal } from "lucide-react";
import { useEffect, useRef, useState } from "react";

interface ColorConsoleProps {
  lines: string[];
  title?: string;
  maxHeightClass?: string;
  headerRight?: React.ReactNode;
}

function classifyLine(line: string): string {
  const lower = line.toLowerCase();
  if (
    lower.includes(" error ") ||
    lower.startsWith("error:") ||
    lower.includes("failed") ||
    lower.includes("panicked") ||
    lower.includes("refused") ||
    lower.includes("does not translate") ||
    lower.includes("device removed")
  ) {
    return "text-rose-300";
  }
  if (lower.includes(" warn")) {
    return "text-amber-300";
  }
  if (
    lower.includes("warm-up") ||
    lower.startsWith("pipelines ") ||
    lower.includes("host d3d12 device ready")
  ) {
    return "text-emerald-300";
  }
  return "text-zinc-300";
}

export function ColorConsole({
  lines,
  title = "Consola en vivo",
  maxHeightClass = "max-h-60",
  headerRight,
}: ColorConsoleProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
  }, [lines.length]);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // ignore clipboard denial
    }
  };

  return (
    <section className="glass-surface overflow-hidden rounded-2xl">
      <div className="flex items-center justify-between border-b border-white/[0.06] bg-white/[0.02] px-4 py-2.5">
        <div className="flex items-center gap-2 text-[11px] font-medium text-zinc-300">
          <Terminal className="h-3.5 w-3.5 text-indigo-400" />
          <span>{title}</span>
          <span className="rounded-full bg-white/[0.06] px-2 py-0.5 text-[10px] text-zinc-400 tabular-nums">
            {lines.length}
          </span>
        </div>

        <div className="flex items-center gap-2">
          {headerRight}
          <button
            type="button"
            onClick={() => void handleCopy()}
            className="flex items-center gap-1 rounded-lg border border-white/[0.07] bg-white/[0.03] px-2 py-1 text-[10px] text-zinc-400 transition hover:bg-white/[0.08] hover:text-zinc-200"
          >
            {copied ? (
              <>
                <Check className="h-3 w-3 text-emerald-400" />
                Copiado
              </>
            ) : (
              <>
                <Copy className="h-3 w-3" />
                Copiar
              </>
            )}
          </button>
        </div>
      </div>

      <div
        ref={scrollRef}
        className={`selectable ${maxHeightClass} overflow-y-auto bg-black/55 px-4 py-3 font-mono text-[11px] leading-relaxed`}
      >
        {lines.slice(-160).map((line, i) => (
          <div key={i} className={`whitespace-pre-wrap break-all ${classifyLine(line)}`}>
            {line}
          </div>
        ))}
      </div>
    </section>
  );
}
