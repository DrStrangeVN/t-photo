// language: TypeScript, file: src/components/CommandPalette.tsx, target: React 19 Quick Command Palette (⌘⇧P)
import React, { useEffect, useMemo, useRef, useState } from "react";
import { Command, Search } from "lucide-react";
import type { StudioLang } from "../types/photo";
import { tr } from "../i18n";

export interface PaletteCommand {
  id: string;
  title: string;
  category: string;
  shortcut?: string;
  keywords?: string;
  run: () => void;
}

interface Props {
  open: boolean;
  onClose: () => void;
  commands: PaletteCommand[];
  lang: StudioLang;
}

export const CommandPalette: React.FC<Props> = ({ open, onClose, commands, lang }) => {
  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setSelectedIdx(0);
      setTimeout(() => inputRef.current?.focus(), 16);
    }
  }, [open]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commands;
    return commands.filter((c) =>
      `${c.title} ${c.category} ${c.keywords ?? ""}`.toLowerCase().includes(q),
    );
  }, [commands, query]);

  useEffect(() => {
    setSelectedIdx((idx) => Math.max(0, Math.min(idx, Math.max(0, filtered.length - 1))));
  }, [filtered.length]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] px-4"
      style={{ background: "rgba(5, 7, 12, 0.56)", backdropFilter: "blur(6px)" }}
      onClick={onClose}
    >
      <div
        className="w-full max-w-lg rounded-2xl overflow-hidden shadow-2xl border glass-panel"
        style={{ borderColor: "var(--hairline-strong)" }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2.5 px-3.5 py-3 border-b" style={{ borderColor: "var(--hairline)" }}>
          <Search className="w-4 h-4 shrink-0" style={{ color: "var(--ink-3)" }} />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIdx(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIdx((i) => Math.min(filtered.length - 1, i + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIdx((i) => Math.max(0, i - 1));
              } else if (e.key === "Enter" && filtered[selectedIdx]) {
                e.preventDefault();
                const cmd = filtered[selectedIdx];
                onClose();
                cmd.run();
              }
            }}
            placeholder={tr(lang, "palette.placeholder")}
            className="flex-1 bg-transparent text-xs outline-none"
            style={{ color: "var(--ink-1)" }}
          />
          <span
            className="px-1.5 py-0.5 rounded text-[10px] font-mono-num"
            style={{ background: "var(--control-bg)", color: "var(--ink-3)" }}
          >
            ESC
          </span>
        </div>

        <div className="max-h-[340px] overflow-y-auto p-1.5 space-y-0.5">
          {filtered.length === 0 ? (
            <div className="py-8 text-center text-xs" style={{ color: "var(--ink-3)" }}>
              {tr(lang, "palette.empty")}
            </div>
          ) : (
            filtered.map((cmd, idx) => {
              const active = idx === selectedIdx;
              return (
                <button
                  key={cmd.id}
                  type="button"
                  onMouseEnter={() => setSelectedIdx(idx)}
                  onClick={() => {
                    onClose();
                    cmd.run();
                  }}
                  className="w-full flex items-center justify-between px-3 py-2 rounded-xl text-left cursor-pointer transition-colors"
                  style={{
                    background: active ? "var(--accent-soft)" : "transparent",
                    color: active ? "var(--accent-text)" : "var(--ink-1)",
                  }}
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <Command className="w-3.5 h-3.5 shrink-0 opacity-70" />
                    <span className="text-xs font-medium truncate">{cmd.title}</span>
                  </div>
                  <div className="flex items-center gap-2 shrink-0 ml-2">
                    <span className="text-[10px]" style={{ color: "var(--ink-3)" }}>
                      {cmd.category}
                    </span>
                    {cmd.shortcut && (
                      <span
                        className="px-1.5 py-0.5 rounded text-[10px] font-mono-num"
                        style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                      >
                        {cmd.shortcut}
                      </span>
                    )}
                  </div>
                </button>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
