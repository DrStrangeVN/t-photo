// language: TypeScript, file: src/components/RightInspector.tsx, target: React 19
import React, { useState } from "react";
import {
  Aperture,
  ArrowDown,
  ArrowUp,
  Brush,
  ChevronDown,
  ChevronRight,
  ClipboardCopy,
  ClipboardPaste,
  Eraser,
  Eye,
  EyeOff,
  Film,
  FlipHorizontal2,
  FlipVertical2,
  Layers,
  Plus,
  RotateCcw,
  RotateCw,
  ScanFace,
  Sparkles,
  Trash2,
  Wand2,
  Zap,
} from "lucide-react";
import {
  type BuiltinLutInfo,
  type DevelopParams,
  type EffectBlendMode,
  type EffectLayer,
  type ExifMetadata,
  type FaceStudioAnalysis,
  type HslChannels,
  type LocalLutFile,
  type LocalMask,
  type MaskCombineOp,
  type PointColorSwatch,
  type ScopeFrame,
  type StudioLang,
  defaultFilmLabParams,
  defaultOpticalLensBlur,
  defaultPortraitParams,
} from "../types/photo";
import type { LiveHistogram } from "../engine/webglPipeline";
import { ProScopesPanel } from "./ProScopesPanel";
import { ToneCurveEditor } from "./ToneCurveEditor";
import { ColorWheelsEditor } from "./ColorWheelsEditor";
import { tr } from "../i18n";

interface Props {
  params: DevelopParams;
  exif?: ExifMetadata;
  histogram: LiveHistogram;
  scopeFrame?: ScopeFrame | null;
  lang?: StudioLang;
  showClipping: boolean;
  onToggleClipping: () => void;
  onChange: (next: DevelopParams, label?: string) => void;
  onAutoEnhance: () => void;
  onInstantCrisp: () => void;
  onResetAll: () => void;
  onCopySettings: () => void;
  onPasteSettings: () => void;
  hasClipboard: boolean;
  builtinLuts: BuiltinLutInfo[];
  localLuts: LocalLutFile[];
  onPickLutFile: () => void;
  onExportCubeLut: () => void;
  onExportXmp: () => void;
  selectedMaskId: string | null;
  onSelectMaskId: (id: string | null) => void;
  activePhotoId: string | null;
  showMaskOverlay: boolean;
  onToggleMaskOverlay: () => void;
  maskBrushMode: boolean;
  onToggleMaskBrushMode: () => void;
  objectRemoveMode: boolean;
  onToggleObjectRemoveMode: () => void;
  aiMaskBusy: boolean;
  faceAnalysis: FaceStudioAnalysis | null;
  onAiGenerateMask: (
    kind: "subject" | "person" | "background" | "face_skin" | "face_eyes" | "face_lips" | "face_teeth",
  ) => Promise<void>;
  onAiAutoStraighten: () => Promise<void>;
  onAiDetectPortrait: () => Promise<void>;
  onAiSyncPortraitBatch: () => Promise<void>;
  onAiLensBlurAutoDepth: () => Promise<void>;
}

const SliderRow: React.FC<{
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue?: number;
  unit?: string;
  trackClass?: string;
  dotColor?: string;
  onChange: (v: number) => void;
}> = ({
  label,
  value,
  min,
  max,
  step = 1,
  defaultValue = 0,
  unit = "",
  trackClass = "",
  dotColor,
  onChange,
}) => {
  const formatted =
    step < 1 ? (value > 0 ? `+${value.toFixed(2)}` : value.toFixed(2)) : value > 0 ? `+${Math.round(value)}` : `${Math.round(value)}`;
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-[11px]">
        <span
          className="flex items-center gap-1.5 cursor-pointer"
          style={{ color: "var(--ink-2)" }}
          onDoubleClick={() => onChange(defaultValue)}
          title="Nháy đúp để reset"
        >
          {dotColor && <span className="w-2 h-2 rounded-full" style={{ background: dotColor }} />}
          {label}
        </span>
        <span className="font-mono-num text-[10px]" style={{ color: Math.abs(value - defaultValue) > 0.01 ? "var(--ink-1)" : "var(--ink-3)" }}>
          {formatted}
          {unit}
        </span>
      </div>
      <input
        type="range"
        aria-label={label}
        aria-valuetext={formatted + unit}
        className={`lr-slider ${trackClass}`}
        min={min}
        max={max}
        step={step}
        value={value}
        onDoubleClick={() => onChange(defaultValue)}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </div>
  );
};

