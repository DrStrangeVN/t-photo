// language: TypeScript, file: src/components/ViewportCanvas.tsx, target: React 19 + WebGL2
import React, { useEffect, useRef, useState } from "react";
import {
  Check,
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
import type {
  CanvasBackdrop,
  CompareMode,
  DevelopParams,
  LocalMask,
  LutTexturePayload,
} from "../types/photo";
import {
  type LiveHistogram,
  WebGLPhotoEngine,
  computeCroppedDimensions,
} from "../engine/webglPipeline";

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
  onWbPickAbsolute: (temperature: number, tint: number) => void;
  backdrop: CanvasBackdrop;
  onBackdropChange: (b: CanvasBackdrop) => void;
  onHistogramUpdate: (h: LiveHistogram) => void;
  onCropRectChange: (left: number, top: number, right: number, bottom: number, commit?: boolean) => void;
  hoverPresetName: string | null;
  activeMask: LocalMask | null;
  onUpdateMask: (next: LocalMask) => void;
}

const BACKDROP_COLOR: Record<CanvasBackdrop, string> = {
  dark: "var(--canvas-dark)",
  gray: "var(--canvas-gray)",
  black: "var(--canvas-black)",
  light: "var(--canvas-light)",
};

type CropHandle = "move" | "nw" | "ne" | "sw" | "se" | "n" | "s" | "w" | "e";
type MaskHandle = "lin-start" | "lin-end" | "rad-center" | "rad-rx" | "rad-ry" | "sky-horizon";

