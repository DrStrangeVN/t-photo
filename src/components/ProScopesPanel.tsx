// language: TypeScript, file: src/components/ProScopesPanel.tsx, target: React 19 DaVinci-Class Scopes + Drag-on-Histogram
import React, { useEffect, useRef, useState } from "react";
import type { DevelopParams, ExifMetadata, ScopeFrame, StudioLang } from "../types/photo";
import type { LiveHistogram } from "../engine/webglPipeline";
import { HistogramPanel } from "./HistogramPanel";
import { tr } from "../i18n";

type ScopeTab = "histogram" | "waveform" | "parade" | "vectorscope";

interface Props {
  histogram: LiveHistogram;
  scopeFrame: ScopeFrame | null;
  exif?: ExifMetadata;
  params?: DevelopParams;
  onChangeParams?: (next: DevelopParams) => void;
  showClipping: boolean;
  onToggleClipping: () => void;
  lang: StudioLang;
}

export const ProScopesPanel: React.FC<Props> = ({
  histogram,
  scopeFrame,
  exif,
  params,
  onChangeParams,
  showClipping,
  onToggleClipping,
  lang,
}) => {
  const [tab, setTab] = useState<ScopeTab>("histogram");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (tab === "histogram" || !scopeFrame || !canvasRef.current) return;
    const canvas = canvasRef.current;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const cw = canvas.width;
    const ch = canvas.height;
    ctx.clearRect(0, 0, cw, ch);
    ctx.fillStyle = "rgba(8, 10, 14, 0.92)";
    ctx.fillRect(0, 0, cw, ch);

    const { width: sw, height: sh, pixels } = scopeFrame;

    if (tab === "waveform" || tab === "parade") {
      // IRE graticule lines (0 / 25 / 50 / 75 / 100 IRE)
      ctx.strokeStyle = "rgba(148, 163, 184, 0.16)";
      ctx.lineWidth = 1;
      for (const ire of [0.1, 0.3, 0.5, 0.7, 0.9]) {
        const y = Math.round(ch * ire) + 0.5;
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(cw, y);
        ctx.stroke();
      }
      ctx.fillStyle = "rgba(148, 163, 184, 0.48)";
      ctx.font = "8px ui-monospace, SFMono-Regular, monospace";
      ctx.fillText("100", 3, 10);
      ctx.fillText("50", 3, ch * 0.5 + 3);
      ctx.fillText("0", 3, ch - 3);

      const imgData = ctx.getImageData(0, 0, cw, ch);
      const out = imgData.data;

      if (tab === "waveform") {
        // Luma Waveform
        for (let sy = 0; sy < sh; sy += 2) {
          // WebGL readPixels is bottom-up; flip vertically not required for horizontal distribution
          const row = sy * sw;
          for (let sx = 0; sx < sw; sx++) {
            const idx = (row + sx) * 4;
            const r = pixels[idx];
            const g = pixels[idx + 1];
            const b = pixels[idx + 2];
            const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
            const dx = Math.min(cw - 1, Math.floor((sx / sw) * cw));
            const dy = Math.min(ch - 1, Math.max(0, Math.floor((1 - lum) * (ch - 2)) + 1));
            const oi = (dy * cw + dx) * 4;
            out[oi] = Math.min(255, out[oi] + 22);
            out[oi + 1] = Math.min(255, out[oi + 1] + 28);
            out[oi + 2] = Math.min(255, out[oi + 2] + 34);
            out[oi + 3] = 255;
          }
        }
      } else {
        // RGB Parade: 3 side-by-side column thirds (R | G | B)
        const third = Math.floor(cw / 3);
        for (let sy = 0; sy < sh; sy += 2) {
          const row = sy * sw;
          for (let sx = 0; sx < sw; sx++) {
            const idx = (row + sx) * 4;
            const colX = Math.min(third - 2, Math.floor((sx / sw) * (third - 2)));
            const rY = Math.min(ch - 1, Math.max(0, Math.floor((1 - pixels[idx] / 255) * (ch - 2)) + 1));
            const gY = Math.min(ch - 1, Math.max(0, Math.floor((1 - pixels[idx + 1] / 255) * (ch - 2)) + 1));
            const bY = Math.min(ch - 1, Math.max(0, Math.floor((1 - pixels[idx + 2] / 255) * (ch - 2)) + 1));

            const ri = (rY * cw + colX) * 4;
            out[ri] = Math.min(255, out[ri] + 38);
            out[ri + 1] = Math.min(255, out[ri + 1] + 6);
            out[ri + 2] = Math.min(255, out[ri + 2] + 6);
            out[ri + 3] = 255;

            const gi = (gY * cw + third + colX) * 4;
            out[gi] = Math.min(255, out[gi] + 6);
            out[gi + 1] = Math.min(255, out[gi + 1] + 38);
            out[gi + 2] = Math.min(255, out[gi + 2] + 8);
            out[gi + 3] = 255;

            const bi = (bY * cw + third * 2 + colX) * 4;
            out[bi] = Math.min(255, out[bi] + 8);
            out[bi + 1] = Math.min(255, out[bi + 1] + 16);
            out[bi + 2] = Math.min(255, out[bi + 2] + 44);
            out[bi + 3] = 255;
          }
        }
      }
      ctx.putImageData(imgData, 0, 0);

      if (tab === "parade") {
        ctx.strokeStyle = "rgba(148,163,184,0.22)";
        ctx.beginPath();
        ctx.moveTo(cw / 3, 0);
        ctx.lineTo(cw / 3, ch);
        ctx.moveTo((cw * 2) / 3, 0);
        ctx.lineTo((cw * 2) / 3, ch);
        ctx.stroke();
      }
    } else if (tab === "vectorscope") {
      const cx = cw * 0.5;
      const cy = ch * 0.5;
      const rad = Math.min(cx, cy) - 6;

      // Outer graticule circles
      ctx.strokeStyle = "rgba(148, 163, 184, 0.22)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.arc(cx, cy, rad, 0, Math.PI * 2);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(cx, cy, rad * 0.5, 0, Math.PI * 2);
      ctx.stroke();

      // Crosshairs
      ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
      ctx.beginPath();
      ctx.moveTo(cx - rad, cy);
      ctx.lineTo(cx + rad, cy);
      ctx.moveTo(cx, cy - rad);
      ctx.lineTo(cx, cy + rad);
      ctx.stroke();

      // Skin-Tone I-Line (~123 degrees in Cb/Cr space -> upper-left orange/amber skin vector)
      const skinRad = (-123 * Math.PI) / 180;
      ctx.strokeStyle = "rgba(245, 158, 11, 0.65)";
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.lineTo(cx + Math.cos(skinRad) * rad, cy + Math.sin(skinRad) * rad);
      ctx.stroke();

      // Plot Cb/Cr chromaticity dots
      const imgData = ctx.getImageData(0, 0, cw, ch);
      const out = imgData.data;
      for (let i = 0; i < sw * sh; i += 2) {
        const o = i * 4;
        const r = pixels[o] / 255;
        const g = pixels[o + 1] / 255;
        const b = pixels[o + 2] / 255;
        const cb = -0.168736 * r - 0.331264 * g + 0.5 * b; // -0.5..0.5
        const cr = 0.5 * r - 0.418688 * g - 0.081312 * b; // -0.5..0.5
        const px = Math.round(cx + cb * 2.0 * rad);
        const py = Math.round(cy - cr * 2.0 * rad);
        if (px >= 1 && px < cw - 1 && py >= 1 && py < ch - 1) {
          const di = (py * cw + px) * 4;
          out[di] = Math.min(255, out[di] + Math.round(r * 45 + 14));
          out[di + 1] = Math.min(255, out[di + 1] + Math.round(g * 45 + 14));
          out[di + 2] = Math.min(255, out[di + 2] + Math.round(b * 45 + 14));
          out[di + 3] = 255;
        }
      }
      ctx.putImageData(imgData, 0, 0);

      // Primary target labels (R / Y / G / C / B / M + Skin)
      ctx.fillStyle = "rgba(226, 232, 240, 0.72)";
      ctx.font = "8px ui-monospace, SFMono-Regular, monospace";
      ctx.fillText("R", cx - 18, cy - rad + 8);
      ctx.fillText("Y", cx - rad + 2, cy - 12);
      ctx.fillText("G", cx - rad + 8, cy + rad * 0.65);
      ctx.fillText("C", cx + 10, cy + rad - 2);
      ctx.fillText("B", cx + rad - 8, cy + 12);
      ctx.fillText("M", cx + rad * 0.52, cy - rad * 0.58);
      ctx.fillStyle = "rgba(251, 191, 36, 0.85)";
      ctx.fillText("SKIN", 4, 10);
    }
  }, [tab, scopeFrame]);

  return (
    <div className="border-b" style={{ borderColor: "var(--hairline)" }}>
      <div className="px-3 pt-2 flex items-center justify-between gap-1">
        <div className="flex items-center gap-0.5 p-0.5 rounded-lg" style={{ background: "var(--well-bg)" }}>
          {(
            [
              ["histogram", tr(lang, "scope.histogram")],
              ["waveform", tr(lang, "scope.waveform")],
              ["parade", tr(lang, "scope.parade")],
              ["vectorscope", tr(lang, "scope.vectorscope")],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setTab(id)}
              className="px-1.5 py-0.5 rounded text-[10px] font-medium cursor-pointer transition-colors"
              style={{
                background: tab === id ? "var(--accent-soft)" : "transparent",
                color: tab === id ? "var(--accent-text)" : "var(--ink-3)",
              }}
            >
              {label}
            </button>
          ))}
        </div>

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
          J
        </button>
      </div>

      {tab === "histogram" ? (
        <HistogramPanel
          histogram={histogram}
          exif={exif}
          params={params}
          onChangeParams={onChangeParams}
          showClipping={showClipping}
          onToggleClipping={onToggleClipping}
          embedded
          lang={lang}
        />
      ) : (
        <div className="px-3 py-2">
          <canvas
            ref={canvasRef}
            width={264}
            height={tab === "vectorscope" ? 116 : 84}
            className="w-full rounded-lg block"
            style={{
              height: tab === "vectorscope" ? "116px" : "84px",
              border: "1px solid var(--hairline)",
            }}
          />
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
      )}
    </div>
  );
};
