// language: TypeScript, file: src/components/ExportModal.tsx, target: React 19
import React, { useEffect, useState } from "react";
import { Download, ShieldCheck, Sparkles, X } from "lucide-react";
import type { ExportColorSpace, ExportFormat, ExportOptions } from "../types/photo";

interface Props {
  open: boolean;
  batchCount: number;
  defaultFilename: string;
  defaultUpscale2x?: boolean;
  onClose: () => void;
  onExportSingle: (opts: ExportOptions) => Promise<void>;
  onExportBatch: (opts: ExportOptions, suffix: string) => Promise<void>;
}

const FORMAT_ITEMS: Array<{ id: ExportFormat; label: string; hint: string }> = [
  { id: "jpeg", label: "JPEG", hint: "8-bit · Universal" },
  { id: "heic", label: "HEIC", hint: "Apple macOS/iOS" },
  { id: "avif", label: "AVIF", hint: "Next-gen Web" },
  { id: "hdrjpeg", label: "HDR JPG", hint: "ISO Gain Map · macOS 15+" },
  { id: "png", label: "PNG 8b", hint: "Lossless" },
  { id: "png16", label: "PNG 16b", hint: "16-bit Master" },
  { id: "tiff", label: "TIFF 8b", hint: "Print" },
  { id: "tiff16", label: "TIFF 16b", hint: "16-bit Studio" },
  { id: "webp", label: "WebP", hint: "Fast Web" },
];

const COLOR_SPACE_ITEMS: Array<{ id: ExportColorSpace; label: string }> = [
  { id: "srgb", label: "sRGB (Web)" },
  { id: "display_p3", label: "Display P3 (Apple)" },
  { id: "adobe_rgb", label: "Adobe RGB (Print)" },
  { id: "pro_photo_rgb", label: "ProPhoto RGB (16b)" },
];

