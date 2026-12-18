// language: TypeScript, file: src/components/ToneCurveEditor.tsx, target: React 19
import React, { useMemo, useRef, useState } from "react";
import type { CurvePoint, ToneCurve } from "../types/photo";
import { compileEffectiveChannelLut } from "../engine/webglPipeline";

type Channel = "rgb" | "red" | "green" | "blue";

interface Props {
  curve: ToneCurve;
  onChange: (next: ToneCurve) => void;
}

const CHANNEL_STYLE: Record<Channel, { label: string; stroke: string }> = {
  rgb: { label: "RGB", stroke: "var(--ink-1)" },
  red: { label: "R", stroke: "#EF4444" },
  green: { label: "G", stroke: "#22C55E" },
  blue: { label: "B", stroke: "#3B82F6" },
};

const CURVE_PRESETS: Array<{ name: string; pts: CurvePoint[] }> = [
  { name: "Linear", pts: [{ x: 0, y: 0 }, { x: 255, y: 255 }] },
  { name: "Medium S", pts: [{ x: 0, y: 0 }, { x: 64, y: 52 }, { x: 192, y: 206 }, { x: 255, y: 255 }] },
  { name: "Strong S", pts: [{ x: 0, y: 0 }, { x: 58, y: 40 }, { x: 196, y: 218 }, { x: 255, y: 255 }] },
  { name: "Matte Film", pts: [{ x: 0, y: 24 }, { x: 58, y: 54 }, { x: 196, y: 204 }, { x: 255, y: 240 }] },
  { name: "Fade Soft", pts: [{ x: 0, y: 32 }, { x: 128, y: 132 }, { x: 255, y: 235 }] },
];

