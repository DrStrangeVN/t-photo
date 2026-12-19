// language: TypeScript, file: src/components/LogoOverlayLayer.tsx, target: React 19 + Tauri v2
import React, { useMemo } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Check, Grid3x3, ImagePlus, Trash2, X } from "lucide-react";
import type { BrandLogoItem, LogoAnchor, LogoBlendMode, LogoOverlayParams } from "../types/photo";

function computeLogoPositionPct(
  logo: LogoOverlayParams,
  stageW: number,
  stageH: number,
): { cxPct: number; cyPct: number; widthPx: number } {
  const shortEdge = Math.min(stageW, stageH);
  const widthPx = Math.max(20, (Math.max(4, Math.min(65, logo.scale)) / 100) * shortEdge);
  const halfWPct = ((widthPx * 0.5) / Math.max(1, stageW)) * 100;
  const halfHPct = ((widthPx * 0.35) / Math.max(1, stageH)) * 100;
  const marginPctX = ((Math.max(0, Math.min(15, logo.margin)) / 100) * shortEdge / Math.max(1, stageW)) * 100;
  const marginPctY = ((Math.max(0, Math.min(15, logo.margin)) / 100) * shortEdge / Math.max(1, stageH)) * 100;

  switch (logo.anchor) {
    case "top_left":
      return { cxPct: marginPctX + halfWPct, cyPct: marginPctY + halfHPct, widthPx };
    case "top_center":
      return { cxPct: 50, cyPct: marginPctY + halfHPct, widthPx };
    case "top_right":
      return { cxPct: 100 - marginPctX - halfWPct, cyPct: marginPctY + halfHPct, widthPx };
    case "center_left":
      return { cxPct: marginPctX + halfWPct, cyPct: 50, widthPx };
    case "center":
      return { cxPct: 50, cyPct: 50, widthPx };
    case "center_right":
      return { cxPct: 100 - marginPctX - halfWPct, cyPct: 50, widthPx };
    case "bottom_left":
      return { cxPct: marginPctX + halfWPct, cyPct: 100 - marginPctY - halfHPct, widthPx };
    case "bottom_center":
      return { cxPct: 50, cyPct: 100 - marginPctY - halfHPct, widthPx };
    case "bottom_right":
      return { cxPct: 100 - marginPctX - halfWPct, cyPct: 100 - marginPctY - halfHPct, widthPx };
    default:
      return { cxPct: logo.x * 100, cyPct: logo.y * 100, widthPx };
  }
}

function cssBlendMode(mode: string): React.CSSProperties["mixBlendMode"] {
  switch (mode) {
    case "multiply":
      return "multiply";
    case "screen":
      return "screen";
    case "soft_light":
      return "soft-light";
    default:
      return "normal";
  }
}

interface OverlayProps {
  logo: LogoOverlayParams | undefined;
  stageW: number;
  stageH: number;
  logoMode: boolean;
  hideOverlays?: boolean;
  onStartDragMove: (e: React.PointerEvent) => void;
  onStartDragScale: (e: React.PointerEvent) => void;
}

