// language: TypeScript, file: src/components/LeftPresetDock.tsx, target: React 19
import React, { useMemo, useState } from "react";
import {
  Camera,
  ChevronDown,
  ChevronRight,
  Clock,
  FolderDown,
  Heart,
  Plus,
  ScanSearch,
  Search,
  Sparkles,
} from "lucide-react";
import type {
  BuiltinLutInfo,
  DevelopParams,
  LocalLutFile,
  PhotoPreset,
  PhotoSnapshot,
} from "../types/photo";

export interface HistoryEntry {
  id: string;
  label: string;
  params: DevelopParams;
  timestamp: string;
}

interface Props {
  presets: PhotoPreset[];
  activePresetId: string | null;
  presetAmount: number;
  onPresetAmountChange: (v: number) => void;
  onHoverPreset: (preset: PhotoPreset | null) => void;
  onSelectPreset: (preset: PhotoPreset) => void;
  onToggleFavorite: (presetId: string) => void;
  onImportXmp: () => void;
  onScanLocalAdobe: () => void;
  scanningAdobe: boolean;
  onSaveUserPreset: (name: string, category: string) => void;
  builtinLuts: BuiltinLutInfo[];
  localLuts: LocalLutFile[];
  activeLutId: string | null;
  onSelectLut: (lutId: string | null) => void;
  snapshots: PhotoSnapshot[];
  onCreateSnapshot: (name: string) => void;
  onRestoreSnapshot: (snap: PhotoSnapshot) => void;
  history: HistoryEntry[];
  historyIndex: number;
  onJumpHistory: (idx: number) => void;
}

type DockTab = "presets" | "luts" | "snapshots" | "history";

