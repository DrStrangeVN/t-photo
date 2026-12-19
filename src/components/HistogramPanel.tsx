// language: TypeScript, file: src/components/HistogramPanel.tsx, target: React 19 Interactive Drag-on-Histogram
import React, { useRef, useState } from "react";
import type { DevelopParams, ExifMetadata, StudioLang } from "../types/photo";
import type { LiveHistogram } from "../engine/webglPipeline";
import { tr } from "../i18n";

type ToneZone = "blacks" | "shadows" | "exposure" | "highlights" | "whites";

const ZONE_META: Record<
  ToneZone,
  { label: string; min: number; max: number; sensitivity: number; x0: number; x1: number }
> = {
  blacks: { label: "Blacks", min: -100, max: 100, sensitivity: 0.75, x0: 0, x1: 0.2 },
  shadows: { label: "Shadows", min: -100, max: 100, sensitivity: 0.75, x0: 0.2, x1: 0.4 },
  exposure: { label: "Exposure", min: -5, max: 5, sensitivity: 0.015, x0: 0.4, x1: 0.6 },
  highlights: { label: "Highlights", min: -100, max: 100, sensitivity: 0.75, x0: 0.6, x1: 0.8 },
  whites: { label: "Whites", min: -100, max: 100, sensitivity: 0.75, x0: 0.8, x1: 1.0 },
};

function zoneFromNormX(nx: number): ToneZone {
  if (nx < 0.2) return "blacks";
  if (nx < 0.4) return "shadows";
  if (nx < 0.6) return "exposure";
  if (nx < 0.8) return "highlights";
  return "whites";
}

interface Props {
  histogram: LiveHistogram;
  exif?: ExifMetadata;
  params?: DevelopParams;
  onChangeParams?: (next: DevelopParams) => void;
  showClipping: boolean;
  onToggleClipping: () => void;
  embedded?: boolean;
  lang?: StudioLang;
}

function buildPath(bins: number[], w: number, h: number): string {
  if (!bins.length) return "";
  const step = w / (bins.length - 1);
  let d = `M 0 ${h}`;
  for (let i = 0; i < bins.length; i++) {
    const x = i * step;
    const y = h - Math.min(1, bins[i]) * (h - 4);
    d += ` L ${x.toFixed(1)} ${y.toFixed(1)}`;
  }
  d += ` L ${w} ${h} Z`;
  return d;
}

