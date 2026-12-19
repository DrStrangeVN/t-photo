// language: TypeScript, file: src/components/MarkupOverlayLayer.tsx, target: React 19 + Tauri v2
import React, { useEffect, useRef } from "react";
import {
  ArrowLeftRight,
  ArrowUpRight,
  Check,
  Circle,
  Eye,
  EyeOff,
  Grid2x2,
  Hash,
  Minus,
  Square,
  Trash2,
  Type,
  X,
} from "lucide-react";
import type { AnnotationItem, AnnotationKind } from "../types/photo";

export const MARKUP_COLORS = [
  "#F43F5E",
  "#F59E0B",
  "#10B981",
  "#38BDF8",
  "#A855F7",
  "#FFFFFF",
  "#111827",
  "#EF4444",
];

export interface MarkupToolDefaults {
  kind: AnnotationKind;
  color: string;
  bg_color: string;
  stroke_width: number;
  fill_opacity: number;
  strength: number;
  font_size: number;
  double_arrow: boolean;
  text: string;
}

export type MarkupDragMode =
  | { type: "move"; id: string; startX: number; startY: number; origX1: number; origY1: number; origX2: number; origY2: number }
  | { type: "p1"; id: string }
  | { type: "p2"; id: string }
  | { type: "create"; id: string };

interface OverlayProps {
  glCanvasRef: React.RefObject<HTMLCanvasElement | null>;
  stageW: number;
  stageH: number;
  renderSeq: number;
  annotations: AnnotationItem[];
  markupMode: boolean;
  selectedId: string | null;
  onSelectId: (id: string | null) => void;
  onStartDrag: (drag: MarkupDragMode, e: React.PointerEvent) => void;
  onDeleteItem: (id: string) => void;
  hideOverlays?: boolean;
}

/**
 * Renders live 60fps BlurBox / MosaicBox redaction onto an aligned 2D canvas
 * (sampling the actual WebGL2 rendered output!) plus crisp interactive SVG
 * arrows, auto-numbered step badges, rectangles, ellipses, lines & Vietnamese text callouts.
 */