export const ExportModal: React.FC<Props> = ({
  open,
  batchCount,
  defaultFilename,
  defaultUpscale2x = false,
  onClose,
  onExportSingle,
  onExportBatch,
}) => {
  const [format, setFormat] = useState<ExportFormat>("jpeg");
  const [colorSpace, setColorSpace] = useState<ExportColorSpace>("display_p3");
  const [quality, setQuality] = useState(95);
  const [resizeEnabled, setResizeEnabled] = useState(false);
  const [maxEdge, setMaxEdge] = useState(2560);
  const [upscale2x, setUpscale2x] = useState(defaultUpscale2x);
  const [stripMetadata, setStripMetadata] = useState(false);
  const [watermarkText, setWatermarkText] = useState("");
  const [suffix, setSuffix] = useState("_tphoto");
  const [exporting, setExporting] = useState(false);
  const [failure, setFailure] = useState("");

  useEffect(() => {
    if (open) {
      setFailure("");
      setUpscale2x(defaultUpscale2x);
    }
  }, [open, defaultUpscale2x]);

  if (!open) return null;

  const isBatch = batchCount > 1;
  const showsQuality = format === "jpeg" || format === "heic" || format === "avif" || format === "hdrjpeg";

  const run = async () => {
    setFailure("");
    setExporting(true);
    try {
      const opts: ExportOptions = {
        format,
        quality,
        max_edge: resizeEnabled ? maxEdge : null,
        upscale_2x: upscale2x,
        color_space: colorSpace,
        strip_metadata: stripMetadata,
        watermark_text: watermarkText.trim() ? watermarkText.trim() : null,
      };
      if (isBatch) {
        await onExportBatch(opts, suffix);
      } else {
        await onExportSingle(opts);
      }
      onClose();
    } catch (error) {
      setFailure(String(error));
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4" style={{ background: "rgba(0,0,0,0.58)" }}>
      <div
        className="w-full max-w-lg rounded-2xl p-5 space-y-4 glass-panel max-h-[90vh] overflow-y-auto"
        style={{ border: "1px solid var(--hairline-strong)" }}
      >
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-sm font-semibold">
              {isBatch
                ? `Xuất hàng loạt (${batchCount} ảnh · 32-bit Float Rust Rayon)`
                : `Xuất ảnh Master 16-bit / ICC · ${defaultFilename}`}
            </h3>
            <p className="text-[11px]" style={{ color: "var(--ink-3)" }}>
              Pipeline 32-bit float → ICC Color Management + EXIF/IPTC native ImageIO
            </p>
          </div>
          <button type="button" onClick={onClose} className="p-1 rounded-lg cursor-pointer" style={{ color: "var(--ink-3)" }}>
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="space-y-3 text-xs">
          <div className="space-y-1.5">
            <label style={{ color: "var(--ink-2)" }}>Định dạng file (8-bit / 16-bit / HDR)</label>
            <div className="grid grid-cols-3 gap-1.5">
              {FORMAT_ITEMS.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setFormat(item.id)}
                  className="px-2 py-1.5 rounded-lg text-left cursor-pointer transition-colors"
                  style={{
                    background: format === item.id ? "var(--accent-soft)" : "var(--control-bg)",
                    color: format === item.id ? "var(--accent-text)" : "var(--ink-1)",
                  }}
                >
                  <div className="font-mono-num font-semibold text-[11px]">{item.label}</div>
                  <div className="text-[9px] opacity-75 truncate">{item.hint}</div>
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-1.5">
            <label style={{ color: "var(--ink-2)" }}>Không gian màu (ICC Profile)</label>
            <div className="grid grid-cols-2 gap-1.5">
              {COLOR_SPACE_ITEMS.map((cs) => (
                <button
                  key={cs.id}
                  type="button"
                  onClick={() => setColorSpace(cs.id)}
                  className="py-1.5 px-2.5 rounded-lg text-[11px] font-medium cursor-pointer text-left"
                  style={{
                    background: colorSpace === cs.id ? "var(--accent-soft)" : "var(--control-bg)",
                    color: colorSpace === cs.id ? "var(--accent-text)" : "var(--ink-2)",
                  }}
                >
                  {cs.label}
                </button>
              ))}
            </div>
          </div>

          {showsQuality && (
            <div className="space-y-1">
              <div className="flex justify-between">
                <span style={{ color: "var(--ink-2)" }}>Chất lượng nén ({format.toUpperCase()})</span>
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

          <div className="grid grid-cols-1 gap-2">
            <label
              className="flex items-center justify-between p-2.5 rounded-xl cursor-pointer"
              style={{ background: upscale2x ? "var(--accent-soft)" : "var(--well-bg)" }}
            >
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

            <label
              className="flex items-center justify-between p-2.5 rounded-xl cursor-pointer"
              style={{ background: "var(--well-bg)" }}
            >
              <span className="flex items-center gap-2">
                <ShieldCheck className="w-3.5 h-3.5" style={{ color: "var(--ink-2)" }} />
                <span>Xoá toàn bộ EXIF / GPS riêng tư (Strip Metadata)</span>
              </span>
              <input type="checkbox" checked={stripMetadata} onChange={(e) => setStripMetadata(e.target.checked)} />
            </label>
          </div>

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

          <div className="space-y-1">
            <label style={{ color: "var(--ink-2)" }}>Watermark chữ góc phải dưới (tuỳ chọn)</label>
            <input
              type="text"
              value={watermarkText}
              onChange={(e) => setWatermarkText(e.target.value)}
              placeholder="VD: © Trí Studio · T-Photo"
              className="w-full px-2.5 py-1.5 rounded-lg outline-none"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            />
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

        {isBatch && (
          <p className="text-[11px]" style={{ color: "var(--ink-2)" }}>
            Khi trùng tên, T-Photo tự thêm _2, _3… để giữ lại các bản đã xuất.
          </p>
        )}
        {failure && <p role="alert" className="text-xs break-words text-red-400">{failure}</p>}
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
            {exporting ? "Đang xuất 32-bit Float..." : isBatch ? `Xuất ${batchCount} ảnh` : "Chọn nơi lưu & Xuất"}
          </button>
        </div>
      </div>
    </div>
  );
};