const MIN_CROP_SPAN = 0.08;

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
  onWbPickAbsolute,
  backdrop,
  onBackdropChange,
  onHistogramUpdate,
  onCropRectChange,
  hoverPresetName,
  activeMask,
  onUpdateMask,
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
  const [webglError, setWebglError] = useState<string | null>(null);
  const histTimerRef = useRef<number | null>(null);

  // Interactive Crop Drag State
  const cropDragRef = useRef<{
    handle: CropHandle;
    startX: number;
    startY: number;
    orig: { l: number; t: number; r: number; b: number };
  } | null>(null);

  // Interactive Mask Handle Drag State
  const maskDragRef = useRef<MaskHandle | null>(null);

  // Init WebGL2 multi-pass FBO engine once
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      engineRef.current = new WebGLPhotoEngine(canvas);
      setWebglError(null);
    } catch (err) {
      engineRef.current = null;
      setWebglError(err instanceof Error ? err.message : "WebGL2 init failed");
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
      engineRef.current?.setImage(img);
      engineRef.current?.setLut3D(lutTexture);
      engineRef.current?.render(params, compareMode, splitPos, showClipping, cropMode);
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

  // Re-render at 60-120fps whenever Develop params / split / clipping / cropMode change
  useEffect(() => {
    const engine = engineRef.current;
    if (!engine || !imgRef.current) return;
    engine.render(params, compareMode, splitPos, showClipping, cropMode);

    if (histTimerRef.current !== null) {
      window.clearTimeout(histTimerRef.current);
    }
    histTimerRef.current = window.setTimeout(() => {
      if (engineRef.current) {
        onHistogramUpdate(engineRef.current.sampleHistogram());
      }
    }, 80);
  }, [params, compareMode, splitPos, showClipping, cropMode, lutTexture, onHistogramUpdate]);

  const handleWheel = (e: React.WheelEvent) => {
    if (e.ctrlKey || e.metaKey || Math.abs(e.deltaY) > 0) {
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.1 : 0.91;
      setZoom((z) => Math.max(0.25, Math.min(6, Number((z * factor).toFixed(3)))));
    }
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (wbPickerActive && canvasRef.current && engineRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const vx = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
      const vy = Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)));
      const patch = engineRef.current.sampleSourcePatchRgb(vx, vy, params.crop, cropMode);
      if (patch) {
        const r = Math.max(0.02, patch.r);
        const g = Math.max(0.02, patch.g);
        const b = Math.max(0.02, patch.b);
        // Exact analytical inverse of Rust & WebGL2 White Balance gains
        const tRaw = (b - r) / (0.28 * Math.max(0.05, r + b));
        const tClamped = Math.max(-1, Math.min(1, tRaw));
        const avgRB = 0.5 * (r * (1 + 0.28 * tClamped) + b * (1 - 0.28 * tClamped));
        const iRaw = (g - avgRB) / Math.max(0.05, 0.16 * g + 0.08 * avgRB);
        const iClamped = Math.max(-1, Math.min(1, iRaw));
        onWbPickAbsolute(Math.round(tClamped * 100), Math.round(iClamped * 100));
      }
      return;
    }

    if (zoom > 1.02 && !cropMode) {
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

  const handleStagePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (draggingSplit && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      if (compareMode === "split-v") {
        setSplitPos(Math.max(0.05, Math.min(0.95, (e.clientX - rect.left) / Math.max(1, rect.width))));
      } else if (compareMode === "split-h") {
        setSplitPos(Math.max(0.05, Math.min(0.95, (e.clientY - rect.top) / Math.max(1, rect.height))));
      }
      return;
    }

    if (cropDragRef.current && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const dx = (e.clientX - cropDragRef.current.startX) / Math.max(1, rect.width);
      const dy = (e.clientY - cropDragRef.current.startY) / Math.max(1, rect.height);
      const { handle, orig } = cropDragRef.current;
      let { l, t, r, b } = orig;

      if (handle === "move") {
        const w = r - l;
        const h = b - t;
        l = Math.max(0, Math.min(1 - w, l + dx));
        t = Math.max(0, Math.min(1 - h, t + dy));
        r = l + w;
        b = t + h;
      } else {
        if (handle.includes("w")) l = Math.max(0, Math.min(r - MIN_CROP_SPAN, orig.l + dx));
        if (handle.includes("e")) r = Math.min(1, Math.max(l + MIN_CROP_SPAN, orig.r + dx));
        if (handle.includes("n")) t = Math.max(0, Math.min(b - MIN_CROP_SPAN, orig.t + dy));
        if (handle.includes("s")) b = Math.min(1, Math.max(t + MIN_CROP_SPAN, orig.b + dy));
      }
      onCropRectChange(
        Number(l.toFixed(4)),
        Number(t.toFixed(4)),
        Number(r.toFixed(4)),
        Number(b.toFixed(4)),
        false,
      );
      return;
    }

    if (maskDragRef.current && activeMask && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
      const ny = Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)));
      const shape = activeMask.shape;
      if (shape.type === "linear_gradient") {
        if (maskDragRef.current === "lin-start") {
          onUpdateMask({ ...activeMask, shape: { ...shape, start_x: nx, start_y: ny } });
        } else if (maskDragRef.current === "lin-end") {
          onUpdateMask({ ...activeMask, shape: { ...shape, end_x: nx, end_y: ny } });
        }
      } else if (shape.type === "radial_gradient") {
        if (maskDragRef.current === "rad-center") {
          onUpdateMask({ ...activeMask, shape: { ...shape, center_x: nx, center_y: ny } });
        } else if (maskDragRef.current === "rad-rx") {
          onUpdateMask({
            ...activeMask,
            shape: { ...shape, radius_x: Math.max(0.05, Math.min(0.95, Math.abs(nx - shape.center_x))) },
          });
        } else if (maskDragRef.current === "rad-ry") {
          onUpdateMask({
            ...activeMask,
            shape: { ...shape, radius_y: Math.max(0.05, Math.min(0.95, Math.abs(ny - shape.center_y))) },
          });
        }
      } else if (shape.type === "subject_radial") {
        if (maskDragRef.current === "rad-center") {
          onUpdateMask({ ...activeMask, shape: { ...shape, center_x: nx, center_y: ny } });
        } else if (maskDragRef.current === "rad-rx") {
          onUpdateMask({
            ...activeMask,
            shape: { ...shape, radius: Math.max(0.08, Math.min(0.85, Math.hypot(nx - shape.center_x, ny - shape.center_y))) },
          });
        }
      } else if (shape.type === "sky_auto" && maskDragRef.current === "sky-horizon") {
        onUpdateMask({
          ...activeMask,
          shape: { ...shape, horizon_y: Math.max(0.1, Math.min(0.9, ny)) },
        });
      }
    }
  };

  const handleStagePointerUp = () => {
    setDraggingSplit(false);
    setPanning(false);
    if (cropDragRef.current) {
      cropDragRef.current = null;
      onCropRectChange(params.crop.left, params.crop.top, params.crop.right, params.crop.bottom, true);
    }
    maskDragRef.current = null;
  };

  const startCropDrag = (handle: CropHandle, e: React.PointerEvent) => {
    e.stopPropagation();
    cropDragRef.current = {
      handle,
      startX: e.clientX,
      startY: e.clientY,
      orig: {
        l: params.crop.left,
        t: params.crop.top,
        r: params.crop.right,
        b: params.crop.bottom,
      },
    };
  };

  const resetView = () => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  };

  // True aspect-aware output dimensions (fixes cropped/rotated aspect distortion!)
  const outDims = computeCroppedDimensions(imgSize.w, imgSize.h, params.crop, cropMode);
  const aspectRatio = outDims.width / Math.max(1, outDims.height);
  const rotAspect = outDims.rotW / Math.max(1, outDims.rotH);

  // Compute exact centered normalized crop box for ANY photo aspect ratio (landscape, portrait, or square!)
  const applyAspectPreset = (targetRatio: number | null) => {
    if (targetRatio === null) {
      onCropRectChange(0, 0, 1, 1, true);
      return;
    }
    let wFrac = 1;
    let hFrac = 1;
    if (targetRatio < rotAspect) {
      wFrac = targetRatio / rotAspect;
    } else {
      hFrac = rotAspect / targetRatio;
    }
    const l = Number(((1 - wFrac) * 0.5).toFixed(4));
    const t = Number(((1 - hFrac) * 0.5).toFixed(4));
    onCropRectChange(l, t, Number((1 - l).toFixed(4)), Number((1 - t).toFixed(4)), true);
  };

  const cl = params.crop.left * 100;
  const ct = params.crop.top * 100;
  const cw = (params.crop.right - params.crop.left) * 100;
  const ch = (params.crop.bottom - params.crop.top) * 100;

  return (
    <div
      ref={containerRef}
      onWheel={handleWheel}
      onPointerMove={handleStagePointerMove}
      onPointerUp={handleStagePointerUp}
      className="relative flex-1 h-full flex items-center justify-center overflow-hidden"
      style={{ background: BACKDROP_COLOR[backdrop] }}
    >
      {/* WebGL2 Diagnostic Banner (never fail silently) */}
      {webglError && (
        <div
          className="absolute top-3 left-1/2 -translate-x-1/2 z-30 px-3 py-1.5 rounded-xl text-xs"
          style={{ background: "rgba(239,68,68,0.22)", color: "#FCA5A5", border: "1px solid rgba(239,68,68,0.45)" }}
        >
          WebGL2 GPU warning: {webglError}
        </div>
      )}

      {/* Top Floating Status Pill */}
      {(hoverPresetName || wbPickerActive || cropMode || compareMode !== "off") && !webglError && (
        <div className="absolute top-3 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-3 py-1 glass-pill text-xs">
          {hoverPresetName && (
            <span style={{ color: "var(--accent-text)" }}>
              Xem trước Preset: <strong>{hoverPresetName}</strong>
            </span>
          )}
          {wbPickerActive && (
            <span style={{ color: "var(--ok)" }}>
              Chấm vùng xám/trắng trung tính (5×5 nguồn gốc) để cân bằng trắng · Esc để thoát
            </span>
          )}
          {cropMode && !wbPickerActive && !hoverPresetName && (
            <span style={{ color: "var(--accent-text)" }}>
              Chế độ Cắt ảnh — Kéo 8 góc/cạnh hoặc chọn tỷ lệ bên dưới · Enter để áp dụng
            </span>
          )}
          {compareMode !== "off" && !hoverPresetName && !cropMode && !wbPickerActive && (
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
            maxHeight: "calc(100% - 88px)",
            aspectRatio: `${aspectRatio}`,
          }}
        >
          <canvas
            ref={canvasRef}
            onPointerDown={handleCanvasPointerDown}
            onPointerMove={handleCanvasPointerMove}
            onPointerUp={() => setPanning(false)}
            className="w-full h-full block rounded-sm"
            style={{
              cursor: wbPickerActive ? "crosshair" : zoom > 1.02 && !cropMode ? (panning ? "grabbing" : "grab") : "default",
            }}
          />

          {/* Interactive Split-Screen Before/After Draggable Divider */}
          {(compareMode === "split-v" || compareMode === "split-h") && !cropMode && (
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

          {/* Lightroom Interactive 8-Handle Draggable Crop Box */}
          {cropMode && (
            <div className="absolute inset-0 z-20 select-none">
              {/* Darkened Exterior Mask (4 bands around active crop box) */}
              <div className="absolute left-0 right-0 top-0 pointer-events-none" style={{ height: `${ct}%`, background: "rgba(0,0,0,0.58)" }} />
              <div className="absolute left-0 right-0 bottom-0 pointer-events-none" style={{ top: `${ct + ch}%`, background: "rgba(0,0,0,0.58)" }} />
              <div className="absolute left-0 pointer-events-none" style={{ top: `${ct}%`, height: `${ch}%`, width: `${cl}%`, background: "rgba(0,0,0,0.58)" }} />
              <div className="absolute right-0 pointer-events-none" style={{ top: `${ct}%`, height: `${ch}%`, left: `${cl + cw}%`, background: "rgba(0,0,0,0.58)" }} />

              {/* Draggable Crop Box */}
              <div
                onPointerDown={(e) => startCropDrag("move", e)}
                className="absolute cursor-move"
                style={{
                  left: `${cl}%`,
                  top: `${ct}%`,
                  width: `${cw}%`,
                  height: `${ch}%`,
                  border: "1.5px solid rgba(255,255,255,0.92)",
                }}
              >
                {/* Rule-of-Thirds Grid Inside Crop Box */}
                <svg className="w-full h-full pointer-events-none" viewBox="0 0 100 100" preserveAspectRatio="none">
                  <line x1="33.33" y1="0" x2="33.33" y2="100" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                  <line x1="66.66" y1="0" x2="66.66" y2="100" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                  <line x1="0" y1="33.33" x2="100" y2="33.33" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                  <line x1="0" y1="66.66" x2="100" y2="66.66" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                </svg>

                {/* 4 Corner Handles */}
                {(
                  [
                    ["nw", "-top-1.5 -left-1.5 cursor-nwse-resize"],
                    ["ne", "-top-1.5 -right-1.5 cursor-nesw-resize"],
                    ["sw", "-bottom-1.5 -left-1.5 cursor-nesw-resize"],
                    ["se", "-bottom-1.5 -right-1.5 cursor-nwse-resize"],
                  ] as const
                ).map(([h, cls]) => (
                  <div
                    key={h}
                    onPointerDown={(e) => startCropDrag(h, e)}
                    className={`absolute w-3.5 h-3.5 rounded-sm ${cls}`}
                    style={{ background: "var(--accent)", border: "1.5px solid #FFFFFF" }}
                  />
                ))}

                {/* 4 Edge Handles */}
                {(
                  [
                    ["n", "-top-1 left-1/2 -translate-x-1/2 w-7 h-2 cursor-ns-resize"],
                    ["s", "-bottom-1 left-1/2 -translate-x-1/2 w-7 h-2 cursor-ns-resize"],
                    ["w", "-left-1 top-1/2 -translate-y-1/2 w-2 h-7 cursor-ew-resize"],
                    ["e", "-right-1 top-1/2 -translate-y-1/2 w-2 h-7 cursor-ew-resize"],
                  ] as const
                ).map(([h, cls]) => (
                  <div
                    key={h}
                    onPointerDown={(e) => startCropDrag(h, e)}
                    className={`absolute rounded-full ${cls}`}
                    style={{ background: "#FFFFFF", border: "1px solid var(--accent)" }}
                  />
                ))}
              </div>
            </div>
          )}

          {/* Interactive Local Mask Overlay Pins (Linear / Radial / Subject / Sky Horizon) */}
          {!cropMode && !wbPickerActive && activeMask && activeMask.enabled && (
            <div className="absolute inset-0 z-10 pointer-events-none">
              {activeMask.shape.type === "linear_gradient" && (
                <>
                  <svg className="w-full h-full" viewBox="0 0 100 100" preserveAspectRatio="none">
                    <line
                      x1={activeMask.shape.start_x * 100}
                      y1={activeMask.shape.start_y * 100}
                      x2={activeMask.shape.end_x * 100}
                      y2={activeMask.shape.end_y * 100}
                      stroke="rgba(244,63,94,0.85)"
                      strokeDasharray="2 2"
                      strokeWidth="0.45"
                    />
                  </svg>
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "lin-start";
                    }}
                    title="Kéo điểm bắt đầu Linear Mask (100%)"
                    className="absolute w-3.5 h-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-grab"
                    style={{
                      left: `${activeMask.shape.start_x * 100}%`,
                      top: `${activeMask.shape.start_y * 100}%`,
                      background: "var(--accent)",
                      border: "2px solid #FFFFFF",
                    }}
                  />
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "lin-end";
                    }}
                    title="Kéo điểm kết thúc Linear Mask (0%)"
                    className="absolute w-3.5 h-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-grab"
                    style={{
                      left: `${activeMask.shape.end_x * 100}%`,
                      top: `${activeMask.shape.end_y * 100}%`,
                      background: "rgba(15,17,22,0.8)",
                      border: "2px solid #FFFFFF",
                    }}
                  />
                </>
              )}

              {activeMask.shape.type === "radial_gradient" && (
                <>
                  <svg className="w-full h-full" viewBox="0 0 100 100" preserveAspectRatio="none">
                    <ellipse
                      cx={activeMask.shape.center_x * 100}
                      cy={activeMask.shape.center_y * 100}
                      rx={activeMask.shape.radius_x * 100}
                      ry={activeMask.shape.radius_y * 100}
                      fill="none"
                      stroke="rgba(244,63,94,0.82)"
                      strokeDasharray="2 2"
                      strokeWidth="0.45"
                    />
                  </svg>
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "rad-center";
                    }}
                    title="Kéo tâm Radial Mask"
                    className="absolute w-3.5 h-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-move"
                    style={{
                      left: `${activeMask.shape.center_x * 100}%`,
                      top: `${activeMask.shape.center_y * 100}%`,
                      background: "var(--accent)",
                      border: "2px solid #FFFFFF",
                    }}
                  />
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "rad-rx";
                    }}
                    title="Kéo bán kính ngang"
                    className="absolute w-2.5 h-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-ew-resize"
                    style={{
                      left: `${Math.min(98, (activeMask.shape.center_x + activeMask.shape.radius_x) * 100)}%`,
                      top: `${activeMask.shape.center_y * 100}%`,
                      background: "#FFFFFF",
                      border: "1.5px solid var(--accent)",
                    }}
                  />
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "rad-ry";
                    }}
                    title="Kéo bán kính dọc"
                    className="absolute w-2.5 h-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-ns-resize"
                    style={{
                      left: `${activeMask.shape.center_x * 100}%`,
                      top: `${Math.min(98, (activeMask.shape.center_y + activeMask.shape.radius_y) * 100)}%`,
                      background: "#FFFFFF",
                      border: "1.5px solid var(--accent)",
                    }}
                  />
                </>
              )}

              {activeMask.shape.type === "subject_radial" && (
                <>
                  <svg className="w-full h-full" viewBox="0 0 100 100" preserveAspectRatio="none">
                    <ellipse
                      cx={activeMask.shape.center_x * 100}
                      cy={activeMask.shape.center_y * 100}
                      rx={activeMask.shape.radius * 100}
                      ry={activeMask.shape.radius * 120}
                      fill="none"
                      stroke="rgba(52,211,153,0.82)"
                      strokeDasharray="2 2"
                      strokeWidth="0.45"
                    />
                  </svg>
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "rad-center";
                    }}
                    title="Kéo tâm Subject Mask"
                    className="absolute w-3.5 h-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-move"
                    style={{
                      left: `${activeMask.shape.center_x * 100}%`,
                      top: `${activeMask.shape.center_y * 100}%`,
                      background: "var(--ok)",
                      border: "2px solid #FFFFFF",
                    }}
                  />
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      maskDragRef.current = "rad-rx";
                    }}
                    title="Kéo kích thước vùng Subject"
                    className="absolute w-2.5 h-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-ew-resize"
                    style={{
                      left: `${Math.min(98, (activeMask.shape.center_x + activeMask.shape.radius) * 100)}%`,
                      top: `${activeMask.shape.center_y * 100}%`,
                      background: "#FFFFFF",
                      border: "1.5px solid var(--ok)",
                    }}
                  />
                </>
              )}

              {activeMask.shape.type === "sky_auto" && (
                <div
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    maskDragRef.current = "sky-horizon";
                  }}
                  title="Kéo đường chân trời AI Sky Mask"
                  className="absolute left-0 right-0 h-4 -translate-y-1/2 flex items-center justify-center pointer-events-auto cursor-ns-resize"
                  style={{ top: `${activeMask.shape.horizon_y * 100}%` }}
                >
                  <div className="w-full h-px" style={{ background: "rgba(56,189,248,0.85)" }} />
                  <span
                    className="absolute px-2 py-0.5 rounded-full text-[9px] font-mono-num"
                    style={{ background: "rgba(15,17,22,0.82)", color: "#38BDF8", border: "1px solid rgba(56,189,248,0.6)" }}
                  >
                    Sky Horizon {Math.round(activeMask.shape.horizon_y * 100)}%
                  </span>
                </div>
              )}
            </div>
          )}

          {/* Optional Rule-of-Thirds Overlay outside Crop Mode */}
          {showGrid && !cropMode && (
            <div className="absolute inset-0 pointer-events-none">
              <svg className="w-full h-full" viewBox="0 0 100 100" preserveAspectRatio="none">
                <line x1="33.33" y1="0" x2="33.33" y2="100" stroke="rgba(255,255,255,0.42)" strokeWidth="0.35" />
                <line x1="66.66" y1="0" x2="66.66" y2="100" stroke="rgba(255,255,255,0.42)" strokeWidth="0.35" />
                <line x1="0" y1="33.33" x2="100" y2="33.33" stroke="rgba(255,255,255,0.42)" strokeWidth="0.35" />
                <line x1="0" y1="66.66" x2="100" y2="66.66" stroke="rgba(255,255,255,0.42)" strokeWidth="0.35" />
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

      {/* Aspect-Aware Interactive Crop Bar when Crop Mode is active */}
      {cropMode && (
        <div className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex items-center gap-1.5 px-3 py-1.5 glass-pill text-xs">
          <span className="text-[11px] mr-0.5" style={{ color: "var(--ink-2)" }}>Tỷ lệ:</span>
          {(
            [
              ["Full", null],
              ["1:1", 1],
              ["4:5 IG", 4 / 5],
              ["3:2", 3 / 2],
              ["16:9", 16 / 9],
              ["9:16", 9 / 16],
            ] as const
          ).map(([label, ratio]) => (
            <button
              key={label}
              type="button"
              onClick={() => applyAspectPreset(ratio)}
              className="px-2 py-0.5 rounded-full text-[11px] cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            >
              {label}
            </button>
          ))}
          <button
            type="button"
            onClick={onToggleCropMode}
            className="flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer ml-1"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            <Check className="w-3 h-3" /> Xong
          </button>
        </div>
      )}

      {/* Floating Liquid Glass Bottom Transport Pill */}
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
