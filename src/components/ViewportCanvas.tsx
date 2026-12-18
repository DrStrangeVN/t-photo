// language: TypeScript, file: src/components/ViewportCanvas.tsx, target: React 19 + WebGL2
import React, { useEffect, useRef, useState } from "react";
import {
  Columns2,
  Crop,
  Eye,
  Grid3x3,
  Maximize2,
  Pipette,
  RotateCcw,
  Rows2,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import type { CanvasBackdrop, CompareMode, DevelopParams, LutTexturePayload } from "../types/photo";
import { type LiveHistogram, WebGLPhotoEngine } from "../engine/webglPipeline";

interface Props {
  imageDataUrl: string | null;
  params: DevelopParams;
  lutTexture: LutTexturePayload | null;
  compareMode: CompareMode;
  onCompareModeChange: (m: CompareMode) => void;
  showClipping: boolean;
  cropMode: boolean;
  onToggleCropMode: () => void;
  wbPickerActive: boolean;
  onToggleWbPicker: () => void;
  onWbPickSample: (tempDelta: number, tintDelta: number) => void;
  backdrop: CanvasBackdrop;
  onBackdropChange: (b: CanvasBackdrop) => void;
  onHistogramUpdate: (h: LiveHistogram) => void;
  onCropRectChange: (left: number, top: number, right: number, bottom: number) => void;
  hoverPresetName: string | null;
}

const BACKDROP_COLOR: Record<CanvasBackdrop, string> = {
  dark: "var(--canvas-dark)",
  gray: "var(--canvas-gray)",
  black: "var(--canvas-black)",
  light: "var(--canvas-light)",
};

export const ViewportCanvas: React.FC<Props> = ({
  imageDataUrl,
  params,
  lutTexture,
  compareMode,
  onCompareModeChange,
  showClipping,
  cropMode,
  onToggleCropMode,
  wbPickerActive,
  onToggleWbPicker,
  onWbPickSample,
  backdrop,
  onBackdropChange,
  onHistogramUpdate,
  onCropRectChange,
  hoverPresetName,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const engineRef = useRef<WebGLPhotoEngine | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);

  const [zoom, setZoom] = useState<number>(1);
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [panning, setPanning] = useState(false);
  const panStartRef = useRef<{ x: number; y: number; px: number; py: number }>({ x: 0, y: 0, px: 0, py: 0 });
  const [splitPos, setSplitPos] = useState(0.5);
  const [draggingSplit, setDraggingSplit] = useState(false);
  const [showGrid, setShowGrid] = useState(false);
  const [imgSize, setImgSize] = useState<{ w: number; h: number }>({ w: 1200, h: 800 });
  const histTimerRef = useRef<number | null>(null);

  // Init WebGL2 engine once
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      engineRef.current = new WebGLPhotoEngine(canvas);
    } catch {
      engineRef.current = null;
    }
    return () => {
      engineRef.current?.dispose();
      engineRef.current = null;
    };
  }, []);

  // Load source image texture whenever photo changes
  useEffect(() => {
    if (!imageDataUrl) return;
    const img = new Image();
    img.onload = () => {
      imgRef.current = img;
      setImgSize({ w: img.naturalWidth, h: img.naturalHeight });
      const canvas = canvasRef.current;
      if (canvas) {
        canvas.width = img.naturalWidth;
        canvas.height = img.naturalHeight;
      }
      engineRef.current?.setImage(img);
      engineRef.current?.setLut3D(lutTexture);
      engineRef.current?.render(params, compareMode, splitPos, showClipping);
      if (engineRef.current) {
        onHistogramUpdate(engineRef.current.sampleHistogram());
      }
    };
    img.src = imageDataUrl;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [imageDataUrl]);

  // Upload 3D LUT texture when active LUT changes
  useEffect(() => {
    if (!engineRef.current) return;
    engineRef.current.setLut3D(lutTexture);
  }, [lutTexture]);

  // Re-render at 60-120fps whenever Develop params / split / clipping change
  useEffect(() => {
    const engine = engineRef.current;
    if (!engine || !imgRef.current) return;
    engine.render(params, compareMode, splitPos, showClipping);

    if (histTimerRef.current !== null) {
      window.clearTimeout(histTimerRef.current);
    }
    histTimerRef.current = window.setTimeout(() => {
      if (engineRef.current) {
        onHistogramUpdate(engineRef.current.sampleHistogram());
      }
    }, 80);
  }, [params, compareMode, splitPos, showClipping, lutTexture, onHistogramUpdate]);

  const handleWheel = (e: React.WheelEvent) => {
    if (e.ctrlKey || e.metaKey || Math.abs(e.deltaY) > 0) {
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.1 : 0.91;
      setZoom((z) => Math.max(0.25, Math.min(6, Number((z * factor).toFixed(3)))));
    }
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (wbPickerActive && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const gl = canvasRef.current.getContext("webgl2");
      if (gl) {
        const x = Math.floor(((e.clientX - rect.left) / rect.width) * canvasRef.current.width);
        const y = Math.floor((1 - (e.clientY - rect.top) / rect.height) * canvasRef.current.height);
        const px = new Uint8Array(4);
        gl.readPixels(x, y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
        const r = px[0] / 255;
        const g = px[1] / 255;
        const b = px[2] / 255;
        const tempShift = Math.max(-80, Math.min(80, Math.round((b - r) * 140)));
        const tintShift = Math.max(-80, Math.min(80, Math.round((g - 0.5 * (r + b)) * 140)));
        onWbPickSample(tempShift, tintShift);
      }
      return;
    }

    if (zoom > 1.02) {
      setPanning(true);
      panStartRef.current = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y };
      e.currentTarget.setPointerCapture(e.pointerId);
    }
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (panning) {
      setPan({
        x: panStartRef.current.px + (e.clientX - panStartRef.current.x),
        y: panStartRef.current.py + (e.clientY - panStartRef.current.y),
      });
    }
  };

  const handleSplitPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingSplit || !canvasRef.current) return;
    const rect = canvasRef.current.getBoundingClientRect();
    if (compareMode === "split-v") {
      setSplitPos(Math.max(0.05, Math.min(0.95, (e.clientX - rect.left) / rect.width)));
    } else if (compareMode === "split-h") {
      setSplitPos(Math.max(0.05, Math.min(0.95, (e.clientY - rect.top) / rect.height)));
    }
  };

  const resetView = () => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  };

  const aspectRatio =
    params.crop.rotate_90 % 2 !== 0 ? imgSize.h / Math.max(1, imgSize.w) : imgSize.w / Math.max(1, imgSize.h);

  return (
    <div
      ref={containerRef}
      onWheel={handleWheel}
      onPointerMove={handleSplitPointerMove}
      onPointerUp={() => {
        setDraggingSplit(false);
        setPanning(false);
      }}
      className="relative flex-1 h-full flex items-center justify-center overflow-hidden"
      style={{ background: BACKDROP_COLOR[backdrop] }}
    >
      {/* Top Floating Status Pill (Hover Preset Preview / WB Eyedropper / Compare Indicator) */}
      {(hoverPresetName || wbPickerActive || compareMode !== "off") && (
        <div className="absolute top-3 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-3 py-1 glass-pill text-xs">
          {hoverPresetName && (
            <span style={{ color: "var(--accent-text)" }}>
              Xem trước Preset: <strong>{hoverPresetName}</strong>
            </span>
          )}
          {wbPickerActive && (
            <span style={{ color: "var(--ok)" }}>
              Chấm vùng xám/trắng trung tính để cân bằng trắng (Esc để thoát)
            </span>
          )}
          {compareMode !== "off" && !hoverPresetName && (
            <span style={{ color: "var(--ink-2)" }}>
              {compareMode === "before"
                ? "Ảnh gốc (Before)"
                : compareMode === "split-v"
                  ? "So sánh Trước | Sau (Kéo thanh chia)"
                  : "So sánh Trên / Dưới"}
            </span>
          )}
        </div>
      )}

      {/* Main WebGL2 Viewport Stage */}
      {imageDataUrl ? (
        <div
          className="relative flex items-center justify-center"
          style={{
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
            transition: panning ? "none" : "transform 0.08s ease-out",
            maxWidth: "calc(100% - 48px)",
            maxHeight: "calc(100% - 76px)",
            aspectRatio: `${aspectRatio}`,
          }}
        >
          <canvas
            ref={canvasRef}
            onPointerDown={handleCanvasPointerDown}
            onPointerMove={handleCanvasPointerMove}
            onPointerUp={() => setPanning(false)}
            className="max-w-full max-h-full w-auto h-auto block rounded-sm"
            style={{
              cursor: wbPickerActive ? "crosshair" : zoom > 1.02 ? (panning ? "grabbing" : "grab") : "default",
            }}
          />

          {/* Interactive Split-Screen Before/After Draggable Divider */}
          {(compareMode === "split-v" || compareMode === "split-h") && (
            <>
              <div
                onPointerDown={(e) => {
                  e.stopPropagation();
                  setDraggingSplit(true);
                }}
                className="absolute z-20 flex items-center justify-center"
                style={
                  compareMode === "split-v"
                    ? {
                        left: `${splitPos * 100}%`,
                        top: 0,
                        bottom: 0,
                        width: "18px",
                        transform: "translateX(-50%)",
                        cursor: "ew-resize",
                      }
                    : {
                        top: `${splitPos * 100}%`,
                        left: 0,
                        right: 0,
                        height: "18px",
                        transform: "translateY(-50%)",
                        cursor: "ns-resize",
                      }
                }
              >
                <div
                  style={
                    compareMode === "split-v"
                      ? { width: "1.5px", height: "100%", background: "rgba(255,255,255,0.88)" }
                      : { height: "1.5px", width: "100%", background: "rgba(255,255,255,0.88)" }
                  }
                />
                <div
                  className="absolute w-6 h-6 rounded-full flex items-center justify-center text-[10px] font-bold"
                  style={{
                    background: "rgba(15, 17, 22, 0.84)",
                    border: "1.5px solid rgba(255,255,255,0.88)",
                    color: "#FFFFFF",
                  }}
                >
                  {compareMode === "split-v" ? "↔" : "↕"}
                </div>
              </div>
              <span
                className="absolute top-2.5 left-2.5 px-2 py-0.5 rounded text-[10px] font-medium pointer-events-none"
                style={{ background: "rgba(0,0,0,0.58)", color: "#F8FAFC" }}
              >
                BEFORE
              </span>
              <span
                className="absolute top-2.5 right-2.5 px-2 py-0.5 rounded text-[10px] font-medium pointer-events-none"
                style={{ background: "rgba(244,63,94,0.72)", color: "#FFFFFF" }}
              >
                AFTER
              </span>
            </>
          )}

          {/* Rule-of-Thirds / Crop Overlay */}
          {(showGrid || cropMode) && (
            <div className="absolute inset-0 pointer-events-none">
              <svg className="w-full h-full" viewBox="0 0 100 100" preserveAspectRatio="none">
                <line x1="33.33" y1="0" x2="33.33" y2="100" stroke="rgba(255,255,255,0.45)" strokeWidth="0.35" />
                <line x1="66.66" y1="0" x2="66.66" y2="100" stroke="rgba(255,255,255,0.45)" strokeWidth="0.35" />
                <line x1="0" y1="33.33" x2="100" y2="33.33" stroke="rgba(255,255,255,0.45)" strokeWidth="0.35" />
                <line x1="0" y1="66.66" x2="100" y2="66.66" stroke="rgba(255,255,255,0.45)" strokeWidth="0.35" />
                {cropMode && (
                  <rect
                    x="0.4"
                    y="0.4"
                    width="99.2"
                    height="99.2"
                    fill="none"
                    stroke="#F43F5E"
                    strokeWidth="0.7"
                  />
                )}
              </svg>
            </div>
          )}
        </div>
      ) : (
        <div className="text-center space-y-2" style={{ color: "var(--ink-3)" }}>
          <p className="text-sm">Chọn một bức ảnh từ Thư viện hoặc kéo thả ảnh vào đây</p>
          <p className="text-xs">Hỗ trợ JPG · PNG · WebP · TIFF · HEIC · Camera RAW (DNG / CR3 / NEF / ARW / RAF)</p>
        </div>
      )}

      {/* Quick Aspect Ratio Crop Bar when Crop Mode is active */}
      {cropMode && (
        <div className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex items-center gap-1.5 px-3 py-1.5 glass-pill text-xs">
          <span className="text-[11px] mr-1" style={{ color: "var(--ink-2)" }}>Crop:</span>
          {[
            { label: "Full", rect: [0, 0, 1, 1] as const },
            { label: "1:1", rect: [0.16, 0, 0.84, 1] as const },
            { label: "4:5 IG", rect: [0.22, 0, 0.78, 1] as const },
            { label: "16:9", rect: [0, 0.12, 1, 0.88] as const },
            { label: "9:16 Story", rect: [0.31, 0, 0.69, 1] as const },
          ].map((ar) => (
            <button
              key={ar.label}
              type="button"
              onClick={() => onCropRectChange(ar.rect[0], ar.rect[1], ar.rect[2], ar.rect[3])}
              className="px-2 py-0.5 rounded-full text-[11px] cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            >
              {ar.label}
            </button>
          ))}
        </div>
      )}

      {/* Floating Liquid Glass Bottom Transport Pill (Zero bulky opaque bar!) */}
      <div className="absolute bottom-3 left-1/2 -translate-x-1/2 z-20 flex items-center gap-1 px-2.5 py-1.5 glass-pill">
        <button
          type="button"
          onClick={() => onCompareModeChange(compareMode === "before" ? "off" : "before")}
          title="So sánh Ảnh gốc (Phím \)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: compareMode === "before" ? "var(--accent-soft)" : "transparent",
            color: compareMode === "before" ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Eye className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => onCompareModeChange(compareMode === "split-v" ? "off" : "split-v")}
          title="So sánh chia dọc Before | After (Phím Y)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: compareMode === "split-v" ? "var(--accent-soft)" : "transparent",
            color: compareMode === "split-v" ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Columns2 className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => onCompareModeChange(compareMode === "split-h" ? "off" : "split-h")}
          title="So sánh chia ngang"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: compareMode === "split-h" ? "var(--accent-soft)" : "transparent",
            color: compareMode === "split-h" ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Rows2 className="w-3.5 h-3.5" />
        </button>

        <div className="w-px h-4 mx-1" style={{ background: "var(--hairline-strong)" }} />

        <button
          type="button"
          onClick={onToggleWbPicker}
          title="Chấm cân bằng trắng Eyedropper (Phím W)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: wbPickerActive ? "var(--accent-soft)" : "transparent",
            color: wbPickerActive ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Pipette className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={onToggleCropMode}
          title="Cắt ảnh & Xoay thẳng (Phím R)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: cropMode ? "var(--accent-soft)" : "transparent",
            color: cropMode ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Crop className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => setShowGrid((g) => !g)}
          title="Lưới bố cục 1/3"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: showGrid ? "var(--accent-soft)" : "transparent",
            color: showGrid ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Grid3x3 className="w-3.5 h-3.5" />
        </button>

        <div className="w-px h-4 mx-1" style={{ background: "var(--hairline-strong)" }} />

        <button
          type="button"
          onClick={() => setZoom((z) => Math.max(0.25, Number((z * 0.85).toFixed(2))))}
          className="p-1.5 rounded-full cursor-pointer"
          style={{ color: "var(--ink-2)" }}
          title="Thu nhỏ"
        >
          <ZoomOut className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={resetView}
          className="px-2 py-0.5 rounded-full text-[11px] font-mono-num cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          title="Vừa khung (Reset Zoom)"
        >
          {Math.round(zoom * 100)}%
        </button>
        <button
          type="button"
          onClick={() => setZoom((z) => Math.min(6, Number((z * 1.2).toFixed(2))))}
          className="p-1.5 rounded-full cursor-pointer"
          style={{ color: "var(--ink-2)" }}
          title="Phóng to"
        >
          <ZoomIn className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => {
            setZoom(2);
            setPan({ x: 0, y: 0 });
          }}
          className="p-1.5 rounded-full cursor-pointer"
          style={{ color: "var(--ink-2)" }}
          title="Soi nét 200%"
        >
          <Maximize2 className="w-3.5 h-3.5" />
        </button>

        <div className="w-px h-4 mx-1" style={{ background: "var(--hairline-strong)" }} />

        {/* Neutral Canvas Backdrop Selector (Lightroom right-click standard!) */}
        <div className="flex items-center gap-1 px-1" title="Màu nền đánh giá màu ảnh">
          {(["black", "dark", "gray", "light"] as CanvasBackdrop[]).map((bg) => (
            <button
              key={bg}
              type="button"
              onClick={() => onBackdropChange(bg)}
              className="w-3.5 h-3.5 rounded-full cursor-pointer"
              style={{
                background:
                  bg === "black" ? "#050608" : bg === "dark" ? "#151820" : bg === "gray" ? "#4B505A" : "#E5E7EB",
                border: backdrop === bg ? "2px solid var(--accent)" : "1px solid var(--hairline-strong)",
              }}
            />
          ))}
        </div>

        {(zoom !== 1 || pan.x !== 0 || pan.y !== 0) && (
          <button
            type="button"
            onClick={resetView}
            className="p-1 rounded-full cursor-pointer"
            style={{ color: "var(--ink-3)" }}
            title="Về Fit"
          >
            <RotateCcw className="w-3 h-3" />
          </button>
        )}
      </div>
    </div>
  );
};
