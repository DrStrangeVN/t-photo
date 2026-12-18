// language: TypeScript, file: src/components/HistogramPanel.tsx, target: React 19
import React from "react";
import type { ExifMetadata } from "../types/photo";
import type { LiveHistogram } from "../engine/webglPipeline";

interface Props {
  histogram: LiveHistogram;
  exif?: ExifMetadata;
  showClipping: boolean;
  onToggleClipping: () => void;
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
  showClipping,
  onToggleClipping,
}) => {
  const w = 264;
  const h = 76;

  return (
    <div className="px-3 py-2.5 border-b" style={{ borderColor: "var(--hairline)" }}>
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

      <div
        className="relative rounded-lg overflow-hidden"
        style={{ background: "var(--well-bg)", height: `${h}px` }}
      >
        <svg viewBox={`0 0 ${w} ${h}`} className="w-full h-full block" preserveAspectRatio="none">
          {/* Subtle Exposure Zone Dividers (Blacks / Shadows / Exposure / Highlights / Whites) */}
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