export const HistogramPanel: React.FC<Props> = ({
  histogram,
  exif,
  params,
  onChangeParams,
  showClipping,
  onToggleClipping,
  embedded = false,
  lang = "vi",
}) => {
  const w = 264;
  const h = 76;
  const boxRef = useRef<HTMLDivElement | null>(null);
  const [hoverZone, setHoverZone] = useState<ToneZone | null>(null);
  const [dragZone, setDragZone] = useState<ToneZone | null>(null);
  const dragStartRef = useRef<{ x: number; startVal: number; zone: ToneZone } | null>(null);

  const activeZone = dragZone ?? hoverZone;
  const canDrag = Boolean(params && onChangeParams);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!canDrag || !params || !boxRef.current) return;
    const rect = boxRef.current.getBoundingClientRect();
    const nx = Math.max(0, Math.min(0.999, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const zone = zoneFromNormX(nx);
    dragStartRef.current = { x: e.clientX, startVal: params[zone], zone };
    setDragZone(zone);
    e.currentTarget.setPointerCapture(e.pointerId);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!boxRef.current) return;
    const rect = boxRef.current.getBoundingClientRect();
    const nx = Math.max(0, Math.min(0.999, (e.clientX - rect.left) / Math.max(1, rect.width)));
    if (dragStartRef.current && params && onChangeParams) {
      const { x, startVal, zone } = dragStartRef.current;
      const meta = ZONE_META[zone];
      const dx = e.clientX - x;
      const raw = startVal + dx * meta.sensitivity;
      const clamped = Math.max(meta.min, Math.min(meta.max, raw));
      const nextVal = zone === "exposure" ? Number(clamped.toFixed(2)) : Math.round(clamped);
      onChangeParams({ ...params, [zone]: nextVal });
      return;
    }
    if (canDrag) {
      setHoverZone(zoneFromNormX(nx));
    }
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragStartRef.current) {
      dragStartRef.current = null;
      setDragZone(null);
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        // ignore
      }
    }
  };

  const activeValText =
    activeZone && params
      ? `${ZONE_META[activeZone].label} ${
          activeZone === "exposure"
            ? `${params.exposure >= 0 ? "+" : ""}${params.exposure.toFixed(2)} EV`
            : `${params[activeZone] >= 0 ? "+" : ""}${Math.round(params[activeZone])}`
        }`
      : null;

  return (
    <div
      className={embedded ? "px-3 py-2" : "px-3 py-2.5 border-b"}
      style={embedded ? undefined : { borderColor: "var(--hairline)" }}
    >
      {!embedded && (
        <div className="flex items-center justify-between mb-1.5">
          <span className="text-[11px] font-medium tracking-wide uppercase" style={{ color: "var(--ink-2)" }}>
            Histogram
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={onToggleClipping}
              title="Cảnh báo cháy sáng / bệt tối (Phím J)"
              className="px-1.5 py-0.5 rounded text-[10px] font-mono-num transition-colors cursor-pointer"
              style={{
                background: showClipping ? "var(--accent-soft)" : "var(--control-bg)",
                color: showClipping ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              J · Clip
            </button>
            <span
              className="w-2 h-2 rounded-full"
              title="Shadow clipping"
              style={{ background: histogram.shadowClip ? "#3B82F6" : "var(--control-bg)" }}
            />
            <span
              className="w-2 h-2 rounded-full"
              title="Highlight clipping"
              style={{ background: histogram.highlightClip ? "#F43F5E" : "var(--control-bg)" }}
            />
          </div>
        </div>
      )}

      <div
        ref={boxRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerLeave={() => {
          if (!dragStartRef.current) setHoverZone(null);
        }}
        title={canDrag ? tr(lang, "scope.dragHint") : undefined}
        className={`relative rounded-lg overflow-hidden select-none ${canDrag ? "cursor-ew-resize" : ""}`}
        style={{ background: "var(--well-bg)", height: `${h}px` }}
      >
        {/* Active hovered/dragged tone zone highlight */}
        {activeZone && (
          <div
            className="absolute inset-y-0 pointer-events-none transition-opacity"
            style={{
              left: `${ZONE_META[activeZone].x0 * 100}%`,
              width: `${(ZONE_META[activeZone].x1 - ZONE_META[activeZone].x0) * 100}%`,
              background: dragZone ? "rgba(59, 130, 246, 0.22)" : "rgba(148, 163, 184, 0.12)",
            }}
          />
        )}

        <svg viewBox={`0 0 ${w} ${h}`} className="w-full h-full block" preserveAspectRatio="none">
          {[0.2, 0.4, 0.6, 0.8].map((pos) => (
            <line
              key={pos}
              x1={w * pos}
              y1={0}
              x2={w * pos}
              y2={h}
              stroke="rgba(148,163,184,0.12)"
              strokeWidth="1"
            />
          ))}
          <path d={buildPath(histogram.r, w, h)} fill="rgba(239, 68, 68, 0.34)" />
          <path d={buildPath(histogram.g, w, h)} fill="rgba(34, 197, 94, 0.34)" />
          <path d={buildPath(histogram.b, w, h)} fill="rgba(59, 130, 246, 0.38)" />
          <path
            d={buildPath(histogram.luma, w, h)}
            fill="rgba(226, 232, 240, 0.18)"
            stroke="rgba(241, 245, 249, 0.45)"
            strokeWidth="0.9"
          />
        </svg>

        {/* Clipping indicator dots inside embedded view */}
        {embedded && (
          <>
            <span
              className="absolute top-1.5 left-1.5 w-2 h-2 rounded-full pointer-events-none"
              title="Shadow clipping"
              style={{ background: histogram.shadowClip ? "#3B82F6" : "rgba(148,163,184,0.22)" }}
            />
            <span
              className="absolute top-1.5 right-1.5 w-2 h-2 rounded-full pointer-events-none"
              title="Highlight clipping"
              style={{ background: histogram.highlightClip ? "#F43F5E" : "rgba(148,163,184,0.22)" }}
            />
          </>
        )}

        {/* Live interactive tone zone pill */}
        {activeValText && (
          <div
            className="absolute top-1 left-1/2 -translate-x-1/2 px-1.5 py-0.5 rounded text-[9px] font-mono-num pointer-events-none"
            style={{ background: "rgba(9, 11, 16, 0.82)", color: "#F8FAFC" }}
          >
            {activeValText}
          </div>
        )}
      </div>

      {exif && (
        <div className="mt-1.5 flex items-center justify-between text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>
          <span>
            {exif.width}×{exif.height} · {exif.format_label}
          </span>
          <span className="truncate max-w-[140px]">
            {[exif.focal_length, exif.aperture, exif.shutter_speed, exif.iso ? `ISO ${exif.iso}` : null]
              .filter(Boolean)
              .join(" · ") || `${(exif.file_size_bytes / (1024 * 1024)).toFixed(2)} MB`}
          </span>
        </div>
      )}
    </div>
  );
};
