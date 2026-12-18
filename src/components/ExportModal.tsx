// language: TypeScript, file: src/components/ExportModal.tsx, target: React 19
import React, { useEffect, useState } from "react";
import { Download, Sparkles, X } from "lucide-react";
import type { ExportOptions } from "../engine/tauriApi";

interface Props {
  open: boolean;
  batchCount: number;
  defaultFilename: string;
  defaultUpscale2x?: boolean;
  onClose: () => void;
  onExportSingle: (opts: ExportOptions) => Promise<void>;
  onExportBatch: (opts: ExportOptions, suffix: string) => Promise<void>;
}

export const ExportModal: React.FC<Props> = ({
  open,
  batchCount,
  defaultFilename,
  defaultUpscale2x = false,
  onClose,
  onExportSingle,
  onExportBatch,
}) => {
  const [format, setFormat] = useState<ExportOptions["format"]>("jpeg");
  const [quality, setQuality] = useState(95);
  const [resizeEnabled, setResizeEnabled] = useState(false);
  const [maxEdge, setMaxEdge] = useState(2560);
  const [upscale2x, setUpscale2x] = useState(defaultUpscale2x);
  const [suffix, setSuffix] = useState("_tphoto");
  const [exporting, setExporting] = useState(false);

  useEffect(() => {
    if (open) {
      setUpscale2x(defaultUpscale2x);
    }
  }, [open, defaultUpscale2x]);

  if (!open) return null;

  const isBatch = batchCount > 1;

  const run = async () => {
    setExporting(true);
    try {
      const opts: ExportOptions = {
        format,
        quality,
        max_edge: resizeEnabled ? maxEdge : null,
        upscale_2x: upscale2x,
      };
      if (isBatch) {
        await onExportBatch(opts, suffix);
      } else {
        await onExportSingle(opts);
      }
      onClose();
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4" style={{ background: "rgba(0,0,0,0.58)" }}>
      <div
        className="w-full max-w-md rounded-2xl p-5 space-y-4 glass-panel"
        style={{ border: "1px solid var(--hairline-strong)" }}
      >
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold">
            {isBatch ? `Xuất hàng loạt (${batchCount} ảnh · Rust Rayon)` : `Xuất ảnh chất lượng cao · ${defaultFilename}`}
          </h3>
          <button type="button" onClick={onClose} className="p-1 rounded-lg cursor-pointer" style={{ color: "var(--ink-3)" }}>
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="space-y-3 text-xs">
          <div className="space-y-1">
            <label style={{ color: "var(--ink-2)" }}>Định dạng file</label>
            <div className="grid grid-cols-4 gap-1.5">
              {(["jpeg", "png", "webp", "tiff"] as const).map((fmt) => (
                <button
                  key={fmt}
                  type="button"
                  onClick={() => setFormat(fmt)}
                  className="py-1.5 rounded-lg uppercase font-mono-num font-semibold cursor-pointer"
                  style={{
                    background: format === fmt ? "var(--accent-soft)" : "var(--control-bg)",
                    color: format === fmt ? "var(--accent-text)" : "var(--ink-2)",
                  }}
                >
                  {fmt}
                </button>
              ))}
            </div>
          </div>

          {format === "jpeg" && (
            <div className="space-y-1">
              <div className="flex justify-between">
                <span style={{ color: "var(--ink-2)" }}>Chất lượng JPEG</span>
                <span className="font-mono-num">{quality}%</span>
              </div>
              <input
                type="range"
                className="lr-slider"
                min={60}
                max={100}
                value={quality}
                onChange={(e) => setQuality(Number(e.target.value))}
              />
            </div>
          )}

          <label className="flex items-center justify-between p-2.5 rounded-xl cursor-pointer" style={{ background: upscale2x ? "var(--accent-soft)" : "var(--well-bg)" }}>
            <span className="flex items-center gap-2">
              <Sparkles className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
              <span>
                Super-Resolution 2x Crisp Upscale
                {defaultUpscale2x && (
                  <span className="ml-1.5 text-[10px] font-semibold" style={{ color: "var(--accent-text)" }}>
                    (Plugin Active)
                  </span>
                )}
              </span>
            </span>
            <input type="checkbox" checked={upscale2x} onChange={(e) => setUpscale2x(e.target.checked)} />
          </label>

          <div className="p-2.5 rounded-xl space-y-2" style={{ background: "var(--well-bg)" }}>
            <label className="flex items-center justify-between cursor-pointer">
              <span>Giới hạn cạnh dài tối đa (Resize)</span>
              <input type="checkbox" checked={resizeEnabled} onChange={(e) => setResizeEnabled(e.target.checked)} />
            </label>
            {resizeEnabled && (
              <input
                type="number"
                value={maxEdge}
                onChange={(e) => setMaxEdge(Math.max(320, Number(e.target.value)))}
                className="w-full px-2.5 py-1 rounded-lg font-mono-num outline-none"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              />
            )}
          </div>

          {isBatch && (
            <div className="space-y-1">
              <label style={{ color: "var(--ink-2)" }}>Hậu tố tên file</label>
              <input
                type="text"
                value={suffix}
                onChange={(e) => setSuffix(e.target.value)}
                className="w-full px-2.5 py-1.5 rounded-lg font-mono-num outline-none"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              />
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-2 rounded-xl text-xs cursor-pointer"
            style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          >
            Huỷ
          </button>
          <button
            type="button"
            disabled={exporting}
            onClick={run}
            className="px-4 py-2 rounded-xl text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            <Download className="w-3.5 h-3.5" />
            {exporting ? "Đang xuất Rust Engine..." : isBatch ? `Xuất ${batchCount} ảnh` : "Chọn nơi lưu & Xuất"}
          </button>
        </div>
      </div>
    </div>
  );
};
