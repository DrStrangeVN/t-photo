// language: TypeScript, file: src/components/TopBar.tsx, target: macOS Tahoe 26 Frameless Titlebar
import React from "react";
import {
  Bot,
  Command,
  Download,
  FolderSync,
  ImagePlus,
  Keyboard,
  LayoutGrid,
  Moon,
  PanelBottom,
  PanelLeft,
  PanelRight,
  Redo2,
  SlidersHorizontal,
  Sun,
  Undo2,
  Wand2,
} from "lucide-react";
import type { StudioLang, StudioMode } from "../types/photo";
import { tr } from "../i18n";

interface Props {
  mode: StudioMode;
  onModeChange: (m: StudioMode) => void;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  glassLevel: number;
  onGlassChange: (g: number) => void;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onImport: () => void;
  onOpenBatchStudio: () => void;
  onExport: () => void;
  onShowShortcuts: () => void;
  onOpenPalette: () => void;
  lang: StudioLang;
  onToggleLang: () => void;
  showLeftDock: boolean;
  showRightDock: boolean;
  showFilmstrip: boolean;
  onToggleLeftDock: () => void;
  onToggleRightDock: () => void;
  onToggleFilmstrip: () => void;
}

export const TopBar: React.FC<Props> = ({
  mode,
  onModeChange,
  theme,
  onToggleTheme,
  glassLevel,
  onGlassChange,
  canUndo,
  canRedo,
  onUndo,
  onRedo,
  onImport,
  onOpenBatchStudio,
  onExport,
  onShowShortcuts,
  onOpenPalette,
  lang,
  onToggleLang,
  showLeftDock,
  showRightDock,
  showFilmstrip,
  onToggleLeftDock,
  onToggleRightDock,
  onToggleFilmstrip,
}) => {
  return (
    <header
      data-tauri-drag-region
      className="h-12 shrink-0 px-3 flex items-center justify-between border-b glass-panel"
      style={{ borderColor: "var(--hairline)", paddingLeft: "84px" }}
    >
      {/* Left: Option 01 Media Pillar Wordmark + Undo/Redo */}
      <div className="flex items-center gap-3" data-tauri-drag-region>
        <div className="flex items-center gap-2 pointer-events-none">
          <span className="w-2 h-2 rounded-full" style={{ background: "var(--accent)" }} />
          <span className="text-[13px] tracking-tight">
            <strong className="font-bold">T-</strong>
            <span className="font-medium">Photo</span>
          </span>
        </div>

        <div className="flex items-center gap-0.5 ml-1">
          <button
            type="button"
            disabled={!canUndo}
            onClick={onUndo}
            className="p-1.5 rounded-lg cursor-pointer disabled:opacity-35"
            style={{ color: "var(--ink-2)" }}
            title="Hoàn tác (⌘Z)"
          >
            <Undo2 className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            disabled={!canRedo}
            onClick={onRedo}
            className="p-1.5 rounded-lg cursor-pointer disabled:opacity-35"
            style={{ color: "var(--ink-2)" }}
            title="Làm lại (⌘⇧Z)"
          >
            <Redo2 className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Center: Clean 4-Mode Segmented Studio Pill */}
      <nav className="flex items-center gap-1 p-1 rounded-xl" style={{ background: "var(--well-bg)" }}>
        {(
          [
            ["library", tr(lang, "nav.library"), LayoutGrid],
            ["develop", tr(lang, "nav.develop"), SlidersHorizontal],
            ["plugins", tr(lang, "nav.plugins"), Wand2],
            ["ai-mcp", tr(lang, "nav.aiMcp"), Bot],
          ] as const
        ).map(([id, label, Icon]) => {
          const active = mode === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onModeChange(id)}
              className="flex items-center gap-1.5 px-3 py-1 rounded-lg text-xs font-medium cursor-pointer transition-colors"
              style={{
                background: active ? "var(--accent-soft)" : "transparent",
                color: active ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              <Icon className="w-3.5 h-3.5" />
              <span>{label}</span>
            </button>
          );
        })}
      </nav>

      {/* Right: Dock Toggles + Glass/Theme + Import/Export */}
      <div className="flex items-center gap-1.5">
        {mode === "develop" && (
          <div className="flex items-center gap-0.5 mr-1">
            <button
              type="button"
              onClick={onToggleLeftDock}
              className="p-1.5 rounded-lg cursor-pointer"
              style={{
                background: showLeftDock ? "var(--control-bg)" : "transparent",
                color: showLeftDock ? "var(--ink-1)" : "var(--ink-3)",
              }}
              title="Ẩn/hiện bảng Preset trái (F7)"
            >
              <PanelLeft className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={onToggleFilmstrip}
              className="p-1.5 rounded-lg cursor-pointer"
              style={{
                background: showFilmstrip ? "var(--control-bg)" : "transparent",
                color: showFilmstrip ? "var(--ink-1)" : "var(--ink-3)",
              }}
              title="Ẩn/hiện thanh Filmstrip dưới (F6)"
            >
              <PanelBottom className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={onToggleRightDock}
              className="p-1.5 rounded-lg cursor-pointer"
              style={{
                background: showRightDock ? "var(--control-bg)" : "transparent",
                color: showRightDock ? "var(--ink-1)" : "var(--ink-3)",
              }}
              title="Ẩn/hiện bảng Thông số phải (F8)"
            >
              <PanelRight className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        <button
          type="button"
          onClick={() => {
            const steps = [0.86, 0.74, 0.56, 0.0];
            const idx = steps.findIndex((s) => Math.abs(s - glassLevel) < 0.08);
            onGlassChange(steps[(idx + 1) % steps.length]);
          }}
          className="px-2 py-1 rounded-lg text-[10px] font-mono-num cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          title="Chuyển mức độ trong suốt Liquid Glass (Crystal / Clear / Loon / Solid)"
        >
          Glass {Math.round(glassLevel * 100)}%
        </button>

        <button
          type="button"
          onClick={onOpenPalette}
          className="flex items-center gap-1 px-2 py-1 rounded-lg text-[10px] font-mono-num cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          title={tr(lang, "top.palette")}
        >
          <Command className="w-3 h-3" />
          <span>⇧P</span>
        </button>

        <button
          type="button"
          onClick={onToggleLang}
          className="px-2 py-1 rounded-lg text-[10px] font-mono-num font-semibold cursor-pointer uppercase"
          style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          title={tr(lang, "top.lang")}
        >
          {lang}
        </button>

        <button
          type="button"
          onClick={onToggleTheme}
          className="p-1.5 rounded-lg cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          title={tr(lang, "top.theme")}
        >
          {theme === "dark" ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
        </button>

        <button
          type="button"
          onClick={onShowShortcuts}
          className="p-1.5 rounded-lg cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          title={tr(lang, "top.shortcuts")}
        >
          <Keyboard className="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          onClick={onImport}
          className="p-1.5 rounded-lg cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          title={tr(lang, "top.import")}
        >
          <ImagePlus className="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          onClick={onOpenBatchStudio}
          className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
          style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
          title="Lightroom Batch Folder Studio: Auto Crop + Preset + Logo + Đổi tên đồng loạt (⌘⇧B)"
        >
          <FolderSync className="w-3.5 h-3.5" />
          <span className="hidden xl:inline">Batch</span>
        </button>

        <button
          type="button"
          onClick={onExport}
          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-semibold cursor-pointer"
          style={{ background: "var(--accent)", color: "#FFFFFF" }}
          title="Xuất ảnh chất lượng cao (⌘E)"
        >
          <Download className="w-3.5 h-3.5" />
          {tr(lang, "top.export")}
        </button>
      </div>
    </header>
  );
};
