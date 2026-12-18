// language: TypeScript, file: src/components/ColorWheelsEditor.tsx, target: React 19
import React, { useRef, useState } from "react";
import type { ColorGrading, ColorWheel } from "../types/photo";

interface Props {
  grading: ColorGrading;
  onChange: (next: ColorGrading) => void;
}

const SingleWheel: React.FC<{
  title: string;
  wheel: ColorWheel;
  onChange: (next: ColorWheel) => void;
}> = ({ title, wheel, onChange }) => {
  const wheelRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);

  const updateFromPointer = (clientX: number, clientY: number) => {
    const rect = wheelRef.current?.getBoundingClientRect();
    if (!rect) return;
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = clientX - cx;
    const dy = clientY - cy;
    const radius = rect.width / 2 - 4;
    const dist = Math.min(radius, Math.hypot(dx, dy));
    const sat = Math.round((dist / radius) * 100);
    const angle = (Math.atan2(dy, dx) * 180) / Math.PI;
    const hue = Math.round((angle + 360) % 360);
    onChange({ ...wheel, hue, saturation: sat });
  };

  const rad = (wheel.hue * Math.PI) / 180;
  const normR = (wheel.saturation / 100) * 44;
  const puckX = 50 + Math.cos(rad) * normR;
  const puckY = 50 + Math.sin(rad) * normR;

  return (
    <div className="flex flex-col items-center gap-1.5 p-2 rounded-xl" style={{ background: "var(--well-bg)" }}>
      <div className="w-full flex items-center justify-between text-[10px]">
        <span className="font-medium" style={{ color: "var(--ink-2)" }}>{title}</span>
        <button
          type="button"
          onClick={() => onChange({ hue: 0, saturation: 0, luminance: 0 })}
          className="font-mono-num cursor-pointer"
          style={{ color: "var(--ink-3)" }}
        >
          {Math.round(wheel.hue)}° · {Math.round(wheel.saturation)}
        </button>
      </div>

      <div
        ref={wheelRef}
        onPointerDown={(e) => {
          setDragging(true);
          e.currentTarget.setPointerCapture(e.pointerId);
          updateFromPointer(e.clientX, e.clientY);
        }}
        onPointerMove={(e) => {
          if (dragging) updateFromPointer(e.clientX, e.clientY);
        }}
        onPointerUp={() => setDragging(false)}
        onDoubleClick={() => onChange({ ...wheel, hue: 0, saturation: 0 })}
        className="relative w-[96px] h-[96px] rounded-full cursor-crosshair touch-none"
        style={{
          background:
            "radial-gradient(circle, rgba(128,128,128,0.88) 0%, rgba(128,128,128,0.14) 68%, transparent 100%), conic-gradient(from 90deg, hsl(0, 95%, 54%) 0deg, hsl(60, 95%, 52%) 60deg, hsl(120, 82%, 46%) 120deg, hsl(180, 90%, 46%) 180deg, hsl(240, 95%, 58%) 240deg, hsl(300, 90%, 54%) 300deg, hsl(360, 95%, 54%) 360deg)",
          border: "1px solid var(--hairline-strong)",
        }}
      >
        {/* Center crosshair */}
        <div
          className="absolute left-1/2 top-1/2 w-1.5 h-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full"
          style={{ background: "rgba(255,255,255,0.45)" }}
        />
        {/* Active puck */}
        <div
          className="absolute w-3 h-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white pointer-events-none"
          style={{
            left: `${puckX}%`,
            top: `${puckY}%`,
            background: `hsl(${wheel.hue}, ${Math.max(25, wheel.saturation)}%, 52%)`,
          }}
        />
      </div>

      <div className="w-full space-y-0.5">
        <div className="flex justify-between text-[10px]">
          <span style={{ color: "var(--ink-3)" }}>Lum</span>
          <span className="font-mono-num" style={{ color: "var(--ink-3)" }}>{Math.round(wheel.luminance)}</span>
        </div>
        <input
          type="range"
          className="lr-slider"
          min={-100}
          max={100}
          step={1}
          value={wheel.luminance}
          onDoubleClick={() => onChange({ ...wheel, luminance: 0 })}
          onChange={(e) => onChange({ ...wheel, luminance: Number(e.target.value) })}
        />
      </div>
    </div>
  );
};

export const ColorWheelsEditor: React.FC<Props> = ({ grading, onChange }) => {
  return (
    <div className="space-y-2.5">
      <div className="grid grid-cols-2 gap-2">
        <SingleWheel
          title="Shadows"
          wheel={grading.shadows}
          onChange={(shadows) => onChange({ ...grading, shadows })}
        />
        <SingleWheel
          title="Midtones"
          wheel={grading.midtones}
          onChange={(midtones) => onChange({ ...grading, midtones })}
        />
        <SingleWheel
          title="Highlights"
          wheel={grading.highlights}
          onChange={(highlights) => onChange({ ...grading, highlights })}
        />
        <SingleWheel
          title="Global"
          wheel={grading.global}
          onChange={(global) => onChange({ ...grading, global })}
        />
      </div>

      <div className="space-y-1.5 pt-1">
        <div className="flex justify-between text-[11px]">
          <span style={{ color: "var(--ink-2)" }}>Blending</span>
          <span className="font-mono-num" style={{ color: "var(--ink-3)" }}>{Math.round(grading.blending)}</span>
        </div>
        <input
          type="range"
          className="lr-slider"
          min={0}
          max={100}
          value={grading.blending}
          onDoubleClick={() => onChange({ ...grading, blending: 50 })}
          onChange={(e) => onChange({ ...grading, blending: Number(e.target.value) })}
        />

        <div className="flex justify-between text-[11px]">
          <span style={{ color: "var(--ink-2)" }}>Balance</span>
          <span className="font-mono-num" style={{ color: "var(--ink-3)" }}>{Math.round(grading.balance)}</span>
        </div>
        <input
          type="range"
          className="lr-slider"
          min={-100}
          max={100}
          value={grading.balance}
          onDoubleClick={() => onChange({ ...grading, balance: 0 })}
          onChange={(e) => onChange({ ...grading, balance: Number(e.target.value) })}
        />
      </div>
    </div>
  );
};
