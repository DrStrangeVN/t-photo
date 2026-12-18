// language: TypeScript, file: src/components/TrayPopoverView.tsx, target: macOS Tahoe Liquid Glass Menu Bar Popover
import React, { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { FolderPlus, Moon, Power, Sparkles, Sun, Wand2, ExternalLink } from "lucide-react";
import { api } from "../engine/tauriApi";

const GLASS_PRESETS = [
  { label: "Crystal", value: 0.86 },
  { label: "Clear", value: 0.74 },
  { label: "Loon", value: 0.56 },
  { label: "Solid", value: 0.0 },
];

export const TrayPopoverView: React.FC = () => {
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [glass, setGlass] = useState<number>(0.56);
  const [photoCount, setPhotoCount] = useState<number>(0);
  const [presetCount, setPresetCount] = useState<number>(152);
  const [pluginCount, setPluginCount] = useState<number>(24);

  const applyVisualVars = useCallback((t: "dark" | "light", g: number) => {
    document.documentElement.setAttribute("data-theme", t);
    const solid = g <= 0.04;
    const wAlpha = solid ? 1.0 : Number(Math.max(0.54, 0.94 - g * 0.42).toFixed(2));
    const pAlpha = solid ? 1.0 : Number(Math.max(0.66, 0.96 - g * 0.30).toFixed(2));
    const cAlpha = solid ? 1.0 : Number(Math.max(0.68, 0.96 - g * 0.28).toFixed(2));
    document.documentElement.style.setProperty("--window-alpha", String(wAlpha));
    document.documentElement.style.setProperty("--panel-alpha", String(pAlpha));
    document.documentElement.style.setProperty("--card-alpha", String(cAlpha));
  }, []);

  const refreshCounts = useCallback(() => {
    Promise.all([
      api.listCatalogPhotos().catch(() => null),
      api.listAllPresets().catch(() => null),
      api.listPlugins().catch(() => null),
    ]).then(([ph, pr, pl]) => {
      if (ph) setPhotoCount(ph.length);
      if (pr) setPresetCount(pr.length);
      if (pl) setPluginCount(pl.length);
    });
  }, []);

  useEffect(() => {
    applyVisualVars(theme, glass);
  }, [theme, glass, applyVisualVars]);

  useEffect(() => {
    refreshCounts();
    const onFocus = () => refreshCounts();
    window.addEventListener("focus", onFocus);

    const unsubPromise = listen<{ theme: "dark" | "light"; glassLevel: number }>(
      "studio-appearance-changed",
      (ev) => {
        setTheme(ev.payload.theme);
        setGlass(ev.payload.glassLevel);
      },
    );
    return () => {
      window.removeEventListener("focus", onFocus);
      unsubPromise.then((u) => u());
    };
  }, [refreshCounts]);

  const changeAppearance = (nextTheme: "dark" | "light", nextGlass: number) => {
    setTheme(nextTheme);
    setGlass(nextGlass);
    api.syncAppearanceAcrossWindows(nextTheme, nextGlass).catch(() => {});
  };

  return (
    <div className="w-full h-full flex flex-col justify-between p-3.5 studio-shell">
      {/* Band 1: Header Bar */}
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <span className="w-2 h-2 rounded-full" style={{ background: "var(--accent)" }} />
          <div>
            <div className="text-[13px] font-semibold tracking-tight leading-tight">
              <strong>T-</strong>
              <span className="font-medium">Photo</span>
            </div>
            <div className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>
              Rust GPU · MCP Online · {presetCount} Presets
            </div>
          </div>
        </div>
        <button
          type="button"
          onClick={() => changeAppearance(theme === "dark" ? "light" : "dark", glass)}
          className="w-7 h-7 rounded-lg flex items-center justify-center cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          title="Đổi Sáng / Tối"
        >
          {theme === "dark" ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
        </button>
      </div>

      {/* Band 2: Telemetry Bento Card */}
      <div className="glass-card p-3 space-y-2 mt-2.5">
        <div className="grid grid-cols-3 gap-2 text-center">
          <div className="p-1.5 rounded-lg" style={{ background: "var(--well-bg)" }}>
            <div className="text-sm font-semibold font-mono-num">{photoCount}</div>
            <div className="text-[10px]" style={{ color: "var(--ink-3)" }}>Ảnh Studio</div>
          </div>
          <div className="p-1.5 rounded-lg" style={{ background: "var(--well-bg)" }}>
            <div className="text-sm font-semibold font-mono-num">{presetCount}</div>
            <div className="text-[10px]" style={{ color: "var(--ink-3)" }}>Presets</div>
          </div>
          <div className="p-1.5 rounded-lg" style={{ background: "var(--well-bg)" }}>
            <div className="text-sm font-semibold font-mono-num" style={{ color: "var(--ok)" }}>
              {pluginCount}
            </div>
            <div className="text-[10px]" style={{ color: "var(--ink-3)" }}>Plugins</div>
          </div>
        </div>
      </div>

      {/* Band 3: Quick Actions + Glass Sync Presets */}
      <div className="glass-card p-2.5 space-y-1.5 mt-2">
        <button
          type="button"
          onClick={() => api.triggerQuickActionFromPopover("import")}
          className="w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-xs cursor-pointer transition-colors hover:opacity-90"
          style={{ background: "var(--well-bg)", color: "var(--ink-1)" }}
        >
          <span className="flex items-center gap-2">
            <FolderPlus className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
            Nhập ảnh mới vào Studio
          </span>
          <span className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>⌘O</span>
        </button>
        <button
          type="button"
          onClick={() => api.triggerQuickActionFromPopover("auto-enhance")}
          className="w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-xs cursor-pointer transition-colors hover:opacity-90"
          style={{ background: "var(--well-bg)", color: "var(--ink-1)" }}
        >
          <span className="flex items-center gap-2">
            <Sparkles className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
            AI Auto Enhance 1 chạm
          </span>
          <span className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>⌘⇧A</span>
        </button>
        <button
          type="button"
          onClick={() => api.triggerQuickActionFromPopover("plugins")}
          className="w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-xs cursor-pointer transition-colors hover:opacity-90"
          style={{ background: "var(--well-bg)", color: "var(--ink-1)" }}
        >
          <span className="flex items-center gap-2">
            <Wand2 className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
            Mở kho {pluginCount} Plugin &amp; MCP Hub
          </span>
          <span className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>⌘3</span>
        </button>

        {/* Glass Transparency Sync Bar */}
        <div className="grid grid-cols-4 gap-1 pt-1">
          {GLASS_PRESETS.map((gp) => (
            <button
              key={gp.label}
              type="button"
              onClick={() => changeAppearance(theme, gp.value)}
              className="py-1 rounded-md text-[10px] font-medium cursor-pointer"
              style={{
                background: Math.abs(glass - gp.value) < 0.05 ? "var(--accent-soft)" : "var(--control-bg)",
                color: Math.abs(glass - gp.value) < 0.05 ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              {gp.label}
            </button>
          ))}
        </div>
      </div>

      {/* Band 4: Footer Bar (1-Click Quit Law) */}
      <div className="flex items-center gap-2 mt-2.5">
        <button
          type="button"
          onClick={() => api.openMainWindow()}
          className="flex-1 flex items-center justify-center gap-1.5 py-2 rounded-xl text-xs font-semibold cursor-pointer"
          style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
        >
          <ExternalLink className="w-3.5 h-3.5" />
          Mở T-Photo
        </button>
        <button
          type="button"
          onClick={() => api.quitApp()}
          className="px-3.5 py-2 rounded-xl text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          style={{ background: "rgba(239, 68, 68, 0.16)", color: "#F87171" }}
          title="Thoát hoàn toàn T-Photo"
        >
          <Power className="w-3.5 h-3.5" />
          Thoát
        </button>
      </div>
    </div>
  );
};