export const MarkupOverlayLayer: React.FC<OverlayProps> = ({
  glCanvasRef,
  stageW,
  stageH,
  renderSeq,
  annotations,
  markupMode,
  selectedId,
  onSelectId,
  onStartDrag,
  onDeleteItem,
  hideOverlays = false,
}) => {
  const redactCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const scratchCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const blurCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const visibleItems = hideOverlays ? [] : annotations.filter((a) => a.visible);
  const redactionItems = visibleItems.filter(
    (a) => a.kind === "blur_box" || a.kind === "mosaic_box",
  );

  // Live 2D canvas Blur & Mosaic redaction preview (samples the live WebGL2 output!)
  useEffect(() => {
    const outCanvas = redactCanvasRef.current;
    const glCanvas = glCanvasRef.current;
    if (!outCanvas || !glCanvas || redactionItems.length === 0 || stageW < 10 || stageH < 10) {
      if (outCanvas) {
        const ctx = outCanvas.getContext("2d");
        ctx?.clearRect(0, 0, outCanvas.width, outCanvas.height);
      }
      return;
    }

    const cw = Math.max(1, Math.round(stageW));
    const ch = Math.max(1, Math.round(stageH));
    if (outCanvas.width !== cw || outCanvas.height !== ch) {
      outCanvas.width = cw;
      outCanvas.height = ch;
    }
    const ctx = outCanvas.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, cw, ch);
    const shortEdge = Math.min(cw, ch);

    const drawRoundedPath = (x: number, y: number, w: number, h: number, rad: number) => {
      const r = Math.min(rad, w * 0.5, h * 0.5);
      ctx.beginPath();
      ctx.moveTo(x + r, y);
      ctx.arcTo(x + w, y, x + w, y + h, r);
      ctx.arcTo(x + w, y + h, x, y + h, r);
      ctx.arcTo(x, y + h, x, y, r);
      ctx.arcTo(x, y, x + w, y, r);
      ctx.closePath();
    };

    for (const item of redactionItems) {
      const bx = Math.min(item.x1, item.x2) * cw;
      const by = Math.min(item.y1, item.y2) * ch;
      const bw = Math.abs(item.x2 - item.x1) * cw;
      const bh = Math.abs(item.y2 - item.y1) * ch;
      if (bw < 3 || bh < 3) continue;
      const radiusPx = (Math.min(bw, bh) * Math.max(0, Math.min(50, item.corner_radius))) / 100;
      const alpha = Math.max(0, Math.min(1, item.opacity / 100));

      ctx.save();
      ctx.globalAlpha = alpha;
      drawRoundedPath(bx, by, bw, bh, radiusPx);
      ctx.clip();

      if (item.kind === "blur_box") {
        // ROI-only padded Gaussian blur (never blurs the full WebGL canvas outside this redaction box!)
        const blurPx = Math.max(4, Math.round((item.strength / 100) * shortEdge * 0.055));
        const pad = Math.min(48, blurPx * 2);
        const rx0 = Math.max(0, Math.floor(bx - pad));
        const ry0 = Math.max(0, Math.floor(by - pad));
        const rx1 = Math.min(cw, Math.ceil(bx + bw + pad));
        const ry1 = Math.min(ch, Math.ceil(by + bh + pad));
        const rw = Math.max(1, rx1 - rx0);
        const rh = Math.max(1, ry1 - ry0);
        const bcan = blurCanvasRef.current ?? (blurCanvasRef.current = document.createElement("canvas"));
        if (bcan.width !== rw || bcan.height !== rh) {
          bcan.width = rw;
          bcan.height = rh;
        }
        const bctx = bcan.getContext("2d");
        if (bctx) {
          bctx.clearRect(0, 0, rw, rh);
          bctx.filter = `blur(${blurPx}px)`;
          const sx = (rx0 / cw) * glCanvas.width;
          const sy = (ry0 / ch) * glCanvas.height;
          const srcW = (rw / cw) * glCanvas.width;
          const srcH = (rh / ch) * glCanvas.height;
          bctx.drawImage(glCanvas, sx, sy, srcW, srcH, 0, 0, rw, rh);
          bctx.filter = "none";
          ctx.drawImage(bcan, rx0, ry0, rw, rh);
        }
      } else {
        // Real Mosaic Pixelation via reused offscreen canvas (zero per-frame DOM canvas allocation!)
        const block = Math.max(4, Math.round((item.strength / 100) * shortEdge * 0.045));
        const sw = Math.max(1, Math.round(bw / block));
        const sh = Math.max(1, Math.round(bh / block));
        const tmp = scratchCanvasRef.current ?? (scratchCanvasRef.current = document.createElement("canvas"));
        if (tmp.width !== sw || tmp.height !== sh) {
          tmp.width = sw;
          tmp.height = sh;
        }
        const tctx = tmp.getContext("2d");
        if (tctx) {
          const sx = (bx / cw) * glCanvas.width;
          const sy = (by / ch) * glCanvas.height;
          const srcW = (bw / cw) * glCanvas.width;
          const srcH = (bh / ch) * glCanvas.height;
          tctx.clearRect(0, 0, sw, sh);
          tctx.imageSmoothingEnabled = true;
          tctx.drawImage(glCanvas, sx, sy, srcW, srcH, 0, 0, sw, sh);
          ctx.imageSmoothingEnabled = false;
          ctx.drawImage(tmp, 0, 0, sw, sh, bx, by, bw, bh);
          ctx.imageSmoothingEnabled = true;
        }
      }
      ctx.restore();
    }
  }, [glCanvasRef, stageW, stageH, renderSeq, redactionItems]);

  if (visibleItems.length === 0) return null;

  const shortEdge = Math.min(stageW, stageH);

  return (
    <>
      {redactionItems.length > 0 && (
        <canvas
          ref={redactCanvasRef}
          className="absolute inset-0 w-full h-full pointer-events-none z-[12]"
        />
      )}

      <svg
        className="absolute inset-0 w-full h-full z-[14]"
        style={{ pointerEvents: "none" }}
        viewBox={`0 0 ${stageW} ${stageH}`}
      >
        <defs>
          <filter id="tphoto-markup-shadow" x="-20%" y="-20%" width="140%" height="140%">
            <feDropShadow dx="0" dy="1.5" stdDeviation="2" floodColor="#000000" floodOpacity="0.45" />
          </filter>
        </defs>

        {visibleItems.map((item) => {
          const isSel = markupMode && selectedId === item.id;
          const x1 = item.x1 * stageW;
          const y1 = item.y1 * stageH;
          const x2 = item.x2 * stageW;
          const y2 = item.y2 * stageH;
          const bx = Math.min(x1, x2);
          const by = Math.min(y1, y2);
          const bw = Math.abs(x2 - x1);
          const bh = Math.abs(y2 - y1);
          const strokePx = Math.max(1.5, (item.stroke_width / 1000) * shortEdge * 2.2);
          const opacity = Math.max(0.05, Math.min(1, item.opacity / 100));

          const startMove = (e: React.PointerEvent) => {
            if (!markupMode) return;
            e.stopPropagation();
            onSelectId(item.id);
            onStartDrag(
              {
                type: "move",
                id: item.id,
                startX: e.clientX,
                startY: e.clientY,
                origX1: item.x1,
                origY1: item.y1,
                origX2: item.x2,
                origY2: item.y2,
              },
              e,
            );
          };

          const pointerStyle = markupMode
            ? ({ pointerEvents: "auto", cursor: "move" } as const)
            : ({ pointerEvents: "none" } as const);

          if (item.kind === "blur_box" || item.kind === "mosaic_box") {
            const rad = (Math.min(bw, bh) * Math.max(0, Math.min(50, item.corner_radius))) / 100;
            return (
              <g key={item.id} style={pointerStyle} onPointerDown={startMove}>
                <rect
                  x={bx}
                  y={by}
                  width={Math.max(4, bw)}
                  height={Math.max(4, bh)}
                  rx={rad}
                  fill="transparent"
                  stroke={isSel ? "#F43F5E" : markupMode ? "rgba(255,255,255,0.55)" : "transparent"}
                  strokeDasharray={isSel ? "5 3" : "3 3"}
                  strokeWidth={isSel ? 1.8 : 1}
                />
                {markupMode && (
                  <text
                    x={bx + 6}
                    y={by + 14}
                    fill="rgba(255,255,255,0.88)"
                    fontSize="10"
                    fontWeight="600"
                    style={{ textShadow: "0 1px 2px rgba(0,0,0,0.8)", pointerEvents: "none" }}
                  >
                    {item.kind === "blur_box" ? "BLUR" : "MOSAIC"}
                  </text>
                )}
              </g>
            );
          }

          if (item.kind === "rect") {
            const rad = (Math.min(bw, bh) * Math.max(0, Math.min(50, item.corner_radius))) / 100;
            return (
              <g key={item.id} opacity={opacity} filter="url(#tphoto-markup-shadow)" style={pointerStyle} onPointerDown={startMove}>
                <rect
                  x={bx}
                  y={by}
                  width={Math.max(4, bw)}
                  height={Math.max(4, bh)}
                  rx={rad}
                  fill={item.fill_opacity > 0.5 ? item.color : "transparent"}
                  fillOpacity={item.fill_opacity / 100}
                  stroke={item.color}
                  strokeWidth={strokePx}
                />
              </g>
            );
          }

          if (item.kind === "ellipse") {
            return (
              <g key={item.id} opacity={opacity} filter="url(#tphoto-markup-shadow)" style={pointerStyle} onPointerDown={startMove}>
                <ellipse
                  cx={(x1 + x2) * 0.5}
                  cy={(y1 + y2) * 0.5}
                  rx={Math.max(2, bw * 0.5)}
                  ry={Math.max(2, bh * 0.5)}
                  fill={item.fill_opacity > 0.5 ? item.color : "transparent"}
                  fillOpacity={item.fill_opacity / 100}
                  stroke={item.color}
                  strokeWidth={strokePx}
                />
              </g>
            );
          }

          if (item.kind === "line") {
            return (
              <g key={item.id} opacity={opacity} filter="url(#tphoto-markup-shadow)" style={pointerStyle} onPointerDown={startMove}>
                <line
                  x1={x1}
                  y1={y1}
                  x2={x2}
                  y2={y2}
                  stroke="transparent"
                  strokeWidth={Math.max(14, strokePx + 10)}
                />
                <line
                  x1={x1}
                  y1={y1}
                  x2={x2}
                  y2={y2}
                  stroke={item.color}
                  strokeWidth={strokePx}
                  strokeLinecap="round"
                />
              </g>
            );
          }

          if (item.kind === "arrow") {
            const dx = x2 - x1;
            const dy = y2 - y1;
            const len = Math.hypot(dx, dy);
            const ux = len > 0.5 ? dx / len : 1;
            const uy = len > 0.5 ? dy / len : 0;
            const px = -uy;
            const py = ux;
            const headLen = Math.min(Math.max(strokePx * 3.8, 12), Math.max(12, len * 0.45));
            const headW = headLen * 0.64;

            const buildHead = (tx: number, ty: number, dirX: number, dirY: number) => {
              const bx0 = tx - dirX * headLen;
              const by0 = ty - dirY * headLen;
              const lx = bx0 + px * headW;
              const ly = by0 + py * headW;
              const rx = bx0 - px * headW;
              const ry = by0 - py * headW;
              return `${tx.toFixed(1)},${ty.toFixed(1)} ${lx.toFixed(1)},${ly.toFixed(1)} ${rx.toFixed(1)},${ry.toFixed(1)}`;
            };

            const shaftStartX = item.double_arrow ? x1 + ux * headLen * 0.72 : x1;
            const shaftStartY = item.double_arrow ? y1 + uy * headLen * 0.72 : y1;
            const shaftEndX = x2 - ux * headLen * 0.72;
            const shaftEndY = y2 - uy * headLen * 0.72;

            return (
              <g key={item.id} opacity={opacity} filter="url(#tphoto-markup-shadow)" style={pointerStyle} onPointerDown={startMove}>
                <line
                  x1={x1}
                  y1={y1}
                  x2={x2}
                  y2={y2}
                  stroke="transparent"
                  strokeWidth={Math.max(16, strokePx + 12)}
                />
                {len > headLen * 0.6 && (
                  <line
                    x1={shaftStartX}
                    y1={shaftStartY}
                    x2={shaftEndX}
                    y2={shaftEndY}
                    stroke={item.color}
                    strokeWidth={strokePx}
                    strokeLinecap="round"
                  />
                )}
                <polygon points={buildHead(x2, y2, ux, uy)} fill={item.color} />
                {item.double_arrow && (
                  <polygon points={buildHead(x1, y1, -ux, -uy)} fill={item.color} />
                )}
              </g>
            );
          }

          if (item.kind === "step_badge") {
            const rad = Math.max(11, ((item.font_size / 100) * shortEdge) * 0.56);
            return (
              <g key={item.id} opacity={opacity} filter="url(#tphoto-markup-shadow)" style={pointerStyle} onPointerDown={startMove}>
                <circle
                  cx={x1}
                  cy={y1}
                  r={rad}
                  fill={item.color}
                  stroke={isSel ? "#FFFFFF" : "rgba(255,255,255,0.92)"}
                  strokeWidth={Math.max(1.8, rad * 0.12)}
                />
                <text
                  x={x1}
                  y={y1}
                  textAnchor="middle"
                  dominantBaseline="central"
                  fill="#FFFFFF"
                  fontSize={Math.max(11, Math.round(rad * 1.1))}
                  fontWeight="800"
                  fontFamily="-apple-system, BlinkMacSystemFont, sans-serif"
                >
                  {item.number}
                </text>
              </g>
            );
          }

          // Text Callout (UTF-8 Vietnamese)
          const fontPx = Math.max(12, Math.round((item.font_size / 100) * shortEdge * 0.85));
          const label = item.text || "Ghi chú";
          const estW = Math.max(fontPx * 2.2, label.length * fontPx * 0.56 + fontPx * 0.9);
          const estH = fontPx * 1.6;
          const hasBg = Boolean(item.bg_color && item.bg_color.trim().length > 0 && item.bg_color !== "none");
          return (
            <g key={item.id} opacity={opacity} filter="url(#tphoto-markup-shadow)" style={pointerStyle} onPointerDown={startMove}>
              {hasBg && (
                <rect
                  x={x1 - estW * 0.5}
                  y={y1 - estH * 0.5}
                  width={estW}
                  height={estH}
                  rx={Math.max(6, fontPx * 0.35)}
                  fill={item.bg_color}
                  stroke={isSel ? "#F43F5E" : "rgba(255,255,255,0.18)"}
                  strokeWidth={isSel ? 1.5 : 1}
                />
              )}
              <text
                x={x1}
                y={y1}
                textAnchor="middle"
                dominantBaseline="central"
                fill={item.color}
                fontSize={fontPx}
                fontWeight="700"
                fontFamily="-apple-system, BlinkMacSystemFont, sans-serif"
              >
                {label}
              </text>
            </g>
          );
        })}

        {/* Selection Resize Handles & Quick Delete Button */}
        {markupMode &&
          visibleItems
            .filter((it) => it.id === selectedId)
            .map((item) => {
              const x1 = item.x1 * stageW;
              const y1 = item.y1 * stageH;
              const x2 = item.x2 * stageW;
              const y2 = item.y2 * stageH;
              const isTwoPoint = item.kind !== "step_badge" && item.kind !== "text";
              const delX = isTwoPoint ? Math.max(x1, x2) + 10 : x1 + 22;
              const delY = isTwoPoint ? Math.min(y1, y2) - 10 : y1 - 22;
              return (
                <g key={`sel-${item.id}`} style={{ pointerEvents: "auto" }}>
                  {isTwoPoint && (
                    <>
                      <circle
                        cx={x1}
                        cy={y1}
                        r={5.5}
                        fill="#FFFFFF"
                        stroke="#F43F5E"
                        strokeWidth={2}
                        style={{ cursor: "grab" }}
                        onPointerDown={(e) => {
                          e.stopPropagation();
                          onStartDrag({ type: "p1", id: item.id }, e);
                        }}
                      />
                      <circle
                        cx={x2}
                        cy={y2}
                        r={5.5}
                        fill="#F43F5E"
                        stroke="#FFFFFF"
                        strokeWidth={2}
                        style={{ cursor: "grab" }}
                        onPointerDown={(e) => {
                          e.stopPropagation();
                          onStartDrag({ type: "p2", id: item.id }, e);
                        }}
                      />
                    </>
                  )}
                  <g
                    transform={`translate(${Math.min(stageW - 12, Math.max(12, delX))}, ${Math.min(stageH - 12, Math.max(12, delY))})`}
                    style={{ cursor: "pointer" }}
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteItem(item.id);
                    }}
                  >
                    <circle r={9} fill="#F43F5E" stroke="#FFFFFF" strokeWidth={1.4} />
                    <path d="M-3,-3 L3,3 M3,-3 L-3,3" stroke="#FFFFFF" strokeWidth={1.6} strokeLinecap="round" />
                  </g>
                </g>
              );
            })}
      </svg>
    </>
  );
};