export const LogoOverlayLayer: React.FC<OverlayProps> = ({
  logo,
  stageW,
  stageH,
  logoMode,
  hideOverlays = false,
  onStartDragMove,
  onStartDragScale,
}) => {
  const srcUrl = useMemo(() => {
    if (!logo?.enabled || !logo.logo_path) return null;
    try {
      return convertFileSrc(logo.logo_path);
    } catch {
      return null;
    }
  }, [logo?.enabled, logo?.logo_path]);

  if (hideOverlays || !logo || !logo.enabled || !srcUrl) return null;

  const { cxPct, cyPct, widthPx } = computeLogoPositionPct(logo, stageW, stageH);
  const opacity = Math.max(0.05, Math.min(1, logo.opacity / 100));
  const mixBlendMode = cssBlendMode(logo.blend_mode);

  if (logo.anchor === "tile") {
    const tiles: Array<{ x: number; y: number; key: string }> = [];
    const stepX = Math.max(widthPx * 1.85, 80);
    const stepY = Math.max(widthPx * 1.45, 70);
    let row = 0;
    for (let y = stepY * 0.4; y < stageH + stepY * 0.4; y += stepY) {
      const stagger = row % 2 === 1 ? stepX * 0.5 : 0;
      for (let x = stagger + stepX * 0.25; x < stageW + stepX * 0.4; x += stepX) {
        tiles.push({ x, y, key: `${row}-${Math.round(x)}` });
      }
      row++;
    }
    return (
      <div className="absolute inset-0 overflow-hidden pointer-events-none z-[13]">
        {tiles.map((t) => (
          <img
            key={t.key}
            src={srcUrl}
            alt="Brand Watermark Tile"
            draggable={false}
            className="absolute select-none"
            style={{
              left: `${t.x}px`,
              top: `${t.y}px`,
              width: `${widthPx}px`,
              opacity,
              mixBlendMode,
              transform: `translate(-50%, -50%) rotate(${logo.rotation || -24}deg)`,
            }}
          />
        ))}
      </div>
    );
  }

  return (
    <div
      className="absolute z-[15] select-none"
      onPointerDown={logoMode ? onStartDragMove : undefined}
      style={{
        left: `${cxPct}%`,
        top: `${cyPct}%`,
        width: `${widthPx}px`,
        transform: `translate(-50%, -50%) rotate(${logo.rotation}deg)`,
        pointerEvents: logoMode ? "auto" : "none",
        cursor: logoMode ? "move" : "default",
      }}
      title={logoMode ? "Kéo để đặt vị trí Logo tự do trên ảnh" : undefined}
    >
      <img
        src={srcUrl}
        alt="Brand Logo"
        draggable={false}
        className="w-full h-auto block pointer-events-none"
        style={{ opacity, mixBlendMode }}
      />
      {logoMode && (
        <div
          className="absolute -inset-1 rounded-md pointer-events-none"
          style={{ border: "1.5px dashed rgba(244,63,94,0.9)" }}
        >
          <div
            onPointerDown={(e) => {
              e.stopPropagation();
              onStartDragScale(e);
            }}
            title="Kéo góc để phóng to / thu nhỏ Logo"
            className="absolute -bottom-1.5 -right-1.5 w-3.5 h-3.5 rounded-full pointer-events-auto cursor-nwse-resize"
            style={{ background: "var(--accent)", border: "1.5px solid #FFFFFF" }}
          />
        </div>
      )}
    </div>
  );
};

interface LogoBarProps {
  logo: LogoOverlayParams;
  savedLogos: BrandLogoItem[];
  onChange: (next: LogoOverlayParams, commitLabel?: string) => void;
  onImportLogo: () => Promise<void>;
  onDeleteSavedLogo: (id: string) => Promise<void>;
  onClose: () => void;
}

const ANCHORS: Array<{ id: LogoAnchor; label: string }> = [
  { id: "top_left", label: "↖" },
  { id: "top_center", label: "↑" },
  { id: "top_right", label: "↗" },
  { id: "center_left", label: "←" },
  { id: "center", label: "•" },
  { id: "center_right", label: "→" },
  { id: "bottom_left", label: "↙" },
  { id: "bottom_center", label: "↓" },
  { id: "bottom_right", label: "↘" },
];

