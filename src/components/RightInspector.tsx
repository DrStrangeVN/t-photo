// language: TypeScript, file: src/components/RightInspector.tsx, target: React 19
import React, { useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  ClipboardCopy,
  ClipboardPaste,
  Eye,
  EyeOff,
  FlipHorizontal2,
  FlipVertical2,
  Layers,
  Plus,
  RotateCcw,
  RotateCw,
  Sparkles,
  Trash2,
  Zap,
} from "lucide-react";
import type {
  BuiltinLutInfo,
  DevelopParams,
  ExifMetadata,
  HslChannels,
  LocalLutFile,
  LocalMask,
  PointColorSwatch,
} from "../types/photo";
import type { LiveHistogram } from "../engine/webglPipeline";
import { HistogramPanel } from "./HistogramPanel";
import { ToneCurveEditor } from "./ToneCurveEditor";
import { ColorWheelsEditor } from "./ColorWheelsEditor";

interface Props {
  params: DevelopParams;
  exif?: ExifMetadata;
  histogram: LiveHistogram;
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
}) => {
  const [openSections, setOpenSections] = useState<Record<string, boolean>>({
    basic: true,
    curve: false,
    hsl: false,
    pointColor: false,
    grading: false,
    detail: true,
    effects: false,
    calibration: false,
    masks: false,
    lut: false,
    crop: false,
  });
  const [hslTab, setHslTab] = useState<"hue" | "saturation" | "luminance">("hue");

  const toggle = (k: string) => setOpenSections((s) => ({ ...s, [k]: !s[k] }));

  const addMask = (kind: "linear" | "radial" | "sky" | "subject" | "luma" | "color") => {
    const id = `mask-${Date.now().toString(36)}`;
    let mask: LocalMask = {
      id,
      name: "Mask",
      enabled: true,
      inverted: false,
      opacity: 100,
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
    if (kind === "linear") {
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
      <HistogramPanel
        histogram={histogram}
        exif={exif}
        showClipping={showClipping}
        onToggleClipping={onToggleClipping}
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

        {/* 7. LOCAL MASKS */}
        <Section
          title="Masking · Mặt nạ cục bộ"
          badge={params.masks.length > 0 ? `${params.masks.length}` : undefined}
          open={openSections.masks}
          onToggle={() => toggle("masks")}
        >
          <div className="flex flex-wrap gap-1">
            {(
              [
                ["sky", "AI Sky"],
                ["subject", "Subject"],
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
                  <div className="flex items-center justify-between">
                    <span className="text-[10px] font-semibold" style={{ color: "var(--ink-2)" }}>
                      {activeMask.name}
                    </span>
                    <button
                      type="button"
                      onClick={() => updateMask({ ...activeMask, inverted: !activeMask.inverted })}
                      className="px-2 py-0.5 rounded text-[10px] cursor-pointer"
                      style={{
                        background: activeMask.inverted ? "var(--accent-soft)" : "var(--control-bg)",
                        color: activeMask.inverted ? "var(--accent-text)" : "var(--ink-2)",
                      }}
                    >
                      {activeMask.inverted ? "Inverted" : "Normal"}
                    </button>
                  </div>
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