interface FloatingBarProps {
  tool: MarkupToolDefaults;
  onToolChange: (next: MarkupToolDefaults) => void;
  annotations: AnnotationItem[];
  selectedItem: AnnotationItem | null;
  onUpdateSelected: (patch: Partial<AnnotationItem>, commitLabel?: string) => void;
  onToggleAllVisible: () => void;
  onClearAll: () => void;
  onClose: () => void;
}

const TOOL_BUTTONS: Array<{ kind: AnnotationKind; label: string; icon: React.ReactNode }> = [
  { kind: "arrow", label: "Mũi tên", icon: <ArrowUpRight className="w-3.5 h-3.5" /> },
  { kind: "step_badge", label: "Số 1,2,3", icon: <Hash className="w-3.5 h-3.5" /> },
  { kind: "blur_box", label: "Che mờ", icon: <EyeOff className="w-3.5 h-3.5" /> },
  { kind: "mosaic_box", label: "Mosaic", icon: <Grid2x2 className="w-3.5 h-3.5" /> },
  { kind: "rect", label: "Ô khung", icon: <Square className="w-3.5 h-3.5" /> },
  { kind: "ellipse", label: "Hình tròn", icon: <Circle className="w-3.5 h-3.5" /> },
  { kind: "line", label: "Đường kẻ", icon: <Minus className="w-3.5 h-3.5" /> },
  { kind: "text", label: "Chữ", icon: <Type className="w-3.5 h-3.5" /> },
];