export const LeftPresetDock: React.FC<Props> = ({
  presets,
  activePresetId,
  presetAmount,
  onPresetAmountChange,
  onHoverPreset,
  onSelectPreset,
  onToggleFavorite,
  onImportXmp,
  onScanLocalAdobe,
  scanningAdobe,
  onSaveUserPreset,
  builtinLuts,
  localLuts,
  activeLutId,
  onSelectLut,
  snapshots,
  onCreateSnapshot,
  onRestoreSnapshot,
  history,
  historyIndex,
  onJumpHistory,
}) => {
  const [tab, setTab] = useState<DockTab>("presets");
  const [search, setSearch] = useState("");
  const [onlyFav, setOnlyFav] = useState(false);
  const [collapsedCats, setCollapsedCats] = useState<Record<string, boolean>>({});
  const [showNewPresetForm, setShowNewPresetForm] = useState(false);
  const [newPresetName, setNewPresetName] = useState("");
  const [newSnapName, setNewSnapName] = useState("");

  const groupedPresets = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = presets.filter((p) => {
      if (onlyFav && !p.favorite) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.category.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.tags.some((t) => t.toLowerCase().includes(q))
      );
    });

    const map = new Map<string, PhotoPreset[]>();
    for (const p of filtered) {
      const list = map.get(p.category) ?? [];
      list.push(p);
      map.set(p.category, list);
    }
    return Array.from(map.entries());
  }, [presets, search, onlyFav]);

  return (
    <aside
      className="w-[274px] shrink-0 h-full flex flex-col border-r glass-sidebar overflow-hidden"
      style={{ borderColor: "var(--hairline)" }}
    >
      {/* Sub-Tabs */}
      <div className="p-2 border-b grid grid-cols-4 gap-1" style={{ borderColor: "var(--hairline)" }}>
        {(
          [
            ["presets", "Presets"],
            ["luts", "LUTs"],
            ["snapshots", "Snaps"],
            ["history", "History"],
          ] as const
        ).map(([k, lbl]) => (
          <button
            key={k}
            type="button"
            onClick={() => setTab(k)}
            className="py-1 rounded-lg text-[11px] font-medium cursor-pointer transition-colors"
            style={{
              background: tab === k ? "var(--accent-soft)" : "transparent",
              color: tab === k ? "var(--accent-text)" : "var(--ink-2)",
            }}
          >
            {lbl}
          </button>
        ))}
      </div>

      {/* TAB 1: PRESETS (96+ Built-in + Lightroom .xmp + Adobe Local Scan) */}
      {tab === "presets" && (
        <>
          <div className="p-2.5 border-b space-y-2" style={{ borderColor: "var(--hairline)" }}>
            <div className="flex items-center gap-1.5">
              <div
                className="flex-1 flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg"
                style={{ background: "var(--control-bg)" }}
              >
                <Search className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--ink-3)" }} />
                <input
                  type="text"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder={`Tìm trong ${presets.length} presets...`}
                  className="w-full bg-transparent text-xs outline-none"
                  style={{ color: "var(--ink-1)" }}
                />
              </div>
              <button
                type="button"
                onClick={() => setOnlyFav((f) => !f)}
                className="p-1.5 rounded-lg cursor-pointer"
                style={{
                  background: onlyFav ? "var(--accent-soft)" : "var(--control-bg)",
                  color: onlyFav ? "var(--accent-text)" : "var(--ink-3)",
                }}
                title="Chỉ hiện Yêu thích"
              >
                <Heart className="w-3.5 h-3.5" fill={onlyFav ? "currentColor" : "none"} />
              </button>
            </div>

            {/* Lightroom Adaptive Preset Amount Slider (0–200%) */}
            <div className="space-y-1">
              <div className="flex justify-between text-[10px]">
                <span style={{ color: "var(--ink-2)" }}>Cường độ Preset (Amount)</span>
                <span className="font-mono-num" style={{ color: "var(--accent-text)" }}>
                  {Math.round(presetAmount)}%
                </span>
              </div>
              <input
                type="range"
                className="lr-slider"
                min={0}
                max={200}
                step={2}
                value={presetAmount}
                onDoubleClick={() => onPresetAmountChange(100)}
                onChange={(e) => onPresetAmountChange(Number(e.target.value))}
              />
            </div>

            {/* Preset Import / Save / Auto-Scan Adobe Mac */}
            <div className="grid grid-cols-3 gap-1">
              <button
                type="button"
                onClick={() => setShowNewPresetForm((s) => !s)}
                className="flex items-center justify-center gap-1 py-1 rounded-md text-[10px] cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                title="Lưu thông số hiện tại thành Preset"
              >
                <Plus className="w-3 h-3" /> Lưu
              </button>
              <button
                type="button"
                onClick={onImportXmp}
                className="flex items-center justify-center gap-1 py-1 rounded-md text-[10px] cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                title="Nhập file .xmp / .lrtemplate"
              >
                <FolderDown className="w-3 h-3" /> .XMP
              </button>
              <button
                type="button"
                onClick={onScanLocalAdobe}
                disabled={scanningAdobe}
                className="flex items-center justify-center gap-1 py-1 rounded-md text-[10px] cursor-pointer"
                style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                title="Quét & nhập toàn bộ Preset Lightroom / Photoshop có sẵn trên Mac"
              >
                <ScanSearch className="w-3 h-3" /> {scanningAdobe ? "Quét..." : "Adobe"}
              </button>
            </div>

            {showNewPresetForm && (
              <div className="flex items-center gap-1 pt-1">
                <input
                  type="text"
                  value={newPresetName}
                  onChange={(e) => setNewPresetName(e.target.value)}
                  placeholder="Tên preset của bạn..."
                  className="flex-1 px-2 py-1 rounded text-xs outline-none"
                  style={{ background: "var(--well-bg)", color: "var(--ink-1)" }}
                />
                <button
                  type="button"
                  onClick={() => {
                    if (!newPresetName.trim()) return;
                    onSaveUserPreset(newPresetName.trim(), "00. My Custom Presets");
                    setNewPresetName("");
                    setShowNewPresetForm(false);
                  }}
                  className="px-2.5 py-1 rounded text-[11px] font-medium cursor-pointer"
                  style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                >
                  Lưu
                </button>
              </div>
            )}
          </div>

          {/* Preset List with LIVE HOVER PREVIEW */}
          <div className="flex-1 overflow-y-auto p-1.5 space-y-1">
            {groupedPresets.map(([cat, items]) => {
              const isCollapsed = collapsedCats[cat] ?? false;
              return (
                <div key={cat}>
                  <button
                    type="button"
                    onClick={() => setCollapsedCats((c) => ({ ...c, [cat]: !isCollapsed }))}
                    className="w-full flex items-center justify-between px-2 py-1.5 rounded-md text-[11px] font-semibold cursor-pointer"
                    style={{ color: "var(--ink-2)" }}
                  >
                    <span className="flex items-center gap-1 truncate">
                      {isCollapsed ? (
                        <ChevronRight className="w-3.5 h-3.5 shrink-0" />
                      ) : (
                        <ChevronDown className="w-3.5 h-3.5 shrink-0" />
                      )}
                      <span className="truncate">{cat}</span>
                    </span>
                    <span className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>
                      {items.length}
                    </span>
                  </button>

                  {!isCollapsed && (
                    <div className="pl-2 space-y-0.5 mt-0.5">
                      {items.map((preset) => {
                        const isActive = activePresetId === preset.id;
                        return (
                          <div
                            key={preset.id}
                            onMouseEnter={() => onHoverPreset(preset)}
                            onMouseLeave={() => onHoverPreset(null)}
                            onClick={() => onSelectPreset(preset)}
                            title={preset.description}
                            className="group flex items-center justify-between px-2.5 py-1.5 rounded-lg text-xs cursor-pointer transition-colors"
                            style={{
                              background: isActive ? "var(--accent-soft)" : "transparent",
                              color: isActive ? "var(--accent-text)" : "var(--ink-1)",
                            }}
                          >
                            <span className="truncate pr-1.5">{preset.name}</span>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                onToggleFavorite(preset.id);
                              }}
                              className="opacity-50 group-hover:opacity-100 cursor-pointer shrink-0"
                              style={{ color: preset.favorite ? "var(--accent)" : "var(--ink-3)" }}
                            >
                              <Heart className="w-3 h-3" fill={preset.favorite ? "currentColor" : "none"} />
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}
            {groupedPresets.length === 0 && (
              <p className="text-center text-xs py-8" style={{ color: "var(--ink-3)" }}>
                Không tìm thấy preset phù hợp.
              </p>
            )}
          </div>
        </>
      )}

      {/* TAB 2: 3D LUT LIBRARY */}
      {tab === "luts" && (
        <div className="flex-1 overflow-y-auto p-2.5 space-y-2">
          <button
            type="button"
            onClick={() => onSelectLut(null)}
            className="w-full px-2.5 py-1.5 rounded-lg text-xs text-left cursor-pointer"
            style={{
              background: !activeLutId ? "var(--accent-soft)" : "var(--well-bg)",
              color: !activeLutId ? "var(--accent-text)" : "var(--ink-2)",
            }}
          >
            Original (Tắt 3D LUT)
          </button>

          <div className="text-[10px] font-semibold uppercase tracking-wide pt-1" style={{ color: "var(--ink-3)" }}>
            T-Photo Cinema &amp; Studio LUTs (12)
          </div>
          {builtinLuts.map((lut) => (
            <button
              key={lut.id}
              type="button"
              onClick={() => onSelectLut(lut.id)}
              className="w-full p-2 rounded-xl text-left cursor-pointer transition-colors"
              style={{
                background: activeLutId === lut.id ? "var(--accent-soft)" : "var(--well-bg)",
                color: activeLutId === lut.id ? "var(--accent-text)" : "var(--ink-1)",
              }}
            >
              <div className="flex items-center justify-between text-xs font-medium">
                <span>{lut.name}</span>
                <Sparkles className="w-3 h-3 opacity-70" />
              </div>
              <p className="text-[10px] mt-0.5 leading-snug" style={{ color: "var(--ink-3)" }}>
                {lut.description}
              </p>
            </button>
          ))}

          {localLuts.length > 0 && (
            <>
              <div className="text-[10px] font-semibold uppercase tracking-wide pt-2" style={{ color: "var(--ink-3)" }}>
                Photoshop / Local Mac LUTs ({localLuts.length})
              </div>
              {localLuts.map((lut) => (
                <button
                  key={lut.id}
                  type="button"
                  onClick={() => onSelectLut(lut.path)}
                  className="w-full px-2.5 py-1.5 rounded-lg text-xs text-left truncate cursor-pointer"
                  style={{
                    background: activeLutId === lut.path ? "var(--accent-soft)" : "var(--well-bg)",
                    color: activeLutId === lut.path ? "var(--accent-text)" : "var(--ink-1)",
                  }}
                >
                  {lut.name}
                </button>
              ))}
            </>
          )}
        </div>
      )}

      {/* TAB 3: SNAPSHOTS */}
      {tab === "snapshots" && (
        <div className="flex-1 overflow-y-auto p-2.5 space-y-2">
          <div className="flex gap-1.5">
            <input
              type="text"
              value={newSnapName}
              onChange={(e) => setNewSnapName(e.target.value)}
              placeholder="Tên bản lưu (vd: Tone Ấm v2)"
              className="flex-1 px-2.5 py-1.5 rounded-lg text-xs outline-none"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            />
            <button
              type="button"
              onClick={() => {
                const n = newSnapName.trim() || `Snapshot ${snapshots.length + 1}`;
                onCreateSnapshot(n);
                setNewSnapName("");
              }}
              className="px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
              style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
            >
              <Camera className="w-3.5 h-3.5" />
            </button>
          </div>
          {snapshots.map((snap) => (
            <button
              key={snap.id}
              type="button"
              onClick={() => onRestoreSnapshot(snap)}
              className="w-full p-2.5 rounded-xl text-left cursor-pointer"
              style={{ background: "var(--well-bg)" }}
            >
              <div className="text-xs font-medium" style={{ color: "var(--ink-1)" }}>
                {snap.name}
              </div>
              <div className="text-[10px] font-mono-num mt-0.5" style={{ color: "var(--ink-3)" }}>
                {new Date(snap.created_at).toLocaleTimeString("vi-VN")}
              </div>
            </button>
          ))}
          {snapshots.length === 0 && (
            <p className="text-xs text-center py-6" style={{ color: "var(--ink-3)" }}>
              Chưa có Snapshot nào cho ảnh này.
            </p>
          )}
        </div>
      )}

      {/* TAB 4: EDIT HISTORY */}
      {tab === "history" && (
        <div className="flex-1 overflow-y-auto p-2 space-y-1">
          {history.map((entry, idx) => (
            <button
              key={entry.id}
              type="button"
              onClick={() => onJumpHistory(idx)}
              className="w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-xs cursor-pointer"
              style={{
                background: idx === historyIndex ? "var(--accent-soft)" : "transparent",
                color: idx === historyIndex ? "var(--accent-text)" : idx > historyIndex ? "var(--ink-3)" : "var(--ink-1)",
              }}
            >
              <span className="flex items-center gap-1.5 truncate">
                <Clock className="w-3 h-3 shrink-0 opacity-70" />
                <span className="truncate">{entry.label}</span>
              </span>
              <span className="text-[9px] font-mono-num opacity-70">{entry.timestamp}</span>
            </button>
          ))}
        </div>
      )}
    </aside>
  );
};