const Section: React.FC<{
  title: string;
  badge?: string;
  open: boolean;
  onToggle: () => void;
  children: React.ReactNode;
}> = ({ title, badge, open, onToggle, children }) => (
  <div className="border-b" style={{ borderColor: "var(--hairline)" }}>
    <button
      type="button"
      onClick={onToggle}
      className="w-full flex items-center justify-between px-3 py-2 text-[11px] font-semibold tracking-wide uppercase cursor-pointer transition-colors"
      style={{ color: open ? "var(--ink-1)" : "var(--ink-2)" }}
    >
      <span className="flex items-center gap-1.5">
        {open ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
        {title}
      </span>
      {badge && (
        <span
          className="px-1.5 py-0.5 rounded text-[9px] font-mono-num"
          style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
        >
          {badge}
        </span>
      )}
    </button>
    {open && <div className="px-3 pb-3 space-y-2.5">{children}</div>}
  </div>
);

const HSL_SPECS: Array<{ key: keyof HslChannels; label: string; color: string }> = [
  { key: "red", label: "Red", color: "#EF4444" },
  { key: "orange", label: "Orange", color: "#F97316" },
  { key: "yellow", label: "Yellow", color: "#EAB308" },
  { key: "green", label: "Green", color: "#22C55E" },
  { key: "aqua", label: "Aqua", color: "#06B6D4" },
  { key: "blue", label: "Blue", color: "#3B82F6" },
  { key: "purple", label: "Purple", color: "#A855F7" },
  { key: "magenta", label: "Magenta", color: "#EC4899" },
];

export const RightInspector: React.FC<Props> = ({
  params,
  exif,
  histogram,
  scopeFrame = null,
  lang = "vi",
  showClipping,
  onToggleClipping,
  onChange,
  onAutoEnhance,
  onInstantCrisp,
  onResetAll,
  onCopySettings,
  onPasteSettings,
  hasClipboard,
  builtinLuts,
  localLuts,
  onPickLutFile,
  onExportCubeLut,
  onExportXmp,
  selectedMaskId,
  onSelectMaskId,
  activePhotoId,
  showMaskOverlay,
  onToggleMaskOverlay,
  maskBrushMode,
  onToggleMaskBrushMode,
  objectRemoveMode,
  onToggleObjectRemoveMode,
  aiMaskBusy,
  faceAnalysis,
  onAiGenerateMask,
  onAiAutoStraighten,
  onAiDetectPortrait,
  onAiSyncPortraitBatch,
  onAiLensBlurAutoDepth,
}) => {
  const [openSections, setOpenSections] = useState<Record<string, boolean>>({
    basic: true,
    curve: false,
    hsl: false,
    pointColor: false,
    grading: false,
    detail: true,
    portrait: false,
    lensBlur: false,
    filmLab: false,
    effectStack: false,
    effects: false,
    calibration: false,
    masks: false,
    lut: false,
    crop: false,
  });
  const [soloMode, setSoloMode] = useState(false);
  const [hslTab, setHslTab] = useState<"hue" | "saturation" | "luminance">("hue");
  const [portraitBusy, setPortraitBusy] = useState(false);
  const [straightenBusy, setStraightenBusy] = useState(false);
  const [lensBlurBusy, setLensBlurBusy] = useState(false);

  const toggle = (k: string) =>
    setOpenSections((s) => {
      const nextVal = !s[k];
      if (soloMode && nextVal) {
        const collapsed: Record<string, boolean> = {};
        for (const key of Object.keys(s)) collapsed[key] = false;
        collapsed[k] = true;
        return collapsed;
      }
      return { ...s, [k]: nextVal };
    });
  const portrait = params.portrait ?? defaultPortraitParams();
  const lensBlur = params.lens_blur ?? defaultOpticalLensBlur();
  const filmLab = params.film_lab ?? defaultFilmLabParams();
  const effectStack = params.effect_stack ?? [];

  const updateFilmLab = (patch: Partial<typeof filmLab>, label?: string) => {
    onChange({ ...params, film_lab: { ...filmLab, ...patch } }, label);
  };

  const addEffectLayer = (kind: EffectLayer["kind"], name: string, blend_mode: EffectBlendMode = "normal") => {
    const layer: EffectLayer = {
      id: `fx-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 5)}`,
      name,
      kind,
      enabled: true,
      opacity: 75,
      intensity: 80,
      blend_mode,
    };
    onChange({ ...params, effect_stack: [...effectStack, layer] }, `Thêm Layer ${name}`);
    setOpenSections((s) => ({ ...s, effectStack: true }));
  };

  const updateEffectLayer = (idx: number, patch: Partial<EffectLayer>) => {
    const next = effectStack.map((l, i) => (i === idx ? { ...l, ...patch } : l));
    onChange({ ...params, effect_stack: next });
  };

  const moveEffectLayer = (idx: number, dir: -1 | 1) => {
    const target = idx + dir;
    if (target < 0 || target >= effectStack.length) return;
    const next = [...effectStack];
    const tmp = next[idx];
    next[idx] = next[target];
    next[target] = tmp;
    onChange({ ...params, effect_stack: next }, "Đổi thứ tự Effect Stack");
  };

  const removeEffectLayer = (idx: number) => {
    onChange(
      { ...params, effect_stack: effectStack.filter((_, i) => i !== idx) },
      "Xoá Effect Layer",
    );
  };

  const updatePortrait = (patch: Partial<typeof portrait>, label?: string) => {
    onChange({ ...params, portrait: { ...portrait, ...patch } }, label);
  };

  const updateLensBlur = (patch: Partial<typeof lensBlur>, label?: string) => {
    onChange({ ...params, lens_blur: { ...lensBlur, ...patch } }, label);
  };

  const addMask = (kind: "linear" | "radial" | "sky" | "subject" | "luma" | "color" | "brush") => {
    const id = `mask-${Date.now().toString(36)}`;
    let mask: LocalMask = {
      id,
      name: "Mask",
      enabled: true,
      inverted: false,
      opacity: 100,
      combine_op: "add",
      shape: { type: "radial_gradient", center_x: 0.5, center_y: 0.5, radius_x: 0.35, radius_y: 0.35, feather: 65 },
      exposure: 0.35,
      contrast: 10,
      highlights: 0,
      shadows: 15,
      temp: 0,
      tint: 0,
      saturation: 0,
      clarity: 10,
      dehaze: 0,
      sharpness: 0,
    };
    if (kind === "brush") {
      mask.name = "Brush Mask";
      mask.shape = { type: "brush_strokes", strokes: [] };
      mask.exposure = 0.25;
      mask.clarity = 12;
    } else if (kind === "linear") {
      mask.name = "Linear Gradient";
      mask.shape = { type: "linear_gradient", start_x: 0.5, start_y: 0.0, end_x: 0.5, end_y: 0.52 };
      mask.exposure = -0.45;
      mask.dehaze = 20;
    } else if (kind === "radial") {
      mask.name = "Radial Gradient";
    } else if (kind === "subject") {
      mask.name = "AI Subject Pop";
      mask.shape = { type: "subject_radial", center_x: 0.5, center_y: 0.46, radius: 0.36, feather: 55 };
      mask.exposure = 0.25;
      mask.clarity = 18;
      mask.sharpness = 24;
    } else if (kind === "sky") {
      mask.name = "AI Sky Mask";
      mask.shape = { type: "sky_auto", horizon_y: 0.56, feather: 40 };
      mask.exposure = -0.5;
      mask.dehaze = 28;
      mask.saturation = 18;
    } else if (kind === "luma") {
      mask.name = "Highlights Range";
      mask.shape = { type: "luminance_range", min_luma: 0.62, max_luma: 1.0, smoothness: 0.16 };
      mask.exposure = -0.35;
      mask.temp = 12;
    } else if (kind === "color") {
      mask.name = "Skin / Warm Color";
      mask.shape = { type: "color_range", target_hue: 25, hue_range: 35, min_sat: 0.12 };
      mask.exposure = 0.2;
      mask.saturation = -8;
    }
    const nextMasks = [...params.masks, mask];
    onChange({ ...params, masks: nextMasks }, `Thêm ${mask.name}`);
    onSelectMaskId(id);
    setOpenSections((s) => ({ ...s, masks: true }));
    if (kind === "brush" && !maskBrushMode) {
      onToggleMaskBrushMode();
    }
  };

  const activeMask = params.masks.find((m) => m.id === selectedMaskId) ?? null;

  const updateMask = (updated: LocalMask) => {
    onChange({
      ...params,
      masks: params.masks.map((m) => (m.id === updated.id ? updated : m)),
    });
  };

  return (
    <aside
      className="w-[304px] shrink-0 h-full flex flex-col border-l glass-panel overflow-hidden"
      style={{ borderColor: "var(--hairline)" }}
    >
      <ProScopesPanel
        histogram={histogram}
        scopeFrame={scopeFrame}
        exif={exif}
        params={params}
        onChangeParams={(next) => onChange(next)}
        showClipping={showClipping}
        onToggleClipping={onToggleClipping}
        lang={lang}
      />

      {/* 1-Click Pro Studio Bar */}
      <div className="px-3 py-2 border-b space-y-1.5" style={{ borderColor: "var(--hairline)" }}>
        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={onAutoEnhance}
            className="flex items-center justify-center gap-1.5 py-1.5 rounded-lg text-[11px] font-semibold cursor-pointer transition-opacity hover:opacity-90"
            style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
          >
            <Sparkles className="w-3.5 h-3.5" />
            AI Auto đẹp
          </button>
          <button
            type="button"
            onClick={onInstantCrisp}
            className="flex items-center justify-center gap-1.5 py-1.5 rounded-lg text-[11px] font-semibold cursor-pointer transition-opacity hover:opacity-90"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          >
            <Zap className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
            Nét căng 1 chạm
          </button>
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={onCopySettings}
            className="flex-1 flex items-center justify-center gap-1 py-1 rounded-md text-[10px] cursor-pointer"
            style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
            title="Copy thông số Develop (⌘⇧C)"
          >
            <ClipboardCopy className="w-3 h-3" /> Copy
          </button>
          <button
            type="button"
            onClick={onPasteSettings}
            disabled={!hasClipboard}
            className="flex-1 flex items-center justify-center gap-1 py-1 rounded-md text-[10px] cursor-pointer disabled:opacity-40"
            style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
            title="Dán thông số Develop (⌘⇧V)"
          >
            <ClipboardPaste className="w-3 h-3" /> Paste
          </button>
          <button
            type="button"
            onClick={onResetAll}
            className="flex-1 flex items-center justify-center gap-1 py-1 rounded-md text-[10px] cursor-pointer"
            style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
            title="Reset toàn bộ về ảnh gốc"
          >
            <RotateCcw className="w-3 h-3" /> Reset
          </button>
          <button
            type="button"
            onClick={() => setSoloMode((v) => !v)}
            className="px-2 py-1 rounded-md text-[10px] font-medium cursor-pointer"
            style={{
              background: soloMode ? "var(--accent-soft)" : "var(--well-bg)",
              color: soloMode ? "var(--accent-text)" : "var(--ink-2)",
            }}
            title={tr(lang, "inspector.soloTitle")}
          >
            {tr(lang, "inspector.soloMode")}
          </button>
        </div>
      </div>

      {/* Scrollable Lightroom Inspector Panels */}
      <div className="flex-1 overflow-y-auto">
        {/* 1. BASIC */}
        <Section title="Basic · Cơ bản" open={openSections.basic} onToggle={() => toggle("basic")}>
          <div className="flex items-center justify-between gap-1 mb-1">
            <span className="text-[10px] uppercase tracking-wider" style={{ color: "var(--ink-3)" }}>
              Treatment
            </span>
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => onChange({ ...params, black_and_white: false }, "Chế độ Màu")}
                className="px-2 py-0.5 rounded text-[10px] cursor-pointer"
                style={{
                  background: !params.black_and_white ? "var(--accent-soft)" : "var(--control-bg)",
                  color: !params.black_and_white ? "var(--accent-text)" : "var(--ink-2)",
                }}
              >
                Color
              </button>
              <button
                type="button"
                onClick={() => onChange({ ...params, black_and_white: true }, "Chế độ B&W")}
                className="px-2 py-0.5 rounded text-[10px] cursor-pointer"
                style={{
                  background: params.black_and_white ? "var(--accent-soft)" : "var(--control-bg)",
                  color: params.black_and_white ? "var(--accent-text)" : "var(--ink-2)",
                }}
              >
                B&amp;W
              </button>
            </div>
          </div>

          <div className="flex items-center justify-between gap-1 mb-1">
            <span className="text-[10px]" style={{ color: "var(--ink-3)" }}>
              Color Science (Linear CAT16 + AgX)
            </span>
            <button
              type="button"
              onClick={() =>
                onChange(
                  { ...params, linear_color_science: !params.linear_color_science },
                  params.linear_color_science ? "Tắt Linear CAT16 + AgX" : "Bật Linear CAT16 + AgX",
                )
              }
              className="px-2 py-0.5 rounded text-[10px] font-medium cursor-pointer"
              style={{
                background: params.linear_color_science ? "var(--accent-soft)" : "var(--control-bg)",
                color: params.linear_color_science ? "var(--accent-text)" : "var(--ink-2)",
              }}
              title="Cân bằng trắng chuẩn LMS CAT16 trong không gian tuyến tính & bảo vệ highlight kiểu AgX filmic"
            >
              {params.linear_color_science ? "Linear CAT16" : "Classic sRGB"}
            </button>
          </div>

          <SliderRow
            label="Temp (Nhiệt độ màu)"
            value={params.temperature}
            min={-100}
            max={100}
            trackClass="temp-track"
            onChange={(temperature) => onChange({ ...params, temperature })}
          />
          <SliderRow
            label="Tint (Sắc xanh / hồng)"
            value={params.tint}
            min={-100}
            max={100}
            trackClass="tint-track"
            onChange={(tint) => onChange({ ...params, tint })}
          />

          <div className="h-px my-1.5" style={{ background: "var(--hairline)" }} />

          <SliderRow
            label="Exposure (Phơi sáng)"
            value={params.exposure}
            min={-4}
            max={4}
            step={0.05}
            unit=" EV"
            onChange={(exposure) => onChange({ ...params, exposure })}
          />
          <SliderRow
            label="Contrast (Tương phản)"
            value={params.contrast}
            min={-100}
            max={100}
            onChange={(contrast) => onChange({ ...params, contrast })}
          />
          <SliderRow
            label="Highlights (Vùng sáng)"
            value={params.highlights}
            min={-100}
            max={100}
            onChange={(highlights) => onChange({ ...params, highlights })}
          />
          <SliderRow
            label="Shadows (Vùng tối)"
            value={params.shadows}
            min={-100}
            max={100}
            onChange={(shadows) => onChange({ ...params, shadows })}
          />
          <SliderRow
            label="Whites (Điểm trắng)"
            value={params.whites}
            min={-100}
            max={100}
            onChange={(whites) => onChange({ ...params, whites })}
          />
          <SliderRow
            label="Blacks (Điểm đen)"
            value={params.blacks}
            min={-100}
            max={100}
            onChange={(blacks) => onChange({ ...params, blacks })}
          />

          <div className="h-px my-1.5" style={{ background: "var(--hairline)" }} />

          <SliderRow
            label="Texture (Kết cấu chi tiết)"
            value={params.texture}
            min={-100}
            max={100}
            onChange={(texture) => onChange({ ...params, texture })}
          />
          <SliderRow
            label="Clarity (Độ nổi khối)"
            value={params.clarity}
            min={-100}
            max={100}
            onChange={(clarity) => onChange({ ...params, clarity })}
          />
          <SliderRow
            label="Dehaze (Khử sương mù)"
            value={params.dehaze}
            min={-100}
            max={100}
            onChange={(dehaze) => onChange({ ...params, dehaze })}
          />
          <SliderRow
            label="Vibrance (Màu thông minh)"
            value={params.vibrance}
            min={-100}
            max={100}
            onChange={(vibrance) => onChange({ ...params, vibrance })}
          />
          <SliderRow
            label="Saturation (Bão hoà)"
            value={params.saturation}
            min={-100}
            max={100}
            onChange={(saturation) => onChange({ ...params, saturation })}
          />
        </Section>

        {/* 2. TONE CURVE */}
        <Section title="Tone Curve · Đường cong" open={openSections.curve} onToggle={() => toggle("curve")}>
          <ToneCurveEditor
            curve={params.tone_curve}
            onChange={(tone_curve) => onChange({ ...params, tone_curve })}
          />
        </Section>

        {/* 3. HSL / COLOR MIXER */}
        <Section title="HSL / Color Mixer · 8 Kênh" open={openSections.hsl} onToggle={() => toggle("hsl")}>
          <div className="grid grid-cols-3 gap-1 mb-2">
            {(["hue", "saturation", "luminance"] as const).map((tab) => (
              <button
                key={tab}
                type="button"
                onClick={() => setHslTab(tab)}
                className="py-1 rounded text-[10px] font-medium capitalize cursor-pointer"
                style={{
                  background: hslTab === tab ? "var(--accent-soft)" : "var(--control-bg)",
                  color: hslTab === tab ? "var(--accent-text)" : "var(--ink-2)",
                }}
              >
                {tab}
              </button>
            ))}
          </div>
          <div className="space-y-2">
            {HSL_SPECS.map((ch) => (
              <SliderRow
                key={ch.key}
                label={ch.label}
                dotColor={ch.color}
                value={params.hsl[hslTab][ch.key]}
                min={-100}
                max={100}
                onChange={(val) =>
                  onChange({
                    ...params,
                    hsl: {
                      ...params.hsl,
                      [hslTab]: { ...params.hsl[hslTab], [ch.key]: val },
                    },
                  })
                }
              />
            ))}
          </div>
        </Section>

        {/* 3B. POINT COLOR (3D HSL TARGETED SWATCHES) */}
        <Section
          title="Point Color · Chọn màu đích"
          badge={(params.point_colors?.length ?? 0) > 0 ? `${params.point_colors?.length}` : undefined}
          open={openSections.pointColor}
          onToggle={() => toggle("pointColor")}
        >
          <div className="flex flex-wrap gap-1">
            {(
              [
                ["Da (Skin)", 24, 0.42, 0.58],
                ["Trời (Sky)", 212, 0.65, 0.55],
                ["Lá (Foliage)", 118, 0.55, 0.44],
                ["Đỏ (Crimson)", 356, 0.72, 0.48],
              ] as const
            ).map(([lbl, h, s, l]) => (
              <button
                key={lbl}
                type="button"
                onClick={() => {
                  const list = params.point_colors ?? [];
                  if (list.length >= 8) return;
                  const nextSwatch: PointColorSwatch = {
                    id: `pc-${Date.now().toString(36)}`,
                    enabled: true,
                    src_hue: h,
                    src_sat: s,
                    src_lum: l,
                    hue_shift: 0,
                    sat_shift: 0,
                    lum_shift: 0,
                    range: 50,
                    hue_range: 50,
                    sat_range: 50,
                    lum_range: 50,
                  };
                  onChange({ ...params, point_colors: [...list, nextSwatch] }, `Thêm Point Color ${lbl}`);
                }}
                className="flex items-center gap-1 px-2 py-1 rounded-md text-[10px] cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              >
                <span
                  className="w-2 h-2 rounded-full"
                  style={{ background: `hsl(${h} ${Math.round(s * 100)}% ${Math.round(l * 100)}%)` }}
                />
                + {lbl}
              </button>
            ))}
          </div>
          {(params.point_colors ?? []).length > 0 && (
            <div className="space-y-2 pt-1">
              {(params.point_colors ?? []).map((sw, idx) => {
                const updateSwatch = (patch: Partial<PointColorSwatch>) => {
                  const next = (params.point_colors ?? []).map((item, i) =>
                    i === idx ? { ...item, ...patch } : item,
                  );
                  onChange({ ...params, point_colors: next });
                };
                return (
                  <div key={idx} className="p-2 rounded-xl space-y-1.5" style={{ background: "var(--well-bg)" }}>
                    <div className="flex items-center justify-between text-[10px]">
                      <span className="flex items-center gap-1.5 font-semibold" style={{ color: "var(--ink-1)" }}>
                        <span
                          className="w-3 h-3 rounded-full border"
                          style={{
                            background: `hsl(${sw.src_hue} ${Math.round(sw.src_sat * 100)}% ${Math.round(sw.src_lum * 100)}%)`,
                            borderColor: "var(--hairline-strong)",
                          }}
                        />
                        Swatch #{idx + 1} · {Math.round(sw.src_hue)}°
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          onChange(
                            { ...params, point_colors: (params.point_colors ?? []).filter((_, i) => i !== idx) },
                            "Xoá Point Color",
                          )
                        }
                        className="p-0.5 text-red-400 cursor-pointer"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                    <SliderRow
                      label="Target Hue"
                      value={sw.src_hue}
                      min={0}
                      max={360}
                      defaultValue={24}
                      unit="°"
                      onChange={(src_hue) => updateSwatch({ src_hue })}
                    />
                    <SliderRow
                      label="Hue Shift"
                      value={sw.hue_shift}
                      min={-100}
                      max={100}
                      onChange={(hue_shift) => updateSwatch({ hue_shift })}
                    />
                    <SliderRow
                      label="Sat Shift"
                      value={sw.sat_shift}
                      min={-100}
                      max={100}
                      onChange={(sat_shift) => updateSwatch({ sat_shift })}
                    />
                    <SliderRow
                      label="Lum Shift"
                      value={sw.lum_shift}
                      min={-100}
                      max={100}
                      onChange={(lum_shift) => updateSwatch({ lum_shift })}
                    />
                    <SliderRow
                      label="Range (Độ rộng)"
                      value={sw.range}
                      min={5}
                      max={100}
                      defaultValue={50}
                      onChange={(range) => updateSwatch({ range })}
                    />
                  </div>
                );
              })}
            </div>
          )}
        </Section>

        {/* 4. COLOR GRADING (3-WAY WHEELS) */}
        <Section title="Color Grading · 3-Way Wheels" open={openSections.grading} onToggle={() => toggle("grading")}>
          <ColorWheelsEditor
            grading={params.color_grading}
            onChange={(color_grading) => onChange({ ...params, color_grading })}
          />
        </Section>

        {/* 5. DETAIL */}
        <Section title="Detail · Nét & Khử nhiễu" open={openSections.detail} onToggle={() => toggle("detail")}>
          <SliderRow
            label="Sharpening (Độ sắc nét)"
            value={params.detail.sharpen_amount}
            min={0}
            max={150}
            onChange={(sharpen_amount) =>
              onChange({ ...params, detail: { ...params.detail, sharpen_amount } })
            }
          />
          <SliderRow
            label="Sharpen Radius (Bán kính nét)"
            value={params.detail.sharpen_radius}
            min={0.5}
            max={3.0}
            step={0.1}
            defaultValue={1.0}
            unit="px"
            onChange={(sharpen_radius) =>
              onChange({ ...params, detail: { ...params.detail, sharpen_radius } })
            }
          />
          <SliderRow
            label="Sharpen Detail (Vi chi tiết)"
            value={params.detail.sharpen_detail}
            min={0}
            max={100}
            defaultValue={25}
            onChange={(sharpen_detail) =>
              onChange({ ...params, detail: { ...params.detail, sharpen_detail } })
            }
          />
          <SliderRow
            label="Sharpen Masking (Bảo vệ nền)"
            value={params.detail.sharpen_masking}
            min={0}
            max={100}
            onChange={(sharpen_masking) =>
              onChange({ ...params, detail: { ...params.detail, sharpen_masking } })
            }
          />
          <SliderRow
            label="Luminance Denoise (Khử nhiễu)"
            value={params.detail.noise_luminance}
            min={0}
            max={100}
            onChange={(noise_luminance) =>
              onChange({ ...params, detail: { ...params.detail, noise_luminance } })
            }
          />
          <SliderRow
            label="Color Denoise (Nhiễu màu)"
            value={params.detail.noise_color}
            min={0}
            max={100}
            onChange={(noise_color) =>
              onChange({ ...params, detail: { ...params.detail, noise_color } })
            }
          />
          <SliderRow
            label="Portrait Skin Smooth (Mịn da)"
            value={params.detail.skin_smooth}
            min={0}
            max={100}
            onChange={(skin_smooth) =>
              onChange({ ...params, detail: { ...params.detail, skin_smooth } })
            }
          />
          <SliderRow
            label="Smart Deband (Khử dải màu trời)"
            value={params.detail.deband ?? 0}
            min={0}
            max={100}
            onChange={(deband) =>
              onChange({ ...params, detail: { ...params.detail, deband } })
            }
          />
          <button
            type="button"
            disabled={!activePhotoId}
            onClick={onToggleObjectRemoveMode}
            className="w-full py-1.5 rounded-lg text-[11px] font-medium flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-40"
            style={{
              background: objectRemoveMode ? "var(--accent)" : "var(--control-bg)",
              color: objectRemoveMode ? "#FFFFFF" : "var(--ink-1)",
            }}
          >
            <Eraser className="w-3.5 h-3.5" />
            {objectRemoveMode ? "Đang bật Cọ Xoá Vật Thể (AI PatchMatch)" : "AI Object Removal Brush (Xoá vật thể)"}
          </button>
        </Section>

        {/* 5B. AI PORTRAIT STUDIO (0đ/ẢNH · 2-BAND FREQUENCY SEPARATION) */}
        <Section
          title="AI Portrait Studio · 0đ/ảnh"
          badge={
            portrait.skin_smooth_low > 0 ||
            portrait.blemish_remove > 0 ||
            portrait.eye_enhance > 0 ||
            portrait.teeth_whiten > 0
              ? "ON"
              : portrait.face_boxes.length > 0
                ? `${portrait.face_boxes.length} Face`
                : undefined
          }
          open={openSections.portrait}
          onToggle={() => toggle("portrait")}
        >
          <div className="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              disabled={!activePhotoId || portraitBusy}
              onClick={async () => {
                setPortraitBusy(true);
                try {
                  await onAiDetectPortrait();
                } finally {
                  setPortraitBusy(false);
                }
              }}
              className="py-1.5 px-2 rounded-lg text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer disabled:opacity-40"
              style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
            >
              <ScanFace className="w-3.5 h-3.5" />
              {portraitBusy ? "Đang quét ANE..." : "Detect Face (ANE)"}
            </button>
            <button
              type="button"
              disabled={!activePhotoId || portraitBusy}
              onClick={async () => {
                setPortraitBusy(true);
                try {
                  await onAiSyncPortraitBatch();
                } finally {
                  setPortraitBusy(false);
                }
              }}
              className="py-1.5 px-2 rounded-lg text-[10px] font-medium flex items-center justify-center gap-1 cursor-pointer disabled:opacity-40"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              title="Đồng bộ công thức Retouch chân dung hàng loạt (tự nhận diện mặt từng ảnh bằng ANE)"
            >
              <Sparkles className="w-3 h-3" /> Batch Sync
            </button>
          </div>
          {faceAnalysis && (
            <div
              className="px-2 py-1.5 rounded-lg text-[10px] flex items-center justify-between gap-1 font-mono-num"
              style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
            >
              <span>
                {faceAnalysis.faces.length} mặt · Nét mắt {Math.round(faceAnalysis.eye_sharpness_score)}/100
              </span>
              {faceAnalysis.blink_detected && (
                <span className="px-1.5 py-0.5 rounded text-[9px]" style={{ background: "rgba(239,68,68,0.2)", color: "#FCA5A5" }}>
                  Nhắm mắt
                </span>
              )}
            </div>
          )}
          <SliderRow
            label="Skin Smooth (Tần số thấp)"
            value={portrait.skin_smooth_low}
            min={0}
            max={100}
            onChange={(skin_smooth_low) => updatePortrait({ skin_smooth_low })}
          />
          <SliderRow
            label="Pore Texture Keep (Giữ lỗ chân lông)"
            value={portrait.skin_texture_keep}
            min={0}
            max={100}
            defaultValue={70}
            onChange={(skin_texture_keep) => updatePortrait({ skin_texture_keep })}
          />
          <SliderRow
            label="Blemish Remove (Xoá mụn)"
            value={portrait.blemish_remove}
            min={0}
            max={100}
            onChange={(blemish_remove) => updatePortrait({ blemish_remove })}
          />
          <SliderRow
            label="Dark Circles (Quầng thâm mắt)"
            value={portrait.dark_circle_remove}
            min={0}
            max={100}
            onChange={(dark_circle_remove) => updatePortrait({ dark_circle_remove })}
          />
          <SliderRow
            label="Skin Tone Even (Đều màu da)"
            value={portrait.skin_tone_even}
            min={0}
            max={100}
            onChange={(skin_tone_even) => updatePortrait({ skin_tone_even })}
          />
          <SliderRow
            label="Shine Remove (Khử bóng dầu)"
            value={portrait.shine_remove}
            min={0}
            max={100}
            onChange={(shine_remove) => updatePortrait({ shine_remove })}
          />
          <SliderRow
            label="Teeth Whiten (Làm trắng răng)"
            value={portrait.teeth_whiten}
            min={0}
            max={100}
            onChange={(teeth_whiten) => updatePortrait({ teeth_whiten })}
          />
          <SliderRow
            label="Eye Enhance (Sáng & nét mắt)"
            value={portrait.eye_enhance}
            min={0}
            max={100}
            onChange={(eye_enhance) => updatePortrait({ eye_enhance })}
          />
        </Section>

        {/* 5C. OPTICAL AI LENS BLUR (BOKEH) */}
        <Section
          title="Optical Lens Blur · Bokeh"
          badge={lensBlur.enabled ? `${Math.round(lensBlur.blur_amount)}%` : undefined}
          open={openSections.lensBlur}
          onToggle={() => toggle("lensBlur")}
        >
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => updateLensBlur({ enabled: !lensBlur.enabled }, lensBlur.enabled ? "Tắt Lens Blur" : "Bật Lens Blur")}
              className="px-2.5 py-1.5 rounded-lg text-[10px] font-semibold cursor-pointer"
              style={{
                background: lensBlur.enabled ? "var(--accent)" : "var(--control-bg)",
                color: lensBlur.enabled ? "#FFFFFF" : "var(--ink-2)",
              }}
            >
              {lensBlur.enabled ? "ON" : "OFF"}
            </button>
            <button
              type="button"
              disabled={!activePhotoId || lensBlurBusy}
              onClick={async () => {
                setLensBlurBusy(true);
                try {
                  await onAiLensBlurAutoDepth();
                } finally {
                  setLensBlurBusy(false);
                }
              }}
              className="flex-1 py-1.5 px-2 rounded-lg text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer disabled:opacity-40"
              style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
            >
              <Aperture className="w-3.5 h-3.5" />
              {lensBlurBusy ? "Đang tách sâu..." : "Auto Subject Depth (ANE)"}
            </button>
          </div>
          {lensBlur.depth_mask_w > 0 && (
            <div className="text-[10px] font-mono-num px-2 py-1 rounded-md" style={{ background: "var(--well-bg)", color: "var(--ok)" }}>
              Subject Depth Map: {lensBlur.depth_mask_w}×{lensBlur.depth_mask_h} ANE
            </div>
          )}
          <SliderRow
            label="Blur Amount (Độ xoá phông)"
            value={lensBlur.blur_amount}
            min={0}
            max={100}
            onChange={(blur_amount) => updateLensBlur({ blur_amount, enabled: blur_amount > 0 ? true : lensBlur.enabled })}
          />
          <SliderRow
            label="Focal Distance (Mặt phẳng nét)"
            value={Math.round(lensBlur.focal_distance * 100)}
            min={0}
            max={100}
            defaultValue={85}
            unit="%"
            onChange={(v) => updateLensBlur({ focal_distance: Number((v / 100).toFixed(2)) })}
          />
          <div className="flex items-center justify-between text-[11px]">
            <span style={{ color: "var(--ink-2)" }}>Aperture Blades (Lá khẩu)</span>
            <div className="flex items-center gap-1">
              {([5, 7, 9] as const).map((b) => (
                <button
                  key={b}
                  type="button"
                  onClick={() => updateLensBlur({ blade_count: b }, `Bokeh ${b} lá khẩu`)}
                  className="px-2 py-0.5 rounded text-[10px] font-mono-num cursor-pointer"
                  style={{
                    background: lensBlur.blade_count === b ? "var(--accent-soft)" : "var(--control-bg)",
                    color: lensBlur.blade_count === b ? "var(--accent-text)" : "var(--ink-2)",
                  }}
                >
                  {b}
                </button>
              ))}
            </div>
          </div>
          <SliderRow
            label="Cat's Eye Bokeh (Mắt mèo viền)"
            value={lensBlur.cats_eye}
            min={0}
            max={100}
            defaultValue={25}
            onChange={(cats_eye) => updateLensBlur({ cats_eye })}
          />
          <SliderRow
            label="Specular Bloom (Quầng bokeh)"
            value={lensBlur.specular_bloom}
            min={0}
            max={100}
            defaultValue={30}
            onChange={(specular_bloom) => updateLensBlur({ specular_bloom })}
          />
        </Section>

        {/* 6. EFFECTS & 35MM OPTICS */}
        <Section title="Effects & 35mm Optics" open={openSections.effects} onToggle={() => toggle("effects")}>
          <SliderRow
            label="Lens Distortion (Méo ống kính)"
            value={params.effects.lens_distortion ?? 0}
            min={-100}
            max={100}
            onChange={(lens_distortion) =>
              onChange({ ...params, effects: { ...params.effects, lens_distortion } })
            }
          />
          <SliderRow
            label="Optical Lens Vignette (Khử tối góc)"
            value={params.effects.lens_vignette ?? 0}
            min={-100}
            max={100}
            onChange={(lens_vignette) =>
              onChange({ ...params, effects: { ...params.effects, lens_vignette } })
            }
          />
          <SliderRow
            label="Chromatic Defringe (Khử viền tím)"
            value={params.effects.chromatic_fix}
            min={0}
            max={100}
            onChange={(chromatic_fix) =>
              onChange({ ...params, effects: { ...params.effects, chromatic_fix } })
            }
          />
          <SliderRow
            label="35mm Halation (Quầng phim đỏ)"
            value={params.effects.halation}
            min={0}
            max={100}
            onChange={(halation) => onChange({ ...params, effects: { ...params.effects, halation } })}
          />
          <SliderRow
            label="Orton Dream Glow (Hào quang)"
            value={params.effects.orton_glow}
            min={0}
            max={100}
            onChange={(orton_glow) => onChange({ ...params, effects: { ...params.effects, orton_glow } })}
          />
          <SliderRow
            label="Matte Film Fade"
            value={params.effects.fade}
            min={0}
            max={100}
            onChange={(fade) => onChange({ ...params, effects: { ...params.effects, fade } })}
          />
          <SliderRow
            label="Post-Crop Vignette"
            value={params.effects.vignette_amount}
            min={-100}
            max={100}
            onChange={(vignette_amount) =>
              onChange({ ...params, effects: { ...params.effects, vignette_amount } })
            }
          />
          <SliderRow
            label="Vignette Midpoint"
            value={params.effects.vignette_midpoint}
            min={5}
            max={100}
            defaultValue={50}
            onChange={(vignette_midpoint) =>
              onChange({ ...params, effects: { ...params.effects, vignette_midpoint } })
            }
          />
          <SliderRow
            label="Vignette Roundness (Vuông ↔ Tròn)"
            value={params.effects.vignette_roundness}
            min={-100}
            max={100}
            defaultValue={0}
            onChange={(vignette_roundness) =>
              onChange({ ...params, effects: { ...params.effects, vignette_roundness } })
            }
          />
          <SliderRow
            label="Vignette Feather"
            value={params.effects.vignette_feather}
            min={10}
            max={100}
            defaultValue={50}
            onChange={(vignette_feather) =>
              onChange({ ...params, effects: { ...params.effects, vignette_feather } })
            }
          />
          <SliderRow
            label="Film Grain Amount"
            value={params.effects.grain_amount}
            min={0}
            max={100}
            onChange={(grain_amount) =>
              onChange({ ...params, effects: { ...params.effects, grain_amount } })
            }
          />
          <SliderRow
            label="Grain Size"
            value={params.effects.grain_size}
            min={5}
            max={100}
            defaultValue={25}
            onChange={(grain_size) =>
              onChange({ ...params, effects: { ...params.effects, grain_size } })
            }
          />
          <SliderRow
            label="Grain Roughness (Độ thô hạt)"
            value={params.effects.grain_roughness}
            min={0}
            max={100}
            defaultValue={50}
            onChange={(grain_roughness) =>
              onChange({ ...params, effects: { ...params.effects, grain_roughness } })
            }
          />
        </Section>

        {/* 6b. TRUE LINEAR FILM LAB (CMY Printer Lights + Print Density + Shoulder + RGB Silver Grain) */}
        <Section
          title={tr(lang, "inspector.filmLab")}
          badge={filmLab.enabled ? "CMY" : undefined}
          open={openSections.filmLab}
          onToggle={() => toggle("filmLab")}
        >
          <div className="flex items-center justify-between gap-1.5">
            <button
              type="button"
              onClick={() => updateFilmLab({ enabled: !filmLab.enabled }, "Bật/tắt Linear Film Lab")}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-[10px] font-semibold cursor-pointer"
              style={{
                background: filmLab.enabled ? "var(--accent-soft)" : "var(--control-bg)",
                color: filmLab.enabled ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              <Film className="w-3 h-3" />
              {filmLab.enabled ? "Đang bật Film Lab" : "Bật Film Lab"}
            </button>
            <button
              type="button"
              onClick={() => onChange({ ...params, film_lab: defaultFilmLabParams() }, "Reset Film Lab")}
              className="px-2 py-1 rounded-md text-[10px] cursor-pointer"
              style={{ background: "var(--well-bg)", color: "var(--ink-3)" }}
            >
              Reset
            </button>
          </div>
          <div className="flex flex-wrap gap-1">
            {[
              {
                lbl: "Kodak 2383",
                cfg: { enabled: true, cmy_cyan: 14, cmy_magenta: -6, cmy_yellow: 20, print_density: 24, film_compression: 55, optical_bloom: 32, rgb_silver_grain: 24 },
              },
              {
                lbl: "Fuji 3513",
                cfg: { enabled: true, cmy_cyan: 18, cmy_magenta: 8, cmy_yellow: -6, print_density: 18, film_compression: 45, optical_bloom: 22, rgb_silver_grain: 20 },
              },
              {
                lbl: "Portra 400",
                cfg: { enabled: true, cmy_cyan: -8, cmy_magenta: -4, cmy_yellow: 16, print_density: -6, film_compression: 62, optical_bloom: 28, rgb_silver_grain: 28 },
              },
              {
                lbl: "CineStill 800T",
                cfg: { enabled: true, cmy_cyan: 26, cmy_magenta: -12, cmy_yellow: -18, print_density: 16, film_compression: 48, optical_bloom: 58, rgb_silver_grain: 34 },
              },
            ].map((stock) => (
              <button
                key={stock.lbl}
                type="button"
                onClick={() => updateFilmLab(stock.cfg, `Film Stock ${stock.lbl}`)}
                className="px-2 py-0.5 rounded text-[10px] cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              >
                {stock.lbl}
              </button>
            ))}
          </div>
          <SliderRow
            label="Cyan Printer Light (-R)"
            value={filmLab.cmy_cyan}
            min={-100}
            max={100}
            dotColor="#06B6D4"
            onChange={(cmy_cyan) => updateFilmLab({ enabled: true, cmy_cyan })}
          />
          <SliderRow
            label="Magenta Printer Light (-G)"
            value={filmLab.cmy_magenta}
            min={-100}
            max={100}
            dotColor="#EC4899"
            onChange={(cmy_magenta) => updateFilmLab({ enabled: true, cmy_magenta })}
          />
          <SliderRow
            label="Yellow Printer Light (-B)"
            value={filmLab.cmy_yellow}
            min={-100}
            max={100}
            dotColor="#EAB308"
            onChange={(cmy_yellow) => updateFilmLab({ enabled: true, cmy_yellow })}
          />
          <SliderRow
            label="Print Density & D-Max"
            value={filmLab.print_density}
            min={-100}
            max={100}
            onChange={(print_density) => updateFilmLab({ enabled: true, print_density })}
          />
          <SliderRow
            label="Film Highlight Roll-Off"
            value={filmLab.film_compression}
            min={0}
            max={100}
            onChange={(film_compression) => updateFilmLab({ enabled: true, film_compression })}
          />
          <SliderRow
            label="Optical Specular Bloom"
            value={filmLab.optical_bloom}
            min={0}
            max={100}
            onChange={(optical_bloom) => updateFilmLab({ enabled: true, optical_bloom })}
          />
          <SliderRow
            label="RGB Dye-Cloud Silver Grain"
            value={filmLab.rgb_silver_grain}
            min={0}
            max={100}
            onChange={(rgb_silver_grain) => updateFilmLab({ enabled: true, rgb_silver_grain })}
          />
        </Section>

        {/* 6c. MODULAR REORDERABLE EFFECT STACK */}
        <Section
          title={tr(lang, "inspector.effectStack")}
          badge={effectStack.length > 0 ? `${effectStack.length}` : undefined}
          open={openSections.effectStack}
          onToggle={() => toggle("effectStack")}
        >
          <div className="flex flex-wrap gap-1">
            {(
              [
                ["bleach_bypass", "Bleach Bypass", "overlay"],
                ["split_warmth", "Split Warmth", "soft_light"],
                ["matte_lift", "Matte Lift", "normal"],
                ["orton_dream", "Orton Dream", "screen"],
                ["film_halation", "Film Halation", "screen"],
                ["clarity_punch", "Clarity Punch", "soft_light"],
              ] as Array<[EffectLayer["kind"], string, EffectBlendMode]>
            ).map(([k, lbl, defBlend]) => (
              <button
                key={k}
                type="button"
                onClick={() => addEffectLayer(k, lbl, defBlend)}
                className="flex items-center gap-1 px-2 py-1 rounded-md text-[10px] cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              >
                <Plus className="w-2.5 h-2.5" /> {lbl}
              </button>
            ))}
          </div>

          {effectStack.length === 0 ? (
            <p className="text-[10px]" style={{ color: "var(--ink-3)" }}>
              Thêm nhiều tầng hiệu ứng theo thứ tự tuỳ chỉnh với 5 chế độ hòa trộn (Blend Mode) — khớp 100% giữa WebGL2 GPU và Rust CPU.
            </p>
          ) : (
            <div className="space-y-2 pt-1">
              {effectStack.map((layer, idx) => (
                <div
                  key={layer.id}
                  className="p-2 rounded-xl space-y-1.5 border"
                  style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
                >
                  <div className="flex items-center justify-between gap-1">
                    <span className="text-[11px] font-medium truncate" style={{ color: layer.enabled ? "var(--ink-1)" : "var(--ink-3)" }}>
                      {idx + 1}. {layer.name}
                    </span>
                    <div className="flex items-center gap-0.5 shrink-0">
                      <button
                        type="button"
                        disabled={idx === 0}
                        onClick={() => moveEffectLayer(idx, -1)}
                        className="p-0.5 cursor-pointer disabled:opacity-30"
                        title="Đẩy lên"
                      >
                        <ArrowUp className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        disabled={idx === effectStack.length - 1}
                        onClick={() => moveEffectLayer(idx, 1)}
                        className="p-0.5 cursor-pointer disabled:opacity-30"
                        title="Đẩy xuống"
                      >
                        <ArrowDown className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => updateEffectLayer(idx, { enabled: !layer.enabled })}
                        className="p-0.5 cursor-pointer"
                        title="Bật/tắt layer"
                      >
                        {layer.enabled ? <Eye className="w-3 h-3" /> : <EyeOff className="w-3 h-3 opacity-50" />}
                      </button>
                      <button
                        type="button"
                        onClick={() => removeEffectLayer(idx)}
                        className="p-0.5 cursor-pointer text-red-400"
                        title="Xoá layer"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  </div>
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="text-[10px]" style={{ color: "var(--ink-3)" }}>Blend</span>
                    <select
                      value={layer.blend_mode}
                      onChange={(e) => updateEffectLayer(idx, { blend_mode: e.target.value as EffectBlendMode })}
                      className="px-1.5 py-0.5 rounded text-[10px] outline-none cursor-pointer"
                      style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    >
                      <option value="normal">Normal</option>
                      <option value="multiply">Multiply</option>
                      <option value="screen">Screen</option>
                      <option value="overlay">Overlay</option>
                      <option value="soft_light">Soft Light</option>
                    </select>
                  </div>
                  <SliderRow
                    label="Opacity"
                    value={layer.opacity}
                    min={0}
                    max={100}
                    defaultValue={75}
                    unit="%"
                    onChange={(opacity) => updateEffectLayer(idx, { opacity })}
                  />
                  <SliderRow
                    label="Intensity"
                    value={layer.intensity}
                    min={0}
                    max={100}
                    defaultValue={80}
                    unit="%"
                    onChange={(intensity) => updateEffectLayer(idx, { intensity })}
                  />
                </div>
              ))}
            </div>
          )}
        </Section>

        {/* 7. LOCAL MASKS */}
        <Section
          title="Masking · AI Vision & Brush"
          badge={params.masks.length > 0 ? `${params.masks.length}` : undefined}
          open={openSections.masks}
          onToggle={() => toggle("masks")}
        >
          {/* Apple Vision ANE 1-Click Pixel-Accurate Masks */}
          <div className="space-y-1">
            <div className="flex items-center justify-between">
              <span className="text-[9px] uppercase tracking-wider font-semibold" style={{ color: "var(--ink-3)" }}>
                Apple Vision ANE (0ms GPU)
              </span>
              <button
                type="button"
                onClick={onToggleMaskOverlay}
                className="px-1.5 py-0.5 rounded text-[9px] font-mono-num cursor-pointer"
                style={{
                  background: showMaskOverlay ? "rgba(244,63,94,0.22)" : "var(--control-bg)",
                  color: showMaskOverlay ? "#FDA4AF" : "var(--ink-2)",
                }}
                title="Hiện/Ẩn lớp phủ đỏ Ruby Mask Overlay (Phím O)"
              >
                Overlay [O] {showMaskOverlay ? "ON" : "OFF"}
              </button>
            </div>
            <div className="flex flex-wrap gap-1">
              {(
                [
                  ["subject", "AI Subject"],
                  ["person", "AI Person"],
                  ["background", "AI BG"],
                  ["face_skin", "Face Skin"],
                  ["face_eyes", "Eyes"],
                  ["face_lips", "Lips"],
                  ["face_teeth", "Teeth"],
                ] as const
              ).map(([k, lbl]) => (
                <button
                  key={k}
                  type="button"
                  disabled={!activePhotoId || aiMaskBusy}
                  onClick={() => onAiGenerateMask(k)}
                  className="flex items-center gap-1 px-2 py-1 rounded-md text-[10px] font-medium cursor-pointer disabled:opacity-40"
                  style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                >
                  <Sparkles className="w-2.5 h-2.5" /> {lbl}
                </button>
              ))}
            </div>
          </div>

          <div className="flex flex-wrap gap-1 pt-0.5">
            {(
              [
                ["brush", "Brush"],
                ["sky", "AI Sky"],
                ["linear", "Linear"],
                ["radial", "Radial"],
                ["luma", "Luma"],
                ["color", "Color"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                onClick={() => addMask(k)}
                className="flex items-center gap-1 px-2 py-1 rounded-md text-[10px] cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              >
                <Plus className="w-3 h-3" /> {lbl}
              </button>
            ))}
          </div>

          {params.masks.length > 0 && (
            <div className="space-y-1.5 pt-1">
              {params.masks.map((m) => (
                <div
                  key={m.id}
                  onClick={() => onSelectMaskId(selectedMaskId === m.id ? null : m.id)}
                  className="flex items-center justify-between px-2 py-1.5 rounded-lg text-[11px] cursor-pointer"
                  style={{
                    background: activeMask?.id === m.id ? "var(--accent-soft)" : "var(--well-bg)",
                    color: activeMask?.id === m.id ? "var(--accent-text)" : "var(--ink-1)",
                  }}
                >
                  <span className="flex items-center gap-1.5 truncate">
                    <Layers className="w-3 h-3 shrink-0" />
                    {m.name}
                  </span>
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        updateMask({ ...m, enabled: !m.enabled });
                      }}
                      className="p-0.5 cursor-pointer"
                    >
                      {m.enabled ? <Eye className="w-3 h-3" /> : <EyeOff className="w-3 h-3 opacity-50" />}
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        if (selectedMaskId === m.id) onSelectMaskId(null);
                        onChange({ ...params, masks: params.masks.filter((x) => x.id !== m.id) }, "Xoá Mask");
                      }}
                      className="p-0.5 cursor-pointer text-red-400"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                </div>
              ))}

              {activeMask && (
                <div className="p-2 rounded-xl space-y-2" style={{ background: "var(--well-bg)" }}>
                  <div className="flex items-center justify-between gap-1">
                    <span className="text-[10px] font-semibold truncate" style={{ color: "var(--ink-2)" }}>
                      {activeMask.name}
                    </span>
                    <div className="flex items-center gap-1 shrink-0">
                      <select
                        value={activeMask.combine_op ?? "add"}
                        onChange={(e) =>
                          updateMask({ ...activeMask, combine_op: e.target.value as MaskCombineOp })
                        }
                        className="px-1.5 py-0.5 rounded text-[9px] font-mono-num outline-none cursor-pointer"
                        style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                        title="Phép kết hợp Mask (Add / Subtract / Intersect)"
                      >
                        <option value="add">Add</option>
                        <option value="subtract">Sub</option>
                        <option value="intersect">Int</option>
                      </select>
                      <button
                        type="button"
                        onClick={() => updateMask({ ...activeMask, inverted: !activeMask.inverted })}
                        className="px-2 py-0.5 rounded text-[10px] cursor-pointer"
                        style={{
                          background: activeMask.inverted ? "var(--accent-soft)" : "var(--control-bg)",
                          color: activeMask.inverted ? "var(--accent-text)" : "var(--ink-2)",
                        }}
                      >
                        {activeMask.inverted ? "Inv" : "Norm"}
                      </button>
                    </div>
                  </div>
                  {activeMask.shape.type === "raster_mask" && (
                    <SliderRow
                      label="Edge Feather (Mềm biên AI)"
                      value={activeMask.shape.feather}
                      min={0}
                      max={100}
                      defaultValue={15}
                      onChange={(feather) =>
                        updateMask({
                          ...activeMask,
                          shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "raster_mask" }>), feather },
                        })
                      }
                    />
                  )}
                  {activeMask.shape.type === "brush_strokes" && (
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={onToggleMaskBrushMode}
                        className="flex-1 py-1 px-2 rounded-lg text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer"
                        style={{
                          background: maskBrushMode ? "var(--accent)" : "var(--control-bg)",
                          color: maskBrushMode ? "#FFFFFF" : "var(--ink-1)",
                        }}
                      >
                        <Brush className="w-3 h-3" />
                        {maskBrushMode ? "Đang vẽ Brush [B]" : `Vẽ cọ (${activeMask.shape.strokes.length} nét)`}
                      </button>
                      {activeMask.shape.strokes.length > 0 && (
                        <button
                          type="button"
                          onClick={() =>
                            updateMask({
                              ...activeMask,
                              shape: { type: "brush_strokes", strokes: [] },
                            })
                          }
                          className="px-2 py-1 rounded-lg text-[10px] cursor-pointer"
                          style={{ background: "rgba(239,68,68,0.16)", color: "#FCA5A5" }}
                        >
                          Xoá nét
                        </button>
                      )}
                    </div>
                  )}
                  <SliderRow
                    label="Opacity"
                    value={activeMask.opacity}
                    min={0}
                    max={100}
                    defaultValue={100}
                    onChange={(opacity) => updateMask({ ...activeMask, opacity })}
                  />
                  {activeMask.shape.type === "sky_auto" && (
                    <SliderRow
                      label="Feather (Mềm đường chân trời)"
                      value={activeMask.shape.feather}
                      min={5}
                      max={100}
                      defaultValue={40}
                      onChange={(feather) =>
                        updateMask({
                          ...activeMask,
                          shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "sky_auto" }>), feather },
                        })
                      }
                    />
                  )}
                  {activeMask.shape.type === "radial_gradient" && (
                    <SliderRow
                      label="Feather"
                      value={activeMask.shape.feather}
                      min={5}
                      max={100}
                      defaultValue={65}
                      onChange={(feather) =>
                        updateMask({
                          ...activeMask,
                          shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "radial_gradient" }>), feather },
                        })
                      }
                    />
                  )}
                  {activeMask.shape.type === "luminance_range" && (
                    <>
                      <SliderRow
                        label="Min Luma"
                        value={Math.round(activeMask.shape.min_luma * 100)}
                        min={0}
                        max={100}
                        defaultValue={62}
                        unit="%"
                        onChange={(v) =>
                          updateMask({
                            ...activeMask,
                            shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "luminance_range" }>), min_luma: v / 100 },
                          })
                        }
                      />
                      <SliderRow
                        label="Max Luma"
                        value={Math.round(activeMask.shape.max_luma * 100)}
                        min={0}
                        max={100}
                        defaultValue={100}
                        unit="%"
                        onChange={(v) =>
                          updateMask({
                            ...activeMask,
                            shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "luminance_range" }>), max_luma: v / 100 },
                          })
                        }
                      />
                    </>
                  )}
                  {activeMask.shape.type === "color_range" && (
                    <>
                      <SliderRow
                        label="Target Hue"
                        value={activeMask.shape.target_hue}
                        min={0}
                        max={360}
                        defaultValue={25}
                        unit="°"
                        onChange={(target_hue) =>
                          updateMask({
                            ...activeMask,
                            shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "color_range" }>), target_hue },
                          })
                        }
                      />
                      <SliderRow
                        label="Hue Tolerance"
                        value={activeMask.shape.hue_range}
                        min={5}
                        max={120}
                        defaultValue={35}
                        unit="°"
                        onChange={(hue_range) =>
                          updateMask({
                            ...activeMask,
                            shape: { ...(activeMask.shape as Extract<LocalMask["shape"], { type: "color_range" }>), hue_range },
                          })
                        }
                      />
                    </>
                  )}
                  <SliderRow
                    label="Exposure"
                    value={activeMask.exposure}
                    min={-3}
                    max={3}
                    step={0.05}
                    onChange={(exposure) => updateMask({ ...activeMask, exposure })}
                  />
                  <SliderRow
                    label="Contrast"
                    value={activeMask.contrast}
                    min={-100}
                    max={100}
                    onChange={(contrast) => updateMask({ ...activeMask, contrast })}
                  />
                  <SliderRow
                    label="Highlights"
                    value={activeMask.highlights}
                    min={-100}
                    max={100}
                    onChange={(highlights) => updateMask({ ...activeMask, highlights })}
                  />
                  <SliderRow
                    label="Shadows"
                    value={activeMask.shadows}
                    min={-100}
                    max={100}
                    onChange={(shadows) => updateMask({ ...activeMask, shadows })}
                  />
                  <SliderRow
                    label="Temp"
                    value={activeMask.temp}
                    min={-100}
                    max={100}
                    onChange={(temp) => updateMask({ ...activeMask, temp })}
                  />
                  <SliderRow
                    label="Tint"
                    value={activeMask.tint}
                    min={-100}
                    max={100}
                    onChange={(tint) => updateMask({ ...activeMask, tint })}
                  />
                  <SliderRow
                    label="Clarity"
                    value={activeMask.clarity}
                    min={-100}
                    max={100}
                    onChange={(clarity) => updateMask({ ...activeMask, clarity })}
                  />
                  <SliderRow
                    label="Sharpness"
                    value={activeMask.sharpness}
                    min={-100}
                    max={100}
                    onChange={(sharpness) => updateMask({ ...activeMask, sharpness })}
                  />
                  <SliderRow
                    label="Dehaze"
                    value={activeMask.dehaze}
                    min={-100}
                    max={100}
                    onChange={(dehaze) => updateMask({ ...activeMask, dehaze })}
                  />
                  <SliderRow
                    label="Saturation"
                    value={activeMask.saturation}
                    min={-100}
                    max={100}
                    onChange={(saturation) => updateMask({ ...activeMask, saturation })}
                  />
                </div>
              )}
            </div>
          )}
        </Section>

        {/* 8. CAMERA CALIBRATION */}
        <Section title="Calibration · Màu gốc" open={openSections.calibration} onToggle={() => toggle("calibration")}>
          <SliderRow
            label="Shadow Tint"
            value={params.calibration.shadow_tint}
            min={-100}
            max={100}
            onChange={(shadow_tint) =>
              onChange({ ...params, calibration: { ...params.calibration, shadow_tint } })
            }
          />
          <SliderRow
            label="Red Primary Hue"
            dotColor="#EF4444"
            value={params.calibration.red_hue}
            min={-100}
            max={100}
            onChange={(red_hue) => onChange({ ...params, calibration: { ...params.calibration, red_hue } })}
          />
          <SliderRow
            label="Red Primary Sat"
            dotColor="#EF4444"
            value={params.calibration.red_saturation}
            min={-100}
            max={100}
            onChange={(red_saturation) =>
              onChange({ ...params, calibration: { ...params.calibration, red_saturation } })
            }
          />
          <SliderRow
            label="Green Primary Hue"
            dotColor="#22C55E"
            value={params.calibration.green_hue}
            min={-100}
            max={100}
            onChange={(green_hue) => onChange({ ...params, calibration: { ...params.calibration, green_hue } })}
          />
          <SliderRow
            label="Green Primary Sat"
            dotColor="#22C55E"
            value={params.calibration.green_saturation}
            min={-100}
            max={100}
            onChange={(green_saturation) =>
              onChange({ ...params, calibration: { ...params.calibration, green_saturation } })
            }
          />
          <SliderRow
            label="Blue Primary Hue"
            dotColor="#3B82F6"
            value={params.calibration.blue_hue}
            min={-100}
            max={100}
            onChange={(blue_hue) => onChange({ ...params, calibration: { ...params.calibration, blue_hue } })}
          />
          <SliderRow
            label="Blue Primary Sat"
            dotColor="#3B82F6"
            value={params.calibration.blue_saturation}
            min={-100}
            max={100}
            onChange={(blue_saturation) =>
              onChange({ ...params, calibration: { ...params.calibration, blue_saturation } })
            }
          />
        </Section>

        {/* 9. 3D LUT ENGINE */}
        <Section
          title="3D LUT Engine (.cube / .3dl / .look)"
          badge={params.lut_id ? "ON" : undefined}
          open={openSections.lut}
          onToggle={() => toggle("lut")}
        >
          <select
            value={params.lut_id ?? ""}
            onChange={(e) =>
              onChange(
                { ...params, lut_id: e.target.value || null, lut_intensity: e.target.value ? 80 : 100 },
                "Chọn 3D LUT",
              )
            }
            className="w-full px-2.5 py-1.5 rounded-lg text-xs outline-none"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          >
            <option value="">Không dùng 3D LUT</option>
            <optgroup label="T-Photo Studio LUTs (12)">
              {builtinLuts.map((l) => (
                <option key={l.id} value={l.id}>
                  {l.name}
                </option>
              ))}
            </optgroup>
            {localLuts.length > 0 && (
              <optgroup label={`Local Photoshop / Mac LUTs (${localLuts.length})`}>
                {localLuts.map((l) => (
                  <option key={l.id} value={l.path}>
                    {l.name}
                  </option>
                ))}
              </optgroup>
            )}
          </select>

          {params.lut_id && (
            <SliderRow
              label="LUT Intensity"
              value={params.lut_intensity}
              min={0}
              max={100}
              defaultValue={100}
              unit="%"
              onChange={(lut_intensity) => onChange({ ...params, lut_intensity })}
            />
          )}

          <div className="grid grid-cols-2 gap-1.5 pt-1">
            <button
              type="button"
              onClick={onPickLutFile}
              className="py-1.5 rounded-lg text-[10px] font-medium cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            >
              Nhập .cube / .3dl / .look
            </button>
            <button
              type="button"
              onClick={onExportCubeLut}
              className="py-1.5 rounded-lg text-[10px] font-medium cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            >
              Xuất thành .cube
            </button>
          </div>
          <button
            type="button"
            onClick={onExportXmp}
            className="w-full py-1.5 rounded-lg text-[10px] font-medium cursor-pointer"
            style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
          >
            Xuất thành Lightroom Preset (.xmp)
          </button>
        </Section>

        {/* 10. CROP & GEOMETRY */}
        <Section title="Crop & Geometry" open={openSections.crop} onToggle={() => toggle("crop")}>
          <button
            type="button"
            disabled={!activePhotoId || straightenBusy}
            onClick={async () => {
              setStraightenBusy(true);
              try {
                await onAiAutoStraighten();
              } finally {
                setStraightenBusy(false);
              }
            }}
            className="w-full py-1.5 rounded-lg text-[10px] font-semibold flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-40"
            style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
          >
            <Wand2 className="w-3.5 h-3.5" />
            {straightenBusy ? "Đang cân đường chân trời (ANE)..." : "AI Auto Straighten & Smart Crop"}
          </button>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() =>
                onChange(
                  { ...params, crop: { ...params.crop, rotate_90: (params.crop.rotate_90 + 3) % 4 } },
                  "Xoay trái 90°",
                )
              }
              className="flex-1 py-1.5 rounded-lg flex items-center justify-center cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              title="Xoay trái 90°"
            >
              <RotateCcw className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() =>
                onChange(
                  { ...params, crop: { ...params.crop, rotate_90: (params.crop.rotate_90 + 1) % 4 } },
                  "Xoay phải 90°",
                )
              }
              className="flex-1 py-1.5 rounded-lg flex items-center justify-center cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              title="Xoay phải 90°"
            >
              <RotateCw className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() =>
                onChange(
                  { ...params, crop: { ...params.crop, flip_horizontal: !params.crop.flip_horizontal } },
                  "Lật ngang",
                )
              }
              className="flex-1 py-1.5 rounded-lg flex items-center justify-center cursor-pointer"
              style={{
                background: params.crop.flip_horizontal ? "var(--accent-soft)" : "var(--control-bg)",
                color: params.crop.flip_horizontal ? "var(--accent-text)" : "var(--ink-1)",
              }}
              title="Lật ngang"
            >
              <FlipHorizontal2 className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() =>
                onChange(
                  { ...params, crop: { ...params.crop, flip_vertical: !params.crop.flip_vertical } },
                  "Lật dọc",
                )
              }
              className="flex-1 py-1.5 rounded-lg flex items-center justify-center cursor-pointer"
              style={{
                background: params.crop.flip_vertical ? "var(--accent-soft)" : "var(--control-bg)",
                color: params.crop.flip_vertical ? "var(--accent-text)" : "var(--ink-1)",
              }}
              title="Lật dọc"
            >
              <FlipVertical2 className="w-3.5 h-3.5" />
            </button>
          </div>
          <SliderRow
            label="Straighten (Xoay góc)"
            value={params.crop.straighten}
            min={-45}
            max={45}
            step={0.5}
            unit="°"
            onChange={(straighten) => onChange({ ...params, crop: { ...params.crop, straighten } })}
          />
          <SliderRow
            label="Vertical Perspective"
            value={params.crop.perspective_v}
            min={-100}
            max={100}
            onChange={(perspective_v) => onChange({ ...params, crop: { ...params.crop, perspective_v } })}
          />
          <SliderRow
            label="Horizontal Perspective"
            value={params.crop.perspective_h}
            min={-100}
            max={100}
            onChange={(perspective_h) => onChange({ ...params, crop: { ...params.crop, perspective_h } })}
          />
          <button
            type="button"
            onClick={() =>
              onChange(
                {
                  ...params,
                  crop: {
                    left: 0,
                    top: 0,
                    right: 1,
                    bottom: 1,
                    straighten: 0,
                    rotate_90: 0,
                    flip_horizontal: false,
                    flip_vertical: false,
                    perspective_v: 0,
                    perspective_h: 0,
                  },
                },
                "Reset Crop & Geometry",
              )
            }
            className="w-full py-1.5 rounded-lg text-[10px] font-medium cursor-pointer"
            style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
          >
            Reset Crop &amp; Góc xoay
          </button>
        </Section>
      </div>
    </aside>
  );
};