export const MarkupFloatingBar: React.FC<FloatingBarProps> = ({
  tool,
  onToolChange,
  annotations,
  selectedItem,
  onUpdateSelected,
  onToggleAllVisible,
  onClearAll,
  onClose,
}) => {
  const activeKind = selectedItem ? selectedItem.kind : tool.kind;
  const activeColor = selectedItem ? selectedItem.color : tool.color;
  const activeStroke = selectedItem ? selectedItem.stroke_width : tool.stroke_width;
  const activeStrength = selectedItem ? selectedItem.strength : tool.strength;
  const activeFont = selectedItem ? selectedItem.font_size : tool.font_size;
  const activeFill = selectedItem ? selectedItem.fill_opacity : tool.fill_opacity;
  const activeDoubleArrow = selectedItem ? selectedItem.double_arrow : tool.double_arrow;
  const activeText = selectedItem ? selectedItem.text : tool.text;
  const anyVisible = annotations.some((a) => a.visible);

  const setColor = (hex: string) => {
    onToolChange({ ...tool, color: hex });
    if (selectedItem) onUpdateSelected({ color: hex }, "Đổi màu chú thích");
  };

  return (
    <div
      className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex flex-col items-center gap-1.5 max-w-[calc(100%-24px)]"
      onPointerDown={(e) => e.stopPropagation()}
    >
      {/* Secondary contextual style controls row */}
      <div className="flex flex-wrap items-center justify-center gap-2 px-3 py-1 glass-pill text-[11px]">
        {activeKind !== "blur_box" && activeKind !== "mosaic_box" && (
          <div className="flex items-center gap-1">
            {MARKUP_COLORS.map((hex) => (
              <button
                key={hex}
                type="button"
                onClick={() => setColor(hex)}
                className="w-4 h-4 rounded-full cursor-pointer transition-transform hover:scale-110"
                style={{
                  background: hex,
                  border: activeColor.toLowerCase() === hex.toLowerCase() ? "2px solid #FFFFFF" : "1px solid rgba(255,255,255,0.28)",
                  boxShadow: activeColor.toLowerCase() === hex.toLowerCase() ? "0 0 0 1.5px var(--accent)" : "none",
                }}
                title={hex}
              />
            ))}
          </div>
        )}

        {(activeKind === "blur_box" || activeKind === "mosaic_box") && (
          <label className="flex items-center gap-1.5" style={{ color: "var(--ink-2)" }}>
            {activeKind === "blur_box" ? "Độ mờ" : "Cỡ ô"}
            <input
              type="range"
              className="lr-slider w-20"
              min={15}
              max={100}
              value={Math.round(activeStrength)}
              onChange={(e) => {
                const v = Number(e.target.value);
                onToolChange({ ...tool, strength: v });
                if (selectedItem) onUpdateSelected({ strength: v });
              }}
            />
            <span className="font-mono-num w-6 text-right">{Math.round(activeStrength)}</span>
          </label>
        )}

        {(activeKind === "arrow" || activeKind === "rect" || activeKind === "ellipse" || activeKind === "line") && (
          <label className="flex items-center gap-1.5" style={{ color: "var(--ink-2)" }}>
            Nét
            <input
              type="range"
              className="lr-slider w-16"
              min={15}
              max={160}
              value={Math.round(activeStroke * 10)}
              onChange={(e) => {
                const v = Number(e.target.value) / 10;
                onToolChange({ ...tool, stroke_width: v });
                if (selectedItem) onUpdateSelected({ stroke_width: v });
              }}
            />
          </label>
        )}

        {activeKind === "arrow" && (
          <button
            type="button"
            onClick={() => {
              const next = !activeDoubleArrow;
              onToolChange({ ...tool, double_arrow: next });
              if (selectedItem) onUpdateSelected({ double_arrow: next }, "Đổi mũi tên 2 đầu");
            }}
            className="flex items-center gap-1 px-2 py-0.5 rounded-full cursor-pointer"
            style={{
              background: activeDoubleArrow ? "var(--accent-soft)" : "var(--control-bg)",
              color: activeDoubleArrow ? "var(--accent-text)" : "var(--ink-2)",
            }}
            title="Mũi tên 2 đầu"
          >
            <ArrowLeftRight className="w-3 h-3" /> 2 đầu
          </button>
        )}

        {(activeKind === "rect" || activeKind === "ellipse") && (
          <label className="flex items-center gap-1.5" style={{ color: "var(--ink-2)" }}>
            Tô nền
            <input
              type="range"
              className="lr-slider w-14"
              min={0}
              max={80}
              value={Math.round(activeFill)}
              onChange={(e) => {
                const v = Number(e.target.value);
                onToolChange({ ...tool, fill_opacity: v });
                if (selectedItem) onUpdateSelected({ fill_opacity: v });
              }}
            />
          </label>
        )}

        {(activeKind === "step_badge" || activeKind === "text") && (
          <label className="flex items-center gap-1.5" style={{ color: "var(--ink-2)" }}>
            Cỡ
            <input
              type="range"
              className="lr-slider w-16"
              min={22}
              max={120}
              value={Math.round(activeFont * 10)}
              onChange={(e) => {
                const v = Number(e.target.value) / 10;
                onToolChange({ ...tool, font_size: v });
                if (selectedItem) onUpdateSelected({ font_size: v });
              }}
            />
          </label>
        )}

        {activeKind === "text" && (
          <input
            type="text"
            value={activeText}
            onChange={(e) => {
              const v = e.target.value;
              onToolChange({ ...tool, text: v });
              if (selectedItem) onUpdateSelected({ text: v });
            }}
            placeholder="Nhập chữ tiếng Việt..."
            className="px-2 py-0.5 rounded-lg text-[11px] outline-none w-36"
            style={{
              background: "var(--control-bg)",
              color: "var(--ink-1)",
              border: "1px solid var(--hairline-strong)",
            }}
          />
        )}

        {annotations.length > 0 && (
          <>
            <button
              type="button"
              onClick={onToggleAllVisible}
              className="p-1 rounded-full cursor-pointer"
              style={{ background: "var(--control-bg)", color: anyVisible ? "var(--ink-1)" : "var(--ink-3)" }}
              title={anyVisible ? "Ẩn tạm toàn bộ chú thích" : "Hiện toàn bộ chú thích"}
            >
              {anyVisible ? <Eye className="w-3 h-3" /> : <EyeOff className="w-3 h-3" />}
            </button>
            <button
              type="button"
              onClick={onClearAll}
              className="flex items-center gap-1 px-2 py-0.5 rounded-full cursor-pointer"
              style={{ background: "rgba(239,68,68,0.18)", color: "#FCA5A5" }}
              title="Xoá hết chú thích"
            >
              <Trash2 className="w-3 h-3" /> ({annotations.length})
            </button>
          </>
        )}
      </div>

      {/* Primary Markup Tools Bar */}
      <div className="flex flex-wrap items-center justify-center gap-1 px-2.5 py-1.5 glass-pill text-xs">
        {TOOL_BUTTONS.map((btn) => {
          const active = tool.kind === btn.kind;
          return (
            <button
              key={btn.kind}
              type="button"
              onClick={() => onToolChange({ ...tool, kind: btn.kind })}
              className="flex items-center gap-1 px-2 py-1 rounded-full text-[11px] font-medium cursor-pointer transition-colors"
              style={{
                background: active ? "var(--accent-soft)" : "transparent",
                color: active ? "var(--accent-text)" : "var(--ink-2)",
              }}
              title={btn.label}
            >
              {btn.icon}
              <span>{btn.label}</span>
            </button>
          );
        })}

        <div className="w-px h-4 mx-1" style={{ background: "var(--hairline-strong)" }} />

        <button
          type="button"
          onClick={onClose}
          className="flex items-center gap-1 px-2.5 py-1 rounded-full text-[11px] font-semibold cursor-pointer"
          style={{ background: "var(--accent)", color: "#FFFFFF" }}
        >
          <Check className="w-3 h-3" /> Xong
        </button>
        <button
          type="button"
          onClick={onClose}
          className="p-1 rounded-full cursor-pointer"
          style={{ color: "var(--ink-3)" }}
          title="Đóng (Esc)"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