export const LogoFloatingBar: React.FC<LogoBarProps> = ({
  logo,
  savedLogos,
  onChange,
  onImportLogo,
  onDeleteSavedLogo,
  onClose,
}) => {
  return (
    <div
      className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex flex-col items-center gap-1.5 max-w-[calc(100%-24px)]"
      onPointerDown={(e) => e.stopPropagation()}
    >
      {/* Saved Logo Library Strip */}
      <div className="flex items-center gap-1.5 px-3 py-1.5 glass-pill text-[11px] max-w-full overflow-x-auto">
        <button
          type="button"
          onClick={onImportLogo}
          className="flex items-center gap-1 px-2.5 py-1 rounded-full font-semibold shrink-0 cursor-pointer"
          style={{ background: "var(--accent)", color: "#FFFFFF" }}
        >
          <ImagePlus className="w-3.5 h-3.5" /> Nạp Logo PNG
        </button>

        {savedLogos.length === 0 ? (
          <span className="px-1 text-[11px]" style={{ color: "var(--ink-3)" }}>
            Chưa có Logo nào — bấm Nạp Logo PNG trong suốt để dùng cho ảnh đơn & Batch thư mục
          </span>
        ) : (
          savedLogos.map((item) => {
            const selected = logo.enabled && logo.logo_path === item.path;
            return (
              <div
                key={item.id}
                className="relative group flex items-center gap-1.5 pl-1.5 pr-2 py-0.5 rounded-full shrink-0 cursor-pointer"
                style={{
                  background: selected ? "var(--accent-soft)" : "var(--control-bg)",
                  border: selected ? "1px solid var(--accent)" : "1px solid var(--hairline)",
                }}
                onClick={() =>
                  onChange(
                    {
                      ...logo,
                      enabled: true,
                      logo_path: item.path,
                    },
                    `Đặt Logo · ${item.name}`,
                  )
                }
              >
                <img
                  src={convertFileSrc(item.path)}
                  alt={item.name}
                  className="w-5 h-5 object-contain rounded-sm"
                  style={{ background: "rgba(255,255,255,0.08)" }}
                />
                <span
                  className="max-w-[92px] truncate text-[11px]"
                  style={{ color: selected ? "var(--accent-text)" : "var(--ink-1)" }}
                >
                  {item.name}
                </span>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDeleteSavedLogo(item.id);
                  }}
                  className="opacity-0 group-hover:opacity-100 p-0.5 rounded-full cursor-pointer transition-opacity"
                  style={{ color: "#FCA5A5" }}
                  title="Xoá Logo khỏi thư viện"
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              </div>
            );
          })
        )}

        {logo.enabled && (
          <button
            type="button"
            onClick={() => onChange({ ...logo, enabled: false }, "Tắt Logo thương hiệu")}
            className="px-2 py-0.5 rounded-full text-[11px] shrink-0 cursor-pointer"
            style={{ background: "rgba(239,68,68,0.18)", color: "#FCA5A5" }}
          >
            Tắt Logo
          </button>
        )}
      </div>

      {/* Position, Scale, Opacity, Rotation, Blend Bar */}
      <div className="flex flex-wrap items-center justify-center gap-2 px-3 py-1.5 glass-pill text-[11px]">
        {/* 9 quick anchor buttons */}
        <div className="flex items-center gap-0.5">
          {ANCHORS.map((a) => (
            <button
              key={a.id}
              type="button"
              onClick={() => onChange({ ...logo, anchor: a.id }, `Vị trí Logo · ${a.id}`)}
              className="w-5 h-5 rounded text-[10px] flex items-center justify-center cursor-pointer"
              style={{
                background: logo.anchor === a.id ? "var(--accent-soft)" : "var(--control-bg)",
                color: logo.anchor === a.id ? "var(--accent-text)" : "var(--ink-2)",
              }}
              title={a.id}
            >
              {a.label}
            </button>
          ))}
          <button
            type="button"
            onClick={() =>
              onChange(
                {
                  ...logo,
                  anchor: logo.anchor === "tile" ? "bottom_right" : "tile",
                  rotation: logo.anchor === "tile" ? 0 : logo.rotation || -24,
                  opacity: logo.anchor === "tile" ? 85 : Math.min(logo.opacity, 38),
                },
                "Chế độ đóng dấu lưới Tile",
              )
            }
            className="flex items-center gap-1 px-2 h-5 rounded text-[10px] font-medium ml-1 cursor-pointer"
            style={{
              background: logo.anchor === "tile" ? "var(--accent-soft)" : "var(--control-bg)",
              color: logo.anchor === "tile" ? "var(--accent-text)" : "var(--ink-2)",
            }}
            title="Lát chéo chống sao chép toàn ảnh"
          >
            <Grid3x3 className="w-3 h-3" /> Tile
          </button>
        </div>

        <label className="flex items-center gap-1" style={{ color: "var(--ink-2)" }}>
          Cỡ
          <input
            type="range"
            className="lr-slider w-14"
            min={5}
            max={60}
            value={Math.round(logo.scale)}
            onChange={(e) => onChange({ ...logo, scale: Number(e.target.value) })}
          />
          <span className="font-mono-num w-6">{Math.round(logo.scale)}%</span>
        </label>

        <label className="flex items-center gap-1" style={{ color: "var(--ink-2)" }}>
          Mờ
          <input
            type="range"
            className="lr-slider w-14"
            min={5}
            max={100}
            value={Math.round(logo.opacity)}
            onChange={(e) => onChange({ ...logo, opacity: Number(e.target.value) })}
          />
          <span className="font-mono-num w-6">{Math.round(logo.opacity)}%</span>
        </label>

        <label className="flex items-center gap-1" style={{ color: "var(--ink-2)" }}>
          Xoay
          <input
            type="range"
            className="lr-slider w-12"
            min={-90}
            max={90}
            value={Math.round(logo.rotation)}
            onChange={(e) => onChange({ ...logo, rotation: Number(e.target.value) })}
          />
        </label>

        <select
          value={logo.blend_mode}
          onChange={(e) => onChange({ ...logo, blend_mode: e.target.value as LogoBlendMode }, "Đổi chế độ hòa trộn Logo")}
          className="px-1.5 py-0.5 rounded-full text-[10px] outline-none cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          title="Chế độ hòa trộn Logo"
        >
          <option value="normal">Normal</option>
          <option value="multiply">Multiply</option>
          <option value="screen">Screen</option>
          <option value="soft_light">Soft Light</option>
        </select>

        <button
          type="button"
          onClick={onClose}
          className="flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer"
          style={{ background: "var(--accent)", color: "#FFFFFF" }}
        >
          <Check className="w-3 h-3" /> Xong
        </button>
        <button
          type="button"
          onClick={onClose}
          className="p-0.5 rounded-full cursor-pointer"
          style={{ color: "var(--ink-3)" }}
          title="Đóng (Esc)"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