export const ToneCurveEditor: React.FC<Props> = ({ curve, onChange }) => {
  const [channel, setChannel] = useState<Channel>("rgb");
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);

  const size = 220;
  const pts = useMemo(() => [...curve[channel]].sort((a, b) => a.x - b.x), [curve, channel]);

  const toSvg = (p: CurvePoint) => ({
    cx: (p.x / 255) * size,
    cy: size - (p.y / 255) * size,
  });

  const updateChannel = (nextPts: CurvePoint[]) => {
    const sorted = [...nextPts].sort((a, b) => a.x - b.x);
    onChange({ ...curve, [channel]: sorted });
  };

  const clientToPoint = (clientX: number, clientY: number): CurvePoint => {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect) return { x: 128, y: 128 };
    const nx = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    const ny = Math.max(0, Math.min(1, 1 - (clientY - rect.top) / rect.height));
    return { x: Math.round(nx * 255), y: Math.round(ny * 255) };
  };

  const handleSvgPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    const p = clientToPoint(e.clientX, e.clientY);
    const hitIdx = pts.findIndex((pt) => Math.hypot(pt.x - p.x, pt.y - p.y) < 18);
    if (hitIdx >= 0) {
      setDragIdx(hitIdx);
      (e.currentTarget as Element).setPointerCapture(e.pointerId);
      return;
    }
    const added = [...pts, p].sort((a, b) => a.x - b.x);
    const newIdx = added.findIndex((pt) => pt.x === p.x && pt.y === p.y);
    updateChannel(added);
    setDragIdx(newIdx);
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (dragIdx === null) return;
    const p = clientToPoint(e.clientX, e.clientY);
    const copy = [...pts];
    if (dragIdx === 0) {
      copy[0] = { x: 0, y: p.y };
    } else if (dragIdx === copy.length - 1) {
      copy[copy.length - 1] = { x: 255, y: p.y };
    } else {
      const minX = copy[dragIdx - 1].x + 4;
      const maxX = copy[dragIdx + 1].x - 4;
      copy[dragIdx] = { x: Math.max(minX, Math.min(maxX, p.x)), y: p.y };
    }
    updateChannel(copy);
  };

  const handlePointerUp = () => setDragIdx(null);

  const removePoint = (idx: number) => {
    if (idx === 0 || idx === pts.length - 1 || pts.length <= 2) return;
    updateChannel(pts.filter((_, i) => i !== idx));
  };

  // Sample exact Fritsch-Carlson monotone Hermite spline + parametric shifts (matches GPU & Rust!)
  const pathD = useMemo(() => {
    const lut = compileEffectiveChannelLut(curve, channel);
    const segs: string[] = [];
    for (let i = 0; i <= 64; i++) {
      const idx = Math.min(255, Math.round((i / 64) * 255));
      const x = (idx / 255) * size;
      const y = size - lut[idx] * size;
      segs.push(`${i === 0 ? "M" : "L"} ${x.toFixed(1)} ${y.toFixed(1)}`);
    }
    return segs.join(" ");
  }, [curve, channel]);

  return (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between gap-1">
        <div className="flex items-center gap-1">
          {(["rgb", "red", "green", "blue"] as Channel[]).map((ch) => (
            <button
              key={ch}
              type="button"
              onClick={() => setChannel(ch)}
              className="px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer transition-colors"
              style={{
                background: channel === ch ? "var(--accent-soft)" : "var(--control-bg)",
                color: channel === ch ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              {CHANNEL_STYLE[ch].label}
            </button>
          ))}
        </div>
        <button
          type="button"
          onClick={() =>
            onChange({
              ...curve,
              [channel]: [{ x: 0, y: 0 }, { x: 255, y: 255 }],
              ...(channel === "rgb" ? { highlights: 0, lights: 0, darks: 0, shadows: 0 } : {}),
            })
          }
          className="text-[10px] px-1.5 py-0.5 rounded cursor-pointer"
          style={{ background: "var(--control-bg)", color: "var(--ink-3)" }}
        >
          Reset
        </button>
      </div>

      <div className="rounded-xl overflow-hidden p-1.5" style={{ background: "var(--well-bg)" }}>
        <svg
          ref={svgRef}
          viewBox={`0 0 ${size} ${size}`}
          className="w-full aspect-square block cursor-crosshair touch-none"
          onPointerDown={handleSvgPointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
        >
          {[0.25, 0.5, 0.75].map((f) => (
            <React.Fragment key={f}>
              <line x1={size * f} y1={0} x2={size * f} y2={size} stroke="rgba(148,163,184,0.16)" strokeWidth="1" />
              <line x1={0} y1={size * f} x2={size} y2={size * f} stroke="rgba(148,163,184,0.16)" strokeWidth="1" />
            </React.Fragment>
          ))}
          <line x1={0} y1={size} x2={size} y2={0} stroke="rgba(148,163,184,0.25)" strokeDasharray="3 3" strokeWidth="1" />
          <path
            d={pathD}
            fill="none"
            stroke={CHANNEL_STYLE[channel].stroke}
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          {pts.map((p, idx) => {
            const { cx, cy } = toSvg(p);
            return (
              <circle
                key={`${idx}-${p.x}`}
                cx={cx}
                cy={cy}
                r={dragIdx === idx ? 6 : 4.8}
                fill="var(--panel-bg)"
                stroke={CHANNEL_STYLE[channel].stroke}
                strokeWidth="2"
                onDoubleClick={(e) => {
                  e.stopPropagation();
                  removePoint(idx);
                }}
              />
            );
          })}
        </svg>
      </div>

      <div className="flex flex-wrap gap-1">
        {CURVE_PRESETS.map((pr) => (
          <button
            key={pr.name}
            type="button"
            onClick={() => updateChannel(pr.pts)}
            className="px-2 py-0.5 rounded text-[10px] cursor-pointer transition-colors"
            style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          >
            {pr.name}
          </button>
        ))}
      </div>

      {/* Parametric Curve Region Sliders */}
      <div className="space-y-1.5 pt-1">
        {(
          [
            ["highlights", "Highlights"],
            ["lights", "Lights"],
            ["darks", "Darks"],
            ["shadows", "Shadows"],
          ] as const
        ).map(([key, label]) => (
          <div key={key} className="space-y-0.5">
            <div className="flex justify-between text-[11px]">
              <span style={{ color: "var(--ink-2)" }}>{label}</span>
              <span className="font-mono-num" style={{ color: "var(--ink-3)" }}>
                {Math.round(curve[key])}
              </span>
            </div>
            <input
              type="range"
              className="lr-slider"
              min={-100}
              max={100}
              step={1}
              value={curve[key]}
              onDoubleClick={() => onChange({ ...curve, [key]: 0 })}
              onChange={(e) => onChange({ ...curve, [key]: Number(e.target.value) })}
            />
          </div>
        ))}
      </div>
    </div>
  );
};
