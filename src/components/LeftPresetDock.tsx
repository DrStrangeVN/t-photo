// language: TypeScript, file: src/components/LeftPresetDock.tsx, target: React 19
import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Camera,
  ChevronDown,
  ChevronRight,
  Clock,
  FolderDown,
  Heart,
  LayoutGrid,
  List,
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
import { WebGLPhotoEngine } from "../engine/webglPipeline";

export interface HistoryEntry {
  id: string;
  label: string;
  params: DevelopParams;
  timestamp: string;
}

interface Props {
  presets: PhotoPreset[];
  previewImageUrl?: string | null;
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

const QUICK_FILTERS = [
  { id: "all", label: "Tất cả" },
  { id: "crisp", label: "Nét Căng" },
  { id: "portrait", label: "Chân dung" },
  { id: "film", label: "Film" },
  { id: "cinema", label: "Cinema" },
  { id: "vn", label: "Việt Nam" },
  { id: "bw", label: "B&W" },
  { id: "adobe", label: "Adobe Mac" },
] as const;

type QuickFilterId = (typeof QUICK_FILTERS)[number]["id"];

function hslToHex(h: number, s: number, l: number): string {
  const hue = ((h % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0;
  let g = 0;
  let b = 0;
  if (hue < 60) [r, g, b] = [c, x, 0];
  else if (hue < 120) [r, g, b] = [x, c, 0];
  else if (hue < 180) [r, g, b] = [0, c, x];
  else if (hue < 240) [r, g, b] = [0, x, c];
  else if (hue < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const toHex = (v: number) =>
    Math.round(Math.max(0, Math.min(1, v + m)) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

/** Synthesize a crisp 4-stop visual color-grade swatch directly from a preset's real DevelopParams! */
function computePresetSwatch(p: DevelopParams): [string, string, string, string] {
  const clamp01 = (v: number) => Math.max(0, Math.min(1, v));
  const refs: Array<[number, number, number]> = [
    [0.18, 0.22, 0.28], // shadow tone
    [0.72, 0.56, 0.46], // warm skin/midtone
    [0.34, 0.56, 0.52], // foliage/sky
    [0.90, 0.86, 0.78], // highlight tone
  ];
  const temp = p.temperature / 100;
  const tint = p.tint / 100;
  const expGain = Math.pow(2, Math.max(-1.2, Math.min(1.2, p.exposure * 0.65)));
  const con = 1 + (p.contrast / 100) * 0.45;
  const sat = Math.max(0, 1 + (p.saturation / 100) * 0.8 + (p.vibrance / 100) * 0.35);
  const fadeLift = (p.effects.fade / 100) * 0.14;

  const evalWheel = (hue: number, s: number): [number, number, number] => {
    if (s <= 1) return [0, 0, 0];
    const hex = hslToHex(hue, 1, 0.5);
    const r = parseInt(hex.slice(1, 3), 16) / 255 - 0.5;
    const g = parseInt(hex.slice(3, 5), 16) / 255 - 0.5;
    const b = parseInt(hex.slice(5, 7), 16) / 255 - 0.5;
    const k = (s / 100) * 0.42;
    return [r * k, g * k, b * k];
  };
  const shT = evalWheel(p.color_grading.shadows.hue, p.color_grading.shadows.saturation);
  const hiT = evalWheel(p.color_grading.highlights.hue, p.color_grading.highlights.saturation);

  const out = refs.map(([r0, g0, b0], idx) => {
    let r = r0 * (1 + temp * 0.26 + tint * 0.08) * expGain;
    let g = g0 * (1 - tint * 0.14) * expGain;
    let b = b0 * (1 - temp * 0.26 + tint * 0.08) * expGain;
    r = (r - 0.5) * con + 0.5;
    g = (g - 0.5) * con + 0.5;
    b = (b - 0.5) * con + 0.5;
    if (idx === 0) {
      r += shT[0];
      g += shT[1];
      b += shT[2];
    } else if (idx === 3) {
      r += hiT[0];
      g += hiT[1];
      b += hiT[2];
    }
    const l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if (p.black_and_white) {
      r = l;
      g = l;
      b = l;
    } else {
      r = l + (r - l) * sat;
      g = l + (g - l) * sat;
      b = l + (b - l) * sat;
    }
    r = clamp01(fadeLift + r * (1 - fadeLift * 0.75));
    g = clamp01(fadeLift + g * (1 - fadeLift * 0.75));
    b = clamp01(fadeLift + b * (1 - fadeLift * 0.75));
    const h = (v: number) => Math.round(v * 255).toString(16).padStart(2, "0");
    return `#${h(r)}${h(g)}${h(b)}`;
  });
  return [out[0], out[1], out[2], out[3]];
}

export const LeftPresetDock: React.FC<Props> = ({
  presets,
  previewImageUrl = null,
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
  const [lutSearch, setLutSearch] = useState("");
  const [onlyFav, setOnlyFav] = useState(false);
  const [viewMode, setViewMode] = useState<"list" | "cards">("list");
  const [quickFilter, setQuickFilter] = useState<QuickFilterId>("all");
  const [collapsedCats, setCollapsedCats] = useState<Record<string, boolean>>({});
  const [showNewPresetForm, setShowNewPresetForm] = useState(false);
  const [newPresetName, setNewPresetName] = useState("");
  const [newSnapName, setNewSnapName] = useState("");
  const [cardThumbs, setCardThumbs] = useState<Record<string, string>>({});
  const thumbImgRef = useRef<HTMLImageElement | null>(null);
  const thumbSourceUrlRef = useRef<string | null>(null);

  const swatchMap = useMemo(() => {
    const m = new Map<string, [string, string, string, string]>();
    for (const p of presets) {
      m.set(p.id, computePresetSwatch(p.params));
    }
    return m;
  }, [presets]);

  const groupedPresets = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = presets.filter((p) => {
      if (onlyFav && !p.favorite) return false;
      if (quickFilter !== "all") {
        const hay = `${p.category} ${p.name} ${p.tags.join(" ")} ${p.source}`.toLowerCase();
        if (quickFilter === "crisp" && !/(crisp|sharp|hd|clarity|nét|pop)/.test(hay)) return false;
        if (quickFilter === "portrait" && !/(portrait|skin|wedding|beauty|fashion|chân dung)/.test(hay)) return false;
        if (quickFilter === "film" && !/(film|kodak|fuji|portra|medium format|analog|vintage|leica)/.test(hay)) return false;
        if (quickFilter === "cinema" && !/(cinema|teal|night|cyber|neon|halation|wong)/.test(hay)) return false;
        if (quickFilter === "vn" && !/(vietnam|việt nam|dalat|đà lạt|saigon|sài gòn|hanoi|hà nội|hoian|hội an|phuquoc|mù cang)/.test(hay)) return false;
        if (quickFilter === "bw" && !p.params.black_and_white && !/(b&w|mono|black)/.test(hay)) return false;
        if (quickFilter === "adobe" && p.source !== "adobe-local" && p.source !== "xmp") return false;
      }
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
  }, [presets, search, onlyFav, quickFilter]);

  // Lazily render real WebGL2 live mini-previews of active photo for Visual Preset Cards
  useEffect(() => {
    if (viewMode !== "cards" || tab !== "presets" || !previewImageUrl) return;
    let cancelled = false;

    const sourceChanged = thumbSourceUrlRef.current !== previewImageUrl;
    const renderVisibleCards = (img: HTMLImageElement) => {
      if (cancelled) return;
      const visiblePresets: PhotoPreset[] = [];
      for (const [cat, items] of groupedPresets) {
        if (collapsedCats[cat]) continue;
        for (const it of items) {
          if (visiblePresets.length < 48) visiblePresets.push(it);
        }
      }
      const pending = visiblePresets.filter((p) => sourceChanged || !cardThumbs[p.id]);
      if (pending.length === 0) return;

      const offCanvas = document.createElement("canvas");
      offCanvas.width = 144;
      offCanvas.height = 96;
      let engine: WebGLPhotoEngine | null = null;
      try {
        engine = new WebGLPhotoEngine(offCanvas);
        engine.setImage(img);
      } catch {
        engine?.dispose();
        return;
      }

      let idx = 0;
      const batch: Record<string, string> = {};
      const step = () => {
        if (cancelled || !engine) {
          engine?.dispose();
          return;
        }
        const limit = Math.min(pending.length, idx + 4);
        for (; idx < limit; idx++) {
          const p = pending[idx];
          engine.setLut3D(null);
          engine.render(p.params, "off", 0.5, false, false);
          try {
            batch[p.id] = offCanvas.toDataURL("image/jpeg", 0.72);
          } catch {
            // ignore
          }
        }
        if (Object.keys(batch).length > 0) {
          const snapshot = { ...batch };
          setCardThumbs((prev) => ({ ...prev, ...snapshot }));
        }
        if (idx < pending.length) {
          window.requestAnimationFrame(step);
        } else {
          engine.dispose();
        }
      };
      window.requestAnimationFrame(step);
    };

    if (sourceChanged || !thumbImgRef.current) {
      thumbImgRef.current = null;
      thumbSourceUrlRef.current = previewImageUrl;
      setCardThumbs({});
      const img = new Image();
      img.onload = () => {
        if (cancelled) return;
        // Downscale once to 160px offscreen for ultra-fast batch WebGL2 upload
        const tmp = document.createElement("canvas");
        const aspect = (img.naturalWidth || 3) / Math.max(1, img.naturalHeight || 2);
        tmp.width = 160;
        tmp.height = Math.max(64, Math.round(160 / aspect));
        const ctx = tmp.getContext("2d");
        ctx?.drawImage(img, 0, 0, tmp.width, tmp.height);
        const small = new Image();
        small.onload = () => {
          if (cancelled) return;
          thumbImgRef.current = small;
          renderVisibleCards(small);
        };
        small.src = tmp.toDataURL("image/jpeg", 0.85);
      };
      img.crossOrigin = "anonymous";
      img.src = previewImageUrl;
    } else if (thumbImgRef.current) {
      renderVisibleCards(thumbImgRef.current);
    }

    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [viewMode, tab, previewImageUrl, groupedPresets, collapsedCats]);

  const filteredLuts = useMemo(() => {
    const q = lutSearch.trim().toLowerCase();
    const match = (s: string) => !q || s.toLowerCase().includes(q);
    return {
      builtin: builtinLuts.filter((l) => match(`${l.name} ${l.category} ${l.description}`)),
      photoshop: localLuts.filter((l) => l.source === "local-photoshop" && match(l.name)),
      on1: localLuts.filter((l) => l.source === "local-on1" && match(l.name)),
      other: localLuts.filter(
        (l) => l.source !== "local-photoshop" && l.source !== "local-on1" && match(l.name),
      ),
    };
  }, [builtinLuts, localLuts, lutSearch]);

  return (
    <aside
      className="w-[280px] shrink-0 h-full flex flex-col border-r glass-sidebar overflow-hidden"
      style={{ borderColor: "var(--hairline)" }}
    >
      {/* Sub-Tabs */}
      <div className="p-2 border-b grid grid-cols-4 gap-1" style={{ borderColor: "var(--hairline)" }}>
        {(
          [
            ["presets", `Presets`],
            ["luts", `LUTs`],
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

      {/* TAB 1: PRESETS (152 Built-in + Auto-Imported Adobe Lightroom .xmp) */}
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
                onClick={() => setViewMode((m) => (m === "list" ? "cards" : "list"))}
                className="p-1.5 rounded-lg cursor-pointer"
                style={{
                  background: viewMode === "cards" ? "var(--accent-soft)" : "var(--control-bg)",
                  color: viewMode === "cards" ? "var(--accent-text)" : "var(--ink-2)",
                }}
                title={viewMode === "cards" ? "Chuyển sang danh sách gọn" : "Xem trước Visual Preset Cards trực tiếp trên ảnh"}
              >
                {viewMode === "cards" ? <List className="w-3.5 h-3.5" /> : <LayoutGrid className="w-3.5 h-3.5" />}
              </button>
              <button
                type="button"
                onClick={() => setOnlyFav((f) => !f)}
                className="p-1.5 rounded-lg cursor-pointer"
                style={{
                  background: onlyFav ? "var(--accent-soft)" : "var(--control-bg)",
                  color: onlyFav ? "var(--accent-text)" : "var(--ink-2)",
                }}
                title="Chỉ hiện Yêu thích"
              >
                <Heart className="w-3.5 h-3.5" fill={onlyFav ? "currentColor" : "none"} />
              </button>
            </div>

            {/* Category Quick-Filter Pills (clean multi-row wrap — zero right-edge clipping!) */}
            <div className="flex flex-wrap items-center gap-1">
              {QUICK_FILTERS.map((qf) => {
                const active = quickFilter === qf.id;
                return (
                  <button
                    key={qf.id}
                    type="button"
                    onClick={() => setQuickFilter(qf.id)}
                    className="px-2 py-0.5 rounded-full text-[10px] font-medium whitespace-nowrap cursor-pointer transition-colors"
                    style={{
                      background: active ? "var(--accent-soft)" : "var(--well-bg)",
                      color: active ? "var(--accent-text)" : "var(--ink-2)",
                    }}
                  >
                    {qf.label}
                  </button>
                );
              })}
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
                title="Quét lại toàn bộ Preset Lightroom / Photoshop / ON1 trên Mac"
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

          {/* Preset List with LIVE HOVER PREVIEW + 4-Stop Visual Color Strip Swatches */}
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

                  {!isCollapsed && viewMode === "cards" && (
                    <div className="grid grid-cols-2 gap-1.5 px-1 pt-1 pb-1.5">
                      {items.map((preset) => {
                        const isActive = activePresetId === preset.id;
                        const swatch = swatchMap.get(preset.id);
                        const thumbUrl = cardThumbs[preset.id];
                        return (
                          <div
                            key={preset.id}
                            onMouseEnter={() => onHoverPreset(preset)}
                            onMouseLeave={() => onHoverPreset(null)}
                            onClick={() => onSelectPreset(preset)}
                            title={preset.description}
                            className="group rounded-lg overflow-hidden cursor-pointer border transition-transform hover:scale-[1.02]"
                            style={{
                              borderColor: isActive ? "var(--accent)" : "var(--hairline)",
                              background: isActive ? "var(--accent-soft)" : "var(--well-bg)",
                            }}
                          >
                            <div className="relative aspect-[3/2] overflow-hidden" style={{ background: "#0C0E13" }}>
                              {thumbUrl ? (
                                <img src={thumbUrl} alt={preset.name} className="w-full h-full object-cover" />
                              ) : swatch ? (
                                <div className="w-full h-full flex">
                                  {swatch.map((hex, i) => (
                                    <span key={i} className="flex-1 h-full" style={{ background: hex }} />
                                  ))}
                                </div>
                              ) : null}
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onToggleFavorite(preset.id);
                                }}
                                className="absolute top-1 right-1 p-0.5 rounded bg-black/50 cursor-pointer"
                                style={{ color: preset.favorite ? "var(--accent)" : "#FFFFFF" }}
                              >
                                <Heart className="w-2.5 h-2.5" fill={preset.favorite ? "currentColor" : "none"} />
                              </button>
                            </div>
                            <div
                              className="px-1.5 py-1 text-[10px] font-medium truncate"
                              style={{ color: isActive ? "var(--accent-text)" : "var(--ink-1)" }}
                            >
                              {preset.name}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}

                  {!isCollapsed && viewMode === "list" && (
                    <div className="pl-1.5 space-y-0.5 mt-0.5">
                      {items.map((preset) => {
                        const isActive = activePresetId === preset.id;
                        const swatch = swatchMap.get(preset.id);
                        return (
                          <div
                            key={preset.id}
                            onMouseEnter={() => onHoverPreset(preset)}
                            onMouseLeave={() => onHoverPreset(null)}
                            onClick={() => onSelectPreset(preset)}
                            title={preset.description}
                            className="group flex items-center justify-between gap-2 px-2 py-1.5 rounded-lg text-xs cursor-pointer transition-colors"
                            style={{
                              background: isActive ? "var(--accent-soft)" : "transparent",
                              color: isActive ? "var(--accent-text)" : "var(--ink-1)",
                            }}
                          >
                            <div className="flex items-center gap-2 min-w-0">
                              {swatch && (
                                <span
                                  className="shrink-0 w-5 h-2.5 rounded-sm overflow-hidden flex border"
                                  style={{ borderColor: "var(--hairline-strong)" }}
                                >
                                  {swatch.map((hex, i) => (
                                    <span key={i} className="flex-1 h-full" style={{ background: hex }} />
                                  ))}
                                </span>
                              )}
                              <span className="truncate">{preset.name}</span>
                            </div>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                onToggleFavorite(preset.id);
                              }}
                              className="opacity-55 group-hover:opacity-100 cursor-pointer shrink-0"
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

      {/* TAB 2: 3D LUT LIBRARY (Built-in + Photoshop .cube/.3dl/.look + ON1 .cube) */}
      {tab === "luts" && (
        <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
          <div className="p-2.5 border-b space-y-2" style={{ borderColor: "var(--hairline)" }}>
            <div
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg"
              style={{ background: "var(--control-bg)" }}
            >
              <Search className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--ink-3)" }} />
              <input
                type="text"
                value={lutSearch}
                onChange={(e) => setLutSearch(e.target.value)}
                placeholder={`Tìm trong ${builtinLuts.length + localLuts.length} 3D LUTs...`}
                className="w-full bg-transparent text-xs outline-none"
                style={{ color: "var(--ink-1)" }}
              />
            </div>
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
          </div>

          <div className="flex-1 overflow-y-auto p-2.5 space-y-2">
            {filteredLuts.builtin.length > 0 && (
              <>
                <div className="text-[10px] font-semibold uppercase tracking-wide" style={{ color: "var(--ink-3)" }}>
                  T-Photo Studio LUTs ({filteredLuts.builtin.length})
                </div>
                {filteredLuts.builtin.map((lut) => (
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
              </>
            )}

            {filteredLuts.photoshop.length > 0 && (
              <>
                <div className="text-[10px] font-semibold uppercase tracking-wide pt-2" style={{ color: "var(--ink-3)" }}>
                  Adobe Photoshop LUTs · .cube / .3dl / .look ({filteredLuts.photoshop.length})
                </div>
                {filteredLuts.photoshop.map((lut) => (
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

            {filteredLuts.on1.length > 0 && (
              <>
                <div className="text-[10px] font-semibold uppercase tracking-wide pt-2" style={{ color: "var(--ink-3)" }}>
                  ON1 Pro Cinema LUTs ({filteredLuts.on1.length})
                </div>
                {filteredLuts.on1.map((lut) => (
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

            {filteredLuts.other.length > 0 && (
              <>
                <div className="text-[10px] font-semibold uppercase tracking-wide pt-2" style={{ color: "var(--ink-3)" }}>
                  Local User LUTs ({filteredLuts.other.length})
                </div>
                {filteredLuts.other.map((lut) => (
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
              <span className="text-[10px] font-mono-num shrink-0 ml-2" style={{ color: "var(--ink-3)" }}>
                {entry.timestamp}
              </span>
            </button>
          ))}
        </div>
      )}
    </aside>
  );
};
