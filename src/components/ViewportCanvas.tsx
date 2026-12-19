// language: TypeScript, file: src/components/ViewportCanvas.tsx, target: React 19 + WebGL2
import React, { useEffect, useRef, useState } from "react";
import {
  Bandage,
  Brush,
  Check,
  Columns2,
  Crop,
  Eraser,
  Eye,
  Grid3x3,
  History,
  Layers,
  Maximize2,
  PenTool,
  Pipette,
  RotateCcw,
  Rows2,
  Send,
  Sparkles,
  Stamp,
  Trash2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import type {
  AnnotationItem,
  BrandLogoItem,
  BrushStroke,
  CanvasBackdrop,
  CompareMode,
  DevelopParams,
  HealSpot,
  LocalMask,
  LogoOverlayParams,
  LutTexturePayload,
  ScopeFrame,
  SoftProofMode,
  StudioLang,
} from "../types/photo";
import { defaultLogoOverlayParams } from "../types/photo";
import { tr } from "../i18n";
import {
  type LiveHistogram,
  WebGLPhotoEngine,
  computeCroppedDimensions,
} from "../engine/webglPipeline";
import { api } from "../engine/tauriApi";
import {
  MarkupFloatingBar,
  MarkupOverlayLayer,
  type MarkupDragMode,
  type MarkupToolDefaults,
} from "./MarkupOverlayLayer";
import { LogoFloatingBar, LogoOverlayLayer } from "./LogoOverlayLayer";

interface Props {
  photoId?: string | null;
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
  healMode: boolean;
  onToggleHealMode: () => void;
  onHealSpotsChange: (spots: HealSpot[], commitLabel?: string) => void;
  quickAiOpen: boolean;
  onToggleQuickAi: () => void;
  quickAiBusy: boolean;
  quickAiModelLabel: string;
  onQuickAiSubmit: (prompt: string) => Promise<void>;
  backdrop: CanvasBackdrop;
  onBackdropChange: (b: CanvasBackdrop) => void;
  onHistogramUpdate: (h: LiveHistogram) => void;
  onScopeFrameUpdate?: (frame: ScopeFrame) => void;
  softProofMode?: SoftProofMode;
  onSoftProofModeChange?: (m: SoftProofMode) => void;
  showGamutWarning?: boolean;
  onToggleGamutWarning?: () => void;
  hdrEdr?: boolean;
  onToggleHdrEdr?: () => void;
  onStraightenDelta?: (deltaDeg: number) => void;
  lang?: StudioLang;
  onCropRectChange: (left: number, top: number, right: number, bottom: number, commit?: boolean) => void;
  hoverPresetName: string | null;
  activeMask: LocalMask | null;
  onUpdateMask: (next: LocalMask, commitLabel?: string) => void;
  showMaskOverlay: boolean;
  onToggleMaskOverlay: () => void;
  maskBrushMode: boolean;
  onToggleMaskBrushMode: () => void;
  objectRemoveMode: boolean;
  onToggleObjectRemoveMode: () => void;
  onCommitObjectRemoval: (strokes: BrushStroke[]) => Promise<void>;
  objectRemoveBusy: boolean;
  onRestoreOriginalSource?: () => Promise<void>;
  markupMode: boolean;
  onToggleMarkupMode: () => void;
  onAnnotationsChange: (items: AnnotationItem[], commitLabel?: string) => void;
  logoMode: boolean;
  onToggleLogoMode: () => void;
  savedLogos: BrandLogoItem[];
  onLogoOverlayChange: (next: LogoOverlayParams, commitLabel?: string) => void;
  onImportBrandLogo: () => Promise<void>;
  onDeleteBrandLogo: (id: string) => Promise<void>;
}

const BACKDROP_COLOR: Record<CanvasBackdrop, string> = {
  dark: "var(--canvas-dark)",
  gray: "var(--canvas-gray)",
  black: "var(--canvas-black)",
  light: "var(--canvas-light)",
};

type CropHandle = "move" | "nw" | "ne" | "sw" | "se" | "n" | "s" | "w" | "e";
type MaskHandle = "lin-start" | "lin-end" | "rad-center" | "rad-rx" | "rad-ry" | "sky-horizon";
type HealDragState = { spotId: string; part: "target" | "source" };

const MIN_CROP_SPAN = 0.08;

export const ViewportCanvas: React.FC<Props> = ({
  photoId = null,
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
  healMode,
  onToggleHealMode,
  onHealSpotsChange,
  quickAiOpen,
  onToggleQuickAi,
  quickAiBusy,
  quickAiModelLabel,
  onQuickAiSubmit,
  backdrop,
  onBackdropChange,
  onHistogramUpdate,
  onScopeFrameUpdate,
  softProofMode = "off",
  onSoftProofModeChange,
  showGamutWarning = false,
  onToggleGamutWarning,
  hdrEdr = false,
  onToggleHdrEdr,
  onStraightenDelta,
  lang = "vi",
  onCropRectChange,
  hoverPresetName,
  activeMask,
  onUpdateMask,
  showMaskOverlay,
  onToggleMaskOverlay,
  maskBrushMode,
  onToggleMaskBrushMode,
  objectRemoveMode,
  onToggleObjectRemoveMode,
  onCommitObjectRemoval,
  objectRemoveBusy,
  onRestoreOriginalSource,
  markupMode,
  onToggleMarkupMode,
  onAnnotationsChange,
  logoMode,
  onToggleLogoMode,
  savedLogos,
  onLogoOverlayChange,
  onImportBrandLogo,
  onDeleteBrandLogo,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const engineRef = useRef<WebGLPhotoEngine | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const uploadedImgRef = useRef<HTMLImageElement | null>(null);

  const [engineReady, setEngineReady] = useState(false);
  const [imageLoadedSeq, setImageLoadedSeq] = useState(0);
  const [renderSeq, setRenderSeq] = useState(0);
  const [containerSize, setContainerSize] = useState<{ w: number; h: number }>({ w: 820, h: 620 });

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
  const [loupeTile, setLoupeTile] = useState<{
    url: string;
    leftPct: number;
    topPct: number;
    widthPct: number;
    heightPct: number;
  } | null>(null);

  // Spot Healing / Clone interactive state (up to 64 spots, continuous stroke, Smart Auto-Donor + Alt+Click anchor)
  const [healRadius, setHealRadius] = useState<number>(0.036);
  const [healFeather, setHealFeather] = useState<number>(58);
  const [healOpacity, setHealOpacity] = useState<number>(100);
  const [healSeamless, setHealSeamless] = useState<boolean>(true);
  const [selectedHealId, setSelectedHealId] = useState<string | null>(null);
  const [healAnchor, setHealAnchor] = useState<{ x: number; y: number } | null>(null);
  const healDragRef = useRef<HealDragState | null>(null);
  const healStrokeRef = useRef<{
    active: boolean;
    lastX: number;
    lastY: number;
    offsetX: number;
    offsetY: number;
    spots: HealSpot[];
  } | null>(null);

  // Freehand Mask Brush & AI Object Removal Brush state
  const [brushRadius, setBrushRadius] = useState<number>(0.045);
  const [brushFeather, setBrushFeather] = useState<number>(55);
  const [brushFlow, setBrushFlow] = useState<number>(90);
  const [brushErase, setBrushErase] = useState<boolean>(false);
  const [brushAutoMask, setBrushAutoMask] = useState<boolean>(true);
  const [autoRemoveOnRelease, setAutoRemoveOnRelease] = useState<boolean>(true);
  const [removeStrokes, setRemoveStrokes] = useState<BrushStroke[]>([]);
  const removeStrokesRef = useRef<BrushStroke[]>([]);
  const activeBrushRef = useRef<{ mode: "mask" | "remove"; active: boolean } | null>(null);

  // Live Brush Ring Cursor position (normalized 0..1 on stage)
  const [brushCursor, setBrushCursor] = useState<{ x: number; y: number; visible: boolean }>({
    x: 0.5,
    y: 0.5,
    visible: false,
  });

  // Visual Markup / Annotations interactive state
  const [markupTool, setMarkupTool] = useState<MarkupToolDefaults>({
    kind: "arrow",
    color: "#F43F5E",
    bg_color: "rgba(15,17,22,0.85)",
    stroke_width: 4.5,
    fill_opacity: 0,
    strength: 72,
    font_size: 4.5,
    double_arrow: false,
    text: "Điểm nhấn",
  });
  const [selectedAnnId, setSelectedAnnId] = useState<string | null>(null);
  const markupDragRef = useRef<MarkupDragMode | null>(null);
  const annotationsRef = useRef<AnnotationItem[]>(params.annotations ?? []);
  annotationsRef.current = params.annotations ?? [];

  // Brand Logo drag / scale state
  const logoDragRef = useRef<
    | { mode: "move"; startX: number; startY: number; origX: number; origY: number }
    | { mode: "scale"; startX: number; origScale: number }
    | null
  >(null);

  useEffect(() => {
    if (!objectRemoveMode) {
      setRemoveStrokes([]);
      removeStrokesRef.current = [];
    }
  }, [objectRemoveMode, photoId]);

  useEffect(() => {
    if (!markupMode) setSelectedAnnId(null);
  }, [markupMode, photoId]);

  // Keyboard shortcuts for brush resize (`[` / `]`) & deleting selected markup/heal item (`Delete` / `Backspace`)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT")) {
        return;
      }
      if (e.key === "[" || e.key === "]") {
        const delta = e.key === "]" ? 0.008 : -0.008;
        if (healMode) {
          e.preventDefault();
          setHealRadius((r) => Math.max(0.008, Math.min(0.16, Number((r + delta).toFixed(4)))));
        } else if (objectRemoveMode || maskBrushMode) {
          e.preventDefault();
          setBrushRadius((r) => Math.max(0.008, Math.min(0.18, Number((r + delta).toFixed(4)))));
        }
      } else if ((e.key === "Backspace" || e.key === "Delete") && markupMode && selectedAnnId) {
        e.preventDefault();
        const next = annotationsRef.current.filter((a) => a.id !== selectedAnnId);
        onAnnotationsChange(next, "Xoá chú thích");
        setSelectedAnnId(null);
      } else if ((e.key === "Backspace" || e.key === "Delete") && healMode && selectedHealId) {
        e.preventDefault();
        onHealSpotsChange(
          (params.heal_spots ?? []).filter((s) => s.id !== selectedHealId),
          "Xoá điểm Spot Heal",
        );
        setSelectedHealId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    healMode,
    objectRemoveMode,
    maskBrushMode,
    markupMode,
    selectedAnnId,
    selectedHealId,
    onAnnotationsChange,
    onHealSpotsChange,
    params.heal_spots,
  ]);

  // Inline Quick AI Director prompt state
  const [quickPrompt, setQuickPrompt] = useState("");

  // Interactive Crop Drag State
  const cropDragRef = useRef<{
    handle: CropHandle;
    startX: number;
    startY: number;
    orig: { l: number; t: number; r: number; b: number };
  } | null>(null);

  // Interactive Mask Handle Drag State
  const maskDragRef = useRef<MaskHandle | null>(null);

  // Track exact container pixel dimensions via ResizeObserver (prevents WKWebView flex aspectRatio collapse!)
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width > 10 && rect.height > 10) {
        setContainerSize({ w: Math.round(rect.width), h: Math.round(rect.height) });
      }
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Init WebGL2 multi-pass FBO engine reliably on mount (canvas is ALWAYS mounted!)
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      const eng = new WebGLPhotoEngine(canvas);
      engineRef.current = eng;
      setWebglError(null);
      setEngineReady(true);
      uploadedImgRef.current = null;
      if (imgRef.current) {
        eng.setImage(imgRef.current);
        uploadedImgRef.current = imgRef.current;
      }
    } catch (err) {
      engineRef.current = null;
      setEngineReady(false);
      setWebglError(err instanceof Error ? err.message : "WebGL2 init failed");
    }
    return () => {
      if (histTimerRef.current !== null) {
        window.clearTimeout(histTimerRef.current);
        histTimerRef.current = null;
      }
      engineRef.current?.dispose();
      engineRef.current = null;
      uploadedImgRef.current = null;
      setEngineReady(false);
    };
  }, []);

  // Load source image texture whenever active photo changes
  useEffect(() => {
    if (!imageDataUrl) {
      imgRef.current = null;
      return;
    }
    let cancelled = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (cancelled) return;
      imgRef.current = img;
      setImgSize({ w: img.naturalWidth || 1200, h: img.naturalHeight || 800 });
      if (engineRef.current) {
        engineRef.current.setImage(img);
        uploadedImgRef.current = img;
        engineRef.current.setLut3D(lutTexture);
        engineRef.current.render(
          params,
          compareMode,
          splitPos,
          showClipping,
          cropMode,
          showMaskOverlay ? activeMask : null,
          softProofMode,
          showGamutWarning,
          hdrEdr,
        );
        onHistogramUpdate(engineRef.current.sampleHistogram());
        const sf = engineRef.current.getLastScopeFrame();
        if (sf && onScopeFrameUpdate) onScopeFrameUpdate(sf);
      }
      setImageLoadedSeq((s) => s + 1);
    };
    img.src = imageDataUrl;
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [imageDataUrl]);

  // Upload 3D LUT texture whenever active LUT changes or engine becomes ready
  useEffect(() => {
    if (!engineReady || !engineRef.current) return;
    engineRef.current.setLut3D(lutTexture);
  }, [engineReady, lutTexture]);

  // Re-render at 60-120fps whenever Develop params / split / clipping / cropMode / image load / engine ready change
  useEffect(() => {
    const engine = engineRef.current;
    const img = imgRef.current;
    if (!engineReady || !engine || !img) return;
    if (uploadedImgRef.current !== img) {
      engine.setImage(img);
      uploadedImgRef.current = img;
    }
    engine.setLut3D(lutTexture);
    engine.setWideGamut(hdrEdr || softProofMode === "display_p3" || softProofMode === "off");
    engine.render(
      params,
      compareMode,
      splitPos,
      showClipping,
      cropMode,
      showMaskOverlay ? activeMask : null,
      softProofMode,
      showGamutWarning,
      hdrEdr,
    );
    setRenderSeq((n) => n + 1);

    if (histTimerRef.current !== null) {
      window.clearTimeout(histTimerRef.current);
    }
    histTimerRef.current = window.setTimeout(() => {
      if (engineRef.current && imgRef.current) {
        onHistogramUpdate(engineRef.current.sampleHistogram());
        const sf = engineRef.current.getLastScopeFrame();
        if (sf && onScopeFrameUpdate) onScopeFrameUpdate(sf);
      }
    }, 60);
  }, [
    engineReady,
    imageLoadedSeq,
    params,
    compareMode,
    splitPos,
    showClipping,
    cropMode,
    lutTexture,
    showMaskOverlay,
    activeMask,
    softProofMode,
    showGamutWarning,
    hdrEdr,
    onHistogramUpdate,
    onScopeFrameUpdate,
  ]);

  // macOS Trackpad Native Pinch-to-Zoom & 2-Finger Rotate Gestures (WKWebView / Safari)
  const gestureRef = useRef<{ baseZoom: number; lastRot: number }>({ baseZoom: 1, lastRot: 0 });
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onGestureStart = (ev: Event) => {
      ev.preventDefault();
      const ge = ev as Event & { rotation?: number };
      gestureRef.current = { baseZoom: zoom, lastRot: ge.rotation ?? 0 };
    };
    const onGestureChange = (ev: Event) => {
      ev.preventDefault();
      const ge = ev as Event & { scale?: number; rotation?: number };
      if (typeof ge.scale === "number" && ge.scale > 0.05) {
        setZoom(Math.max(0.25, Math.min(6, Number((gestureRef.current.baseZoom * ge.scale).toFixed(3)))));
      }
      if (typeof ge.rotation === "number" && onStraightenDelta) {
        const dRot = ge.rotation - gestureRef.current.lastRot;
        if (Math.abs(dRot) >= 0.4) {
          gestureRef.current.lastRot = ge.rotation;
          onStraightenDelta(Number((dRot * 0.5).toFixed(2)));
        }
      }
    };
    el.addEventListener("gesturestart", onGestureStart, { passive: false });
    el.addEventListener("gesturechange", onGestureChange, { passive: false });
    return () => {
      el.removeEventListener("gesturestart", onGestureStart);
      el.removeEventListener("gesturechange", onGestureChange);
    };
  }, [zoom, onStraightenDelta]);

  const handleWheel = (e: React.WheelEvent) => {
    // Shift + Trackpad scroll = Smooth Straighten Rotation (precision 0.25° steps)
    if (e.shiftKey && onStraightenDelta && Math.abs(e.deltaY) > 0) {
      e.preventDefault();
      const delta = e.deltaY > 0 ? 0.25 : -0.25;
      onStraightenDelta(delta);
      return;
    }
    if (e.ctrlKey) {
      // macOS Trackpad Pinch-to-Zoom delivers ctrlKey wheel events with fine deltaY
      e.preventDefault();
      const factor = Math.exp(-e.deltaY * 0.01);
      setZoom((z) => Math.max(0.25, Math.min(6, Number((z * factor).toFixed(3)))));
      return;
    }
    if (e.metaKey || Math.abs(e.deltaY) > 0) {
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.1 : 0.91;
      setZoom((z) => Math.max(0.25, Math.min(6, Number((z * factor).toFixed(3)))));
    }
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!canvasRef.current) return;
    const rect = canvasRef.current.getBoundingClientRect();
    const vx = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const vy = Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)));

    if (wbPickerActive && engineRef.current) {
      const patch = engineRef.current.sampleSourcePatchRgb(vx, vy, params.crop, cropMode);
      if (patch) {
        const r = Math.max(0.02, patch.r);
        const g = Math.max(0.02, patch.g);
        const b = Math.max(0.02, patch.b);
        const tRaw = (b - r) / (0.28 * Math.max(0.05, r + b));
        const tClamped = Math.max(-1, Math.min(1, tRaw));
        const avgRB = 0.5 * (r * (1 + 0.28 * tClamped) + b * (1 - 0.28 * tClamped));
        const iRaw = (g - avgRB) / Math.max(0.05, 0.16 * g + 0.08 * avgRB);
        const iClamped = Math.max(-1, Math.min(1, iRaw));
        onWbPickAbsolute(Math.round(tClamped * 100), Math.round(iClamped * 100));
      }
      return;
    }

    if (markupMode && !cropMode) {
      const existing = params.annotations ?? [];
      const newId = `ann-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 5)}`;
      const nextStepNum =
        existing
          .filter((a) => a.kind === "step_badge")
          .reduce((mx, a) => Math.max(mx, a.number), 0) + 1;
      const clampedX = Number(vx.toFixed(4));
      const clampedY = Number(vy.toFixed(4));
      const item: AnnotationItem = {
        id: newId,
        kind: markupTool.kind,
        visible: true,
        x1: clampedX,
        y1: clampedY,
        x2: clampedX,
        y2: clampedY,
        color: markupTool.color,
        bg_color: markupTool.bg_color,
        stroke_width: markupTool.stroke_width,
        fill_opacity: markupTool.fill_opacity,
        strength: markupTool.strength,
        corner_radius: markupTool.kind === "blur_box" || markupTool.kind === "mosaic_box" ? 12 : 8,
        number: nextStepNum,
        text: markupTool.text || "Điểm nhấn",
        font_size: markupTool.font_size,
        opacity: 100,
        double_arrow: markupTool.double_arrow,
      };
      const updated = [...existing, item];
      annotationsRef.current = updated;
      setSelectedAnnId(newId);
      if (markupTool.kind === "step_badge" || markupTool.kind === "text") {
        onAnnotationsChange(
          updated,
          markupTool.kind === "step_badge" ? `Đặt số thứ tự #${nextStepNum}` : "Thêm nhãn chữ",
        );
      } else {
        onAnnotationsChange(updated);
        markupDragRef.current = { type: "create", id: newId };
        e.currentTarget.setPointerCapture(e.pointerId);
      }
      return;
    }

    if (objectRemoveMode && !cropMode) {
      if (objectRemoveBusy) return;
      const stroke: BrushStroke = {
        points: [[Number(vx.toFixed(4)), Number(vy.toFixed(4))]],
        radius: brushRadius,
        feather: 20,
        flow: 100,
        erase: false,
        auto_mask: false,
      };
      const nextStrokes = [...removeStrokesRef.current, stroke];
      removeStrokesRef.current = nextStrokes;
      setRemoveStrokes(nextStrokes);
      activeBrushRef.current = { mode: "remove", active: true };
      e.currentTarget.setPointerCapture(e.pointerId);
      return;
    }

    if (maskBrushMode && !cropMode && activeMask && activeMask.shape.type === "brush_strokes") {
      const stroke: BrushStroke = {
        points: [[Number(vx.toFixed(4)), Number(vy.toFixed(4))]],
        radius: brushRadius,
        feather: brushFeather,
        flow: brushFlow,
        erase: brushErase,
        auto_mask: brushAutoMask,
      };
      onUpdateMask({
        ...activeMask,
        shape: {
          type: "brush_strokes",
          strokes: [...activeMask.shape.strokes, stroke],
        },
      });
      activeBrushRef.current = { mode: "mask", active: true };
      e.currentTarget.setPointerCapture(e.pointerId);
      return;
    }

    if (healMode && !cropMode) {
      // Option / Alt + Click sets explicit Photoshop/Lightroom Donor Sample Anchor!
      if (e.altKey) {
        setHealAnchor({ x: Number(vx.toFixed(4)), y: Number(vy.toFixed(4)) });
        return;
      }
      // Compute Smart Content-Aware Donor OR lock offset to user's Alt+Click anchor
      let sx: number;
      let sy: number;
      if (healAnchor) {
        sx = healAnchor.x;
        sy = healAnchor.y;
      } else if (engineRef.current) {
        const [autoX, autoY] = engineRef.current.findBestHealDonor(vx, vy, healRadius);
        sx = autoX;
        sy = autoY;
      } else {
        const offsetX = Math.max(0.055, healRadius * 2.4) / Math.max(0.25, aspectRatio);
        sx = vx + offsetX <= 0.95 ? vx + offsetX : Math.max(0.05, vx - offsetX);
        sy = vy;
      }
      const newSpot: HealSpot = {
        id: `heal-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 5)}`,
        x: Number(vx.toFixed(4)),
        y: Number(vy.toFixed(4)),
        source_x: Number(sx.toFixed(4)),
        source_y: Number(sy.toFixed(4)),
        radius: healRadius,
        feather: healFeather,
        opacity: healOpacity,
        heal_mode: healSeamless,
      };
      const existing = params.heal_spots ?? [];
      const nextSpots = [...existing.slice(-63), newSpot];
      onHealSpotsChange(nextSpots);
      setSelectedHealId(newSpot.id);
      healStrokeRef.current = {
        active: true,
        lastX: vx,
        lastY: vy,
        offsetX: sx - vx,
        offsetY: sy - vy,
        spots: nextSpots,
      };
      e.currentTarget.setPointerCapture(e.pointerId);
      return;
    }

    if (zoom > 1.02 && !cropMode) {
      setPanning(true);
      panStartRef.current = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y };
      e.currentTarget.setPointerCapture(e.pointerId);
    }
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (canvasRef.current && (healMode || objectRemoveMode || maskBrushMode)) {
      const rect = canvasRef.current.getBoundingClientRect();
      setBrushCursor({
        x: Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width))),
        y: Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height))),
        visible: true,
      });
    }
    // Continuous Freehand Heal / Clone Brush Drag (drops smooth overlapping spots up to 64!)
    if (healStrokeRef.current?.active && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const vx = Math.max(0.01, Math.min(0.99, (e.clientX - rect.left) / Math.max(1, rect.width)));
      const vy = Math.max(0.01, Math.min(0.99, (e.clientY - rect.top) / Math.max(1, rect.height)));
      const st = healStrokeRef.current;
      const dist = Math.hypot((vx - st.lastX) * aspectRatio, vy - st.lastY);
      const spacing = Math.max(0.01, healRadius * 0.52);
      if (dist >= spacing && st.spots.length < 64) {
        let sx: number;
        let sy: number;
        if (healAnchor || !healSeamless) {
          sx = Math.max(0.02, Math.min(0.98, vx + st.offsetX));
          sy = Math.max(0.02, Math.min(0.98, vy + st.offsetY));
        } else if (engineRef.current) {
          const [ax, ay] = engineRef.current.findBestHealDonor(vx, vy, healRadius);
          sx = ax;
          sy = ay;
        } else {
          sx = Math.max(0.02, Math.min(0.98, vx + st.offsetX));
          sy = Math.max(0.02, Math.min(0.98, vy + st.offsetY));
        }
        const spot: HealSpot = {
          id: `heal-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 5)}`,
          x: Number(vx.toFixed(4)),
          y: Number(vy.toFixed(4)),
          source_x: Number(sx.toFixed(4)),
          source_y: Number(sy.toFixed(4)),
          radius: healRadius,
          feather: healFeather,
          opacity: healOpacity,
          heal_mode: healSeamless,
        };
        st.lastX = vx;
        st.lastY = vy;
        st.spots = [...st.spots.slice(-63), spot];
        onHealSpotsChange(st.spots);
        setSelectedHealId(spot.id);
      }
      return;
    }
    if (activeBrushRef.current?.active && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const vx = Number(Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width))).toFixed(4));
      const vy = Number(Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height))).toFixed(4));
      if (activeBrushRef.current.mode === "remove") {
        const prev = removeStrokesRef.current;
        if (prev.length > 0) {
          const last = prev[prev.length - 1];
          const tail = last.points[last.points.length - 1];
          if (!tail || Math.hypot(vx - tail[0], vy - tail[1]) >= 0.004) {
            const updated = { ...last, points: [...last.points, [vx, vy] as [number, number]] };
            const nextArr = [...prev.slice(0, -1), updated];
            removeStrokesRef.current = nextArr;
            setRemoveStrokes(nextArr);
          }
        }
      } else if (activeBrushRef.current.mode === "mask" && activeMask && activeMask.shape.type === "brush_strokes") {
        const strokes = activeMask.shape.strokes;
        if (strokes.length > 0) {
          const last = strokes[strokes.length - 1];
          const tail = last.points[last.points.length - 1];
          if (!tail || Math.hypot(vx - tail[0], vy - tail[1]) >= 0.004) {
            const updated = { ...last, points: [...last.points, [vx, vy] as [number, number]] };
            onUpdateMask({
              ...activeMask,
              shape: { type: "brush_strokes", strokes: [...strokes.slice(0, -1), updated] },
            });
          }
        }
      }
      return;
    }
    if (panning) {
      setPan({
        x: panStartRef.current.px + (e.clientX - panStartRef.current.x),
        y: panStartRef.current.py + (e.clientY - panStartRef.current.y),
      });
    }
  };

  const handleStagePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (markupDragRef.current && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const nx = Number(Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width))).toFixed(4));
      const ny = Number(Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height))).toFixed(4));
      const drag = markupDragRef.current;
      const updated = annotationsRef.current.map((a) => {
        if (a.id !== drag.id) return a;
        if (drag.type === "create" || drag.type === "p2") {
          return { ...a, x2: nx, y2: ny };
        }
        if (drag.type === "p1") {
          return { ...a, x1: nx, y1: ny };
        }
        const dx = (e.clientX - drag.startX) / Math.max(1, rect.width);
        const dy = (e.clientY - drag.startY) / Math.max(1, rect.height);
        return {
          ...a,
          x1: Number(Math.max(0, Math.min(1, drag.origX1 + dx)).toFixed(4)),
          y1: Number(Math.max(0, Math.min(1, drag.origY1 + dy)).toFixed(4)),
          x2: Number(Math.max(0, Math.min(1, drag.origX2 + dx)).toFixed(4)),
          y2: Number(Math.max(0, Math.min(1, drag.origY2 + dy)).toFixed(4)),
        };
      });
      annotationsRef.current = updated;
      onAnnotationsChange(updated);
      return;
    }

    if (logoDragRef.current && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const curLogo = params.logo_overlay ?? defaultLogoOverlayParams();
      if (logoDragRef.current.mode === "move") {
        const dx = (e.clientX - logoDragRef.current.startX) / Math.max(1, rect.width);
        const dy = (e.clientY - logoDragRef.current.startY) / Math.max(1, rect.height);
        onLogoOverlayChange({
          ...curLogo,
          anchor: "custom",
          x: Number(Math.max(0.04, Math.min(0.96, logoDragRef.current.origX + dx)).toFixed(4)),
          y: Number(Math.max(0.04, Math.min(0.96, logoDragRef.current.origY + dy)).toFixed(4)),
        });
      } else {
        const dxPct = ((e.clientX - logoDragRef.current.startX) / Math.max(80, Math.min(rect.width, rect.height))) * 140;
        const nextScale = Math.max(5, Math.min(60, Math.round(logoDragRef.current.origScale + dxPct)));
        onLogoOverlayChange({ ...curLogo, scale: nextScale });
      }
      return;
    }

    if (draggingSplit && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      if (compareMode === "split-v") {
        setSplitPos(Math.max(0.05, Math.min(0.95, (e.clientX - rect.left) / Math.max(1, rect.width))));
      } else if (compareMode === "split-h") {
        setSplitPos(Math.max(0.05, Math.min(0.95, (e.clientY - rect.top) / Math.max(1, rect.height))));
      }
      return;
    }

    if (healDragRef.current && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const nx = Number(Math.max(0.01, Math.min(0.99, (e.clientX - rect.left) / Math.max(1, rect.width))).toFixed(4));
      const ny = Number(Math.max(0.01, Math.min(0.99, (e.clientY - rect.top) / Math.max(1, rect.height))).toFixed(4));
      const { spotId, part } = healDragRef.current;
      const updated = (params.heal_spots ?? []).map((s) =>
        s.id === spotId
          ? part === "target"
            ? { ...s, x: nx, y: ny }
            : { ...s, source_x: nx, source_y: ny }
          : s,
      );
      onHealSpotsChange(updated);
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
    if (healStrokeRef.current?.active) {
      const finishedSpots = healStrokeRef.current.spots;
      healStrokeRef.current = null;
      onHealSpotsChange(
        finishedSpots,
        healSeamless ? "Spot Heal · Xoá khuyết điểm" : "Clone Stamp · Sao chép vùng",
      );
    }
    if (markupDragRef.current) {
      const drag = markupDragRef.current;
      markupDragRef.current = null;
      let finalList = annotationsRef.current;
      // Drop accidental micro-clicks (<1% drag) when creating two-point shapes
      if (drag.type === "create") {
        const created = finalList.find((a) => a.id === drag.id);
        if (created && Math.hypot(created.x2 - created.x1, created.y2 - created.y1) < 0.015) {
          finalList = finalList.filter((a) => a.id !== drag.id);
          setSelectedAnnId(null);
        }
      }
      onAnnotationsChange(finalList, "Cập nhật chú thích Markup");
    }
    if (logoDragRef.current) {
      logoDragRef.current = null;
      onLogoOverlayChange(params.logo_overlay ?? defaultLogoOverlayParams(), "Di chuyển / đổi cỡ Logo");
    }
    if (activeBrushRef.current?.active) {
      const finishedMode = activeBrushRef.current.mode;
      activeBrushRef.current = null;
      if (finishedMode === "mask" && activeMask) {
        onUpdateMask(activeMask, brushErase ? "Tẩy Brush Mask" : "Vẽ Brush Mask");
      } else if (finishedMode === "remove" && autoRemoveOnRelease && removeStrokesRef.current.length > 0) {
        const toRun = [...removeStrokesRef.current];
        removeStrokesRef.current = [];
        setRemoveStrokes([]);
        void onCommitObjectRemoval(toRun);
      }
    }
    if (cropDragRef.current) {
      cropDragRef.current = null;
      onCropRectChange(params.crop.left, params.crop.top, params.crop.right, params.crop.bottom, true);
    }
    if (healDragRef.current) {
      healDragRef.current = null;
      onHealSpotsChange(params.heal_spots ?? [], "Chỉnh vị trí Spot Heal");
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

  // True aspect-aware output dimensions + exact pixel stage fitting via ResizeObserver
  const outDims = computeCroppedDimensions(imgSize.w, imgSize.h, params.crop, cropMode);
  const aspectRatio = outDims.width / Math.max(1, outDims.height);
  const rotAspect = outDims.rotW / Math.max(1, outDims.rotH);

  const availW = Math.max(160, containerSize.w - 48);
  const availH = Math.max(160, containerSize.h - (quickAiOpen ? 148 : 96));
  let stageW = availW;
  let stageH = stageW / Math.max(0.05, aspectRatio);
  if (stageH > availH) {
    stageH = availH;
    stageW = stageH * aspectRatio;
  }
  stageW = Math.max(80, Math.round(stageW));
  stageH = Math.max(80, Math.round(stageH));

  // 1:1 / 2:1 / 4:1 Full-Res Tiled Loupe: fetch native full-res crop tile after zoom >= 1.5 settles
  useEffect(() => {
    setLoupeTile(null);
    if (
      !photoId ||
      zoom < 1.5 ||
      panning ||
      cropMode ||
      healMode ||
      maskBrushMode ||
      objectRemoveMode ||
      markupMode ||
      logoMode ||
      wbPickerActive ||
      compareMode !== "off" ||
      hoverPresetName
    ) {
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      const scaledW = Math.max(1, stageW * zoom);
      const scaledH = Math.max(1, stageH * zoom);
      const halfViewW = containerSize.w * 0.5;
      const halfViewH = containerSize.h * 0.5;
      const cx = 0.5 - pan.x / scaledW;
      const cy = 0.5 - pan.y / scaledH;
      const nw = Math.min(1, (halfViewW * 2) / scaledW);
      const nh = Math.min(1, (halfViewH * 2) / scaledH);
      const nx = Math.max(0, Math.min(1 - nw, cx - nw * 0.5));
      const ny = Math.max(0, Math.min(1 - nh, cy - nh * 0.5));
      if (nw >= 0.98 && nh >= 0.98) return;
      api
        .getPhotoLoupeTile(photoId, nx, ny, nw, nh, params, 1400)
        .then((res) => {
          if (cancelled) return;
          setLoupeTile({
            url: res.data_url,
            leftPct: nx * 100,
            topPct: ny * 100,
            widthPct: nw * 100,
            heightPct: nh * 100,
          });
        })
        .catch(() => {});
    }, 280);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    photoId,
    zoom,
    pan.x,
    pan.y,
    stageW,
    stageH,
    containerSize.w,
    containerSize.h,
    panning,
    cropMode,
    healMode,
    maskBrushMode,
    objectRemoveMode,
    markupMode,
    logoMode,
    wbPickerActive,
    compareMode,
    hoverPresetName,
    params,
  ]);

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
  const healSpots = params.heal_spots ?? [];
  const annotations = params.annotations ?? [];
  const logoOverlay = params.logo_overlay ?? defaultLogoOverlayParams();
  const selectedAnnotation = annotations.find((a) => a.id === selectedAnnId) ?? null;

  const submitQuickAi = async () => {
    const q = quickPrompt.trim();
    if (!q || quickAiBusy) return;
    await onQuickAiSubmit(q);
    setQuickPrompt("");
  };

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

      {/* Inline Quick AI Director Floating Bar inside Develop Mode (⌘K) */}
      {quickAiOpen && (
        <div
          className="absolute top-3 left-1/2 -translate-x-1/2 z-30 w-[min(560px,calc(100%-32px))] px-3 py-2 rounded-2xl flex items-center gap-2 glass-panel"
          style={{ border: "1px solid var(--accent-soft-hover)" }}
        >
          <Sparkles className="w-4 h-4 shrink-0" style={{ color: "var(--accent-text)" }} />
          <input
            type="text"
            autoFocus
            value={quickPrompt}
            onChange={(e) => setQuickPrompt(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submitQuickAi();
              if (e.key === "Escape") onToggleQuickAi();
            }}
            placeholder="Nhập lệnh AI trực tiếp (VD: nét căng HD, màu phim Đà Lạt ấm nhẹ, mịn da...)"
            className="flex-1 bg-transparent text-xs outline-none"
            style={{ color: "var(--ink-1)" }}
          />
          <span
            className="text-[10px] font-mono-num px-1.5 py-0.5 rounded-md shrink-0 hidden sm:inline"
            style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
          >
            {quickAiModelLabel}
          </span>
          <button
            type="button"
            disabled={quickAiBusy || !quickPrompt.trim()}
            onClick={submitQuickAi}
            className="px-2.5 py-1 rounded-lg text-[11px] font-semibold flex items-center gap-1 cursor-pointer disabled:opacity-40"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            <Send className="w-3 h-3" /> {quickAiBusy ? "..." : "Áp"}
          </button>
          <button
            type="button"
            onClick={onToggleQuickAi}
            className="p-1 rounded-lg cursor-pointer"
            style={{ color: "var(--ink-3)" }}
            title="Đóng thanh AI (Esc)"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {/* Top Floating Status Pill */}
      {!quickAiOpen && (hoverPresetName || wbPickerActive || cropMode || healMode || maskBrushMode || objectRemoveMode || markupMode || logoMode || compareMode !== "off") && !webglError && (
        <div className="absolute top-3 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-3 py-1 glass-pill text-xs whitespace-nowrap max-w-[calc(100%-24px)] truncate">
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
          {objectRemoveMode && !wbPickerActive && !hoverPresetName && (
            <span style={{ color: "#FDA4AF" }}>
              AI Object Removal 3-Tầng Pyramid — {autoRemoveOnRelease ? "Tô phủ vật thể rồi thả tay để xoá ngay" : `Tô nhiều nét (${removeStrokes.length}) rồi bấm Xoá`} · [ ] chỉnh cỡ cọ
            </span>
          )}
          {markupMode && !objectRemoveMode && !wbPickerActive && !hoverPresetName && (
            <span style={{ color: "var(--accent-text)" }}>
              Chú thích & Che mờ ({annotations.length}) — Kéo trực tiếp để vẽ, bấm chọn để di chuyển/đổi cỡ · Delete để xoá
            </span>
          )}
          {logoMode && !markupMode && !objectRemoveMode && !wbPickerActive && !hoverPresetName && (
            <span style={{ color: "var(--accent-text)" }}>
              Logo Thương hiệu PNG — Chọn góc nhanh hoặc kéo trực tiếp Logo trên ảnh · Kéo chấm góc để phóng to/thu nhỏ
            </span>
          )}
          {maskBrushMode && !objectRemoveMode && !markupMode && !logoMode && !wbPickerActive && !hoverPresetName && (
            <span style={{ color: "var(--accent-text)" }}>
              Mask Brush ({brushErase ? "Tẩy" : "Vẽ"} · Phím O xem lớp đỏ Ruby) — Kéo cọ trên ảnh · [ ] chỉnh cỡ cọ
            </span>
          )}
          {healMode && !wbPickerActive && !hoverPresetName && !objectRemoveMode && !maskBrushMode && !markupMode && !logoMode && (
            <span style={{ color: "var(--accent-text)" }}>
              {healSeamless ? "Smart Heal" : "Clone Stamp"} ({healSpots.length}/64) — Bấm/kéo nét để xoá · Option+Click chọn vùng mẫu · [ ] chỉnh cỡ
            </span>
          )}
          {cropMode && !wbPickerActive && !hoverPresetName && !healMode && !objectRemoveMode && !maskBrushMode && !markupMode && !logoMode && (
            <span style={{ color: "var(--accent-text)" }}>
              Chế độ Cắt ảnh — Kéo 8 góc/cạnh hoặc chọn tỷ lệ bên dưới · Enter để áp dụng
            </span>
          )}
          {compareMode !== "off" && !hoverPresetName && !cropMode && !wbPickerActive && !healMode && !objectRemoveMode && !maskBrushMode && !markupMode && !logoMode && (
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

      {/* Main WebGL2 Viewport Stage — <canvas> is ALWAYS mounted so WebGLPhotoEngine initializes reliably! */}
      <div
        className="relative flex items-center justify-center shrink-0"
        style={{
          width: `${stageW}px`,
          height: `${stageH}px`,
          transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
          transition: panning ? "none" : "transform 0.08s ease-out",
          opacity: imageDataUrl ? 1 : 0,
          pointerEvents: imageDataUrl ? "auto" : "none",
        }}
      >
        <canvas
          ref={canvasRef}
          onPointerDown={handleCanvasPointerDown}
          onPointerMove={handleCanvasPointerMove}
          onPointerLeave={() => setBrushCursor((c) => ({ ...c, visible: false }))}
          onPointerUp={() => setPanning(false)}
          className="w-full h-full block rounded-sm"
          style={{
            cursor: wbPickerActive || markupMode
              ? "crosshair"
              : healMode || maskBrushMode || objectRemoveMode
                ? "none"
                : zoom > 1.02 && !cropMode
                  ? panning
                    ? "grabbing"
                    : "grab"
                  : "default",
          }}
        />
        {/* Live Custom Brush Ring Cursor for Heal / Object Removal / Mask Brush */}
        {brushCursor.visible && !cropMode && (healMode || objectRemoveMode || maskBrushMode) && (
          <div
            className="absolute pointer-events-none rounded-full -translate-x-1/2 -translate-y-1/2 z-30"
            style={{
              left: `${brushCursor.x * 100}%`,
              top: `${brushCursor.y * 100}%`,
              width: `${Math.max(12, Math.round((healMode ? healRadius : brushRadius) * 2 * (healMode ? stageH : Math.min(stageW, stageH))))}px`,
              height: `${Math.max(12, Math.round((healMode ? healRadius : brushRadius) * 2 * (healMode ? stageH : Math.min(stageW, stageH))))}px`,
              border: `1.5px solid ${objectRemoveMode ? "#FB7185" : healMode ? "#FFFFFF" : "#38BDF8"}`,
              boxShadow: "0 0 0 1px rgba(0,0,0,0.6)",
              background: objectRemoveMode ? "rgba(244,63,94,0.18)" : "transparent",
            }}
          />
        )}
        {/* Explicit Alt+Click Heal Donor Anchor Crosshair */}
        {healMode && !cropMode && healAnchor && (
          <div
            className="absolute pointer-events-none -translate-x-1/2 -translate-y-1/2 z-20 flex items-center justify-center"
            style={{
              left: `${healAnchor.x * 100}%`,
              top: `${healAnchor.y * 100}%`,
              width: "18px",
              height: "18px",
              borderRadius: "9999px",
              border: "1.5px solid #34D399",
              boxShadow: "0 0 0 1px rgba(0,0,0,0.65)",
            }}
          >
            <div className="w-1.5 h-1.5 rounded-full" style={{ background: "#34D399" }} />
          </div>
        )}
        {/* Live Non-Destructive Visual Markup (BlurBox, MosaicBox, Arrows, Step Badges, Shapes, Text) */}
        <MarkupOverlayLayer
          glCanvasRef={canvasRef}
          stageW={stageW}
          stageH={stageH}
          renderSeq={renderSeq}
          annotations={annotations}
          markupMode={markupMode && !cropMode}
          selectedId={selectedAnnId}
          onSelectId={setSelectedAnnId}
          onStartDrag={(drag) => {
            markupDragRef.current = drag;
          }}
          onDeleteItem={(id) => {
            onAnnotationsChange(
              annotations.filter((a) => a.id !== id),
              "Xoá chú thích",
            );
            setSelectedAnnId(null);
          }}
          hideOverlays={cropMode || compareMode === "before"}
        />
        {/* Live Brand Image Logo Overlay (PNG/WebP/JPG single anchor, custom drag, or diagonal tile) */}
        <LogoOverlayLayer
          logo={logoOverlay}
          stageW={stageW}
          stageH={stageH}
          logoMode={logoMode && !cropMode}
          hideOverlays={cropMode || compareMode === "before"}
          onStartDragMove={(e) => {
            e.stopPropagation();
            logoDragRef.current = {
              mode: "move",
              startX: e.clientX,
              startY: e.clientY,
              origX: logoOverlay.anchor === "custom" ? logoOverlay.x : 0.5,
              origY: logoOverlay.anchor === "custom" ? logoOverlay.y : 0.5,
            };
          }}
          onStartDragScale={(e) => {
            e.stopPropagation();
            logoDragRef.current = {
              mode: "scale",
              startX: e.clientX,
              origScale: logoOverlay.scale,
            };
          }}
        />
        {objectRemoveMode && removeStrokes.length > 0 && (
          <svg
            className="absolute inset-0 w-full h-full pointer-events-none z-20"
            viewBox={`0 0 ${stageW} ${stageH}`}
            preserveAspectRatio="none"
          >
            {removeStrokes.map((st, idx) => {
              const sw = Math.max(4, st.radius * 2 * Math.min(stageW, stageH));
              if (st.points.length === 1) {
                return (
                  <circle
                    key={idx}
                    cx={st.points[0][0] * stageW}
                    cy={st.points[0][1] * stageH}
                    r={sw * 0.5}
                    fill="rgba(244, 63, 94, 0.45)"
                    stroke="rgba(253, 164, 175, 0.9)"
                    strokeWidth="1.5"
                  />
                );
              }
              const pts = st.points.map(([px, py]) => `${(px * stageW).toFixed(1)},${(py * stageH).toFixed(1)}`).join(" ");
              return (
                <polyline
                  key={idx}
                  points={pts}
                  fill="none"
                  stroke="rgba(244, 63, 94, 0.5)"
                  strokeWidth={sw}
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              );
            })}
          </svg>
        )}
        {loupeTile && (
          <img
            src={loupeTile.url}
            alt="Full-Res 1:1 Loupe Tile"
            className="absolute pointer-events-none select-none"
            style={{
              left: `${loupeTile.leftPct}%`,
              top: `${loupeTile.topPct}%`,
              width: `${loupeTile.widthPct}%`,
              height: `${loupeTile.heightPct}%`,
              objectFit: "fill",
            }}
          />
        )}

        {/* Interactive Spot Healing Pins (Target + Source Donor Circles) */}
        {healMode && !cropMode && healSpots.length > 0 && (
          <div className="absolute inset-0 z-20 pointer-events-none">
            <svg className="w-full h-full" viewBox="0 0 100 100" preserveAspectRatio="none">
              {healSpots.map((spot) => (
                <line
                  key={`line-${spot.id}`}
                  x1={spot.x * 100}
                  y1={spot.y * 100}
                  x2={spot.source_x * 100}
                  y2={spot.source_y * 100}
                  stroke={selectedHealId === spot.id ? "rgba(244,63,94,0.9)" : "rgba(255,255,255,0.6)"}
                  strokeDasharray="1.6 1.6"
                  strokeWidth="0.35"
                />
              ))}
            </svg>
            {healSpots.map((spot) => {
              const targetDiaPx = Math.max(16, Math.round(spot.radius * 2 * stageH));
              const donorDiaPx = Math.max(14, Math.round(spot.radius * 2 * stageH));
              const isSel = selectedHealId === spot.id;
              return (
                <React.Fragment key={spot.id}>
                  {/* Target Circle (true circular px diameter matching GLSL u_outAspect) */}
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      setSelectedHealId(spot.id);
                      healDragRef.current = { spotId: spot.id, part: "target" };
                    }}
                    title="Kéo vùng cần xoá"
                    className="absolute -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-move flex items-center justify-center"
                    style={{
                      left: `${spot.x * 100}%`,
                      top: `${spot.y * 100}%`,
                      width: `${targetDiaPx}px`,
                      height: `${targetDiaPx}px`,
                      border: `1.5px solid ${isSel ? "#F43F5E" : "#FFFFFF"}`,
                      background: isSel ? "rgba(244,63,94,0.12)" : "transparent",
                    }}
                  >
                    {isSel && (
                      <button
                        type="button"
                        onPointerDown={(e) => e.stopPropagation()}
                        onClick={(e) => {
                          e.stopPropagation();
                          onHealSpotsChange(
                            healSpots.filter((s) => s.id !== spot.id),
                            "Xoá điểm Spot Heal",
                          );
                          setSelectedHealId(null);
                        }}
                        className="absolute -top-2.5 -right-2.5 w-4 h-4 rounded-full flex items-center justify-center cursor-pointer"
                        style={{ background: "#F43F5E", color: "#FFFFFF" }}
                        title="Xoá điểm này"
                      >
                        <X className="w-2.5 h-2.5" />
                      </button>
                    )}
                  </div>
                  {/* Donor Source Circle */}
                  <div
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      setSelectedHealId(spot.id);
                      healDragRef.current = { spotId: spot.id, part: "source" };
                    }}
                    title="Kéo vùng mẫu thay thế (Donor)"
                    className="absolute -translate-x-1/2 -translate-y-1/2 rounded-full pointer-events-auto cursor-grab"
                    style={{
                      left: `${spot.source_x * 100}%`,
                      top: `${spot.source_y * 100}%`,
                      width: `${donorDiaPx}px`,
                      height: `${donorDiaPx}px`,
                      border: `1.5px dashed ${isSel ? "#34D399" : "rgba(255,255,255,0.7)"}`,
                    }}
                  />
                </React.Fragment>
              );
            })}
          </div>
        )}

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
              style={{ background: "rgba(0,0,0,0.62)", color: "#F8FAFC" }}
            >
              BEFORE
            </span>
            <span
              className="absolute top-2.5 right-2.5 px-2 py-0.5 rounded text-[10px] font-medium pointer-events-none"
              style={{ background: "rgba(244,63,94,0.80)", color: "#FFFFFF" }}
            >
              AFTER
            </span>
          </>
        )}

        {/* Lightroom Interactive 8-Handle Draggable Crop Box */}
        {cropMode && (
          <div className="absolute inset-0 z-20 select-none">
            <div className="absolute left-0 right-0 top-0 pointer-events-none" style={{ height: `${ct}%`, background: "rgba(0,0,0,0.58)" }} />
            <div className="absolute left-0 right-0 bottom-0 pointer-events-none" style={{ top: `${ct + ch}%`, background: "rgba(0,0,0,0.58)" }} />
            <div className="absolute left-0 pointer-events-none" style={{ top: `${ct}%`, height: `${ch}%`, width: `${cl}%`, background: "rgba(0,0,0,0.58)" }} />
            <div className="absolute right-0 pointer-events-none" style={{ top: `${ct}%`, height: `${ch}%`, left: `${cl + cw}%`, background: "rgba(0,0,0,0.58)" }} />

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
              <svg className="w-full h-full pointer-events-none" viewBox="0 0 100 100" preserveAspectRatio="none">
                <line x1="33.33" y1="0" x2="33.33" y2="100" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                <line x1="66.66" y1="0" x2="66.66" y2="100" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                <line x1="0" y1="33.33" x2="100" y2="33.33" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
                <line x1="0" y1="66.66" x2="100" y2="66.66" stroke="rgba(255,255,255,0.42)" strokeWidth="0.4" />
              </svg>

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

        {/* Interactive Local Mask Overlay Pins */}
        {!cropMode && !wbPickerActive && !healMode && activeMask && activeMask.enabled && (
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

        {/* Optional Rule-of-Thirds Overlay */}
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

      {/* Empty State Overlay (does NOT unmount canvas!) */}
      {!imageDataUrl && (
        <div className="absolute inset-0 flex flex-col items-center justify-center text-center space-y-2 pointer-events-none" style={{ color: "var(--ink-3)" }}>
          <p className="text-sm">Chọn một bức ảnh từ Thư viện hoặc kéo thả ảnh vào đây</p>
          <p className="text-xs">Hỗ trợ JPG · PNG · WebP · TIFF · HEIC · Camera RAW (DNG / CR3 / NEF / ARW / RAF)</p>
        </div>
      )}

      {/* AI Object Removal Brush Floating Bar */}
      {objectRemoveMode && !cropMode && (
        <div className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-3.5 py-1.5 glass-pill text-xs whitespace-nowrap max-w-[calc(100%-24px)] overflow-x-auto">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setAutoRemoveOnRelease(true)}
              className="px-2 py-0.5 rounded-full text-[11px] font-medium cursor-pointer"
              style={{
                background: autoRemoveOnRelease ? "var(--accent-soft)" : "var(--control-bg)",
                color: autoRemoveOnRelease ? "var(--accent-text)" : "var(--ink-2)",
              }}
              title="Thả chuột là tự động xoá vật thể ngay tại chỗ"
            >
              Tự xoá
            </button>
            <button
              type="button"
              onClick={() => setAutoRemoveOnRelease(false)}
              className="px-2 py-0.5 rounded-full text-[11px] font-medium cursor-pointer"
              style={{
                background: !autoRemoveOnRelease ? "var(--accent-soft)" : "var(--control-bg)",
                color: !autoRemoveOnRelease ? "var(--accent-text)" : "var(--ink-2)",
              }}
              title="Tô nhiều vùng rồi bấm Xoá vật thể 1 lượt"
            >
              Nhiều nét
            </button>
          </div>
          <label className="flex items-center gap-1.5 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Cỡ cọ
            <input
              type="range"
              className="lr-slider w-16"
              min={8}
              max={160}
              value={Math.round(brushRadius * 1000)}
              onChange={(e) => setBrushRadius(Number(e.target.value) / 1000)}
            />
          </label>
          {removeStrokes.length > 0 && (
            <button
              type="button"
              disabled={objectRemoveBusy}
              onClick={() => {
                removeStrokesRef.current = [];
                setRemoveStrokes([]);
              }}
              className="px-2 py-0.5 rounded-full text-[11px] cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
            >
              Xoá nét ({removeStrokes.length})
            </button>
          )}
          {!autoRemoveOnRelease && (
            <button
              type="button"
              disabled={objectRemoveBusy || removeStrokes.length === 0}
              onClick={async () => {
                const toRun = [...removeStrokesRef.current];
                removeStrokesRef.current = [];
                setRemoveStrokes([]);
                await onCommitObjectRemoval(toRun);
              }}
              className="flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer disabled:opacity-40"
              style={{ background: "var(--accent)", color: "#FFFFFF" }}
            >
              <Sparkles className="w-3 h-3" /> {objectRemoveBusy ? "Đang Inpaint 3-Tầng..." : "Xoá vật thể (AI)"}
            </button>
          )}
          {autoRemoveOnRelease && objectRemoveBusy && (
            <span className="px-2 py-0.5 rounded-full text-[11px] font-medium" style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}>
              Đang tái tạo nền 3-Tầng...
            </span>
          )}
          {onRestoreOriginalSource && (
            <button
              type="button"
              disabled={objectRemoveBusy}
              onClick={() => void onRestoreOriginalSource()}
              className="flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
              title="Khôi phục ảnh gốc ban đầu trước khi AI xoá vật thể"
            >
              <History className="w-3 h-3" /> Ảnh gốc
            </button>
          )}
          <button
            type="button"
            onClick={onToggleObjectRemoveMode}
            className="flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            <Check className="w-3 h-3" /> Xong
          </button>
        </div>
      )}

      {/* Visual Markup Floating Bar */}
      {markupMode && !cropMode && !objectRemoveMode && (
        <MarkupFloatingBar
          tool={markupTool}
          onToolChange={setMarkupTool}
          annotations={annotations}
          selectedItem={selectedAnnotation}
          onUpdateSelected={(patch, commitLabel) => {
            if (!selectedAnnId) return;
            onAnnotationsChange(
              annotations.map((a) => (a.id === selectedAnnId ? { ...a, ...patch } : a)),
              commitLabel,
            );
          }}
          onToggleAllVisible={() => {
            const anyVis = annotations.some((a) => a.visible);
            onAnnotationsChange(
              annotations.map((a) => ({ ...a, visible: !anyVis })),
              anyVis ? "Ẩn chú thích" : "Hiện chú thích",
            );
          }}
          onClearAll={() => {
            onAnnotationsChange([], "Xoá tất cả chú thích");
            setSelectedAnnId(null);
          }}
          onClose={onToggleMarkupMode}
        />
      )}

      {/* Brand Logo Overlay Floating Bar */}
      {logoMode && !cropMode && !objectRemoveMode && !markupMode && (
        <LogoFloatingBar
          logo={logoOverlay}
          savedLogos={savedLogos}
          onChange={onLogoOverlayChange}
          onImportLogo={onImportBrandLogo}
          onDeleteSavedLogo={onDeleteBrandLogo}
          onClose={onToggleLogoMode}
        />
      )}

      {/* Freehand Mask Brush Floating Bar */}
      {maskBrushMode && !cropMode && !objectRemoveMode && (
        <div className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-3.5 py-1.5 glass-pill text-xs whitespace-nowrap max-w-[calc(100%-24px)] overflow-x-auto">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setBrushErase(false)}
              className="px-2 py-0.5 rounded-full text-[11px] font-medium cursor-pointer"
              style={{
                background: !brushErase ? "var(--accent-soft)" : "var(--control-bg)",
                color: !brushErase ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              Vẽ
            </button>
            <button
              type="button"
              onClick={() => setBrushErase(true)}
              className="px-2 py-0.5 rounded-full text-[11px] font-medium cursor-pointer"
              style={{
                background: brushErase ? "var(--accent-soft)" : "var(--control-bg)",
                color: brushErase ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              Tẩy
            </button>
          </div>
          <label className="flex items-center gap-1 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Cỡ
            <input
              type="range"
              className="lr-slider w-14"
              min={8}
              max={150}
              value={Math.round(brushRadius * 1000)}
              onChange={(e) => setBrushRadius(Number(e.target.value) / 1000)}
            />
          </label>
          <label className="flex items-center gap-1 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Mềm
            <input
              type="range"
              className="lr-slider w-12"
              min={0}
              max={100}
              value={brushFeather}
              onChange={(e) => setBrushFeather(Number(e.target.value))}
            />
          </label>
          <label className="flex items-center gap-1 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Flow
            <input
              type="range"
              className="lr-slider w-12"
              min={10}
              max={100}
              value={brushFlow}
              onChange={(e) => setBrushFlow(Number(e.target.value))}
            />
          </label>
          <button
            type="button"
            onClick={() => setBrushAutoMask((v) => !v)}
            className="px-2 py-0.5 rounded-full text-[10px] cursor-pointer"
            style={{
              background: brushAutoMask ? "rgba(52,211,153,0.18)" : "var(--control-bg)",
              color: brushAutoMask ? "var(--ok)" : "var(--ink-2)",
            }}
            title="Auto-Mask bám biên tự động"
          >
            Auto-Mask
          </button>
          <button
            type="button"
            onClick={onToggleMaskOverlay}
            className="px-2 py-0.5 rounded-full text-[10px] font-mono-num cursor-pointer"
            style={{
              background: showMaskOverlay ? "rgba(244,63,94,0.25)" : "var(--control-bg)",
              color: showMaskOverlay ? "#FDA4AF" : "var(--ink-2)",
            }}
          >
            [O] Ruby
          </button>
          <button
            type="button"
            onClick={onToggleMaskBrushMode}
            className="flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            <Check className="w-3 h-3" /> Xong
          </button>
        </div>
      )}

      {/* Spot Healing Controls Bar */}
      {healMode && !cropMode && (
        <div className="absolute bottom-14 left-1/2 -translate-x-1/2 z-20 flex items-center gap-2 px-3.5 py-1.5 glass-pill text-xs whitespace-nowrap max-w-[calc(100%-24px)] overflow-x-auto">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setHealSeamless(true)}
              className="px-2 py-0.5 rounded-full text-[11px] font-medium cursor-pointer"
              style={{
                background: healSeamless ? "var(--accent-soft)" : "var(--control-bg)",
                color: healSeamless ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              Heal
            </button>
            <button
              type="button"
              onClick={() => setHealSeamless(false)}
              className="px-2 py-0.5 rounded-full text-[11px] font-medium cursor-pointer"
              style={{
                background: !healSeamless ? "var(--accent-soft)" : "var(--control-bg)",
                color: !healSeamless ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              Clone
            </button>
          </div>
          <label className="flex items-center gap-1 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Cỡ
            <input
              type="range"
              className="lr-slider w-14"
              min={8}
              max={140}
              value={Math.round(healRadius * 1000)}
              onChange={(e) => setHealRadius(Number(e.target.value) / 1000)}
            />
          </label>
          <label className="flex items-center gap-1 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Mềm
            <input
              type="range"
              className="lr-slider w-12"
              min={10}
              max={100}
              value={healFeather}
              onChange={(e) => setHealFeather(Number(e.target.value))}
            />
          </label>
          <label className="flex items-center gap-1 text-[11px]" style={{ color: "var(--ink-2)" }}>
            Đậm
            <input
              type="range"
              className="lr-slider w-12"
              min={15}
              max={100}
              value={healOpacity}
              onChange={(e) => setHealOpacity(Number(e.target.value))}
            />
          </label>
          {healAnchor ? (
            <button
              type="button"
              onClick={() => setHealAnchor(null)}
              className="px-2 py-0.5 rounded-full text-[10px] font-medium cursor-pointer"
              style={{ background: "rgba(52,211,153,0.18)", color: "#34D399" }}
              title="Bấm để quay về chế độ Tự tìm vùng mẫu thông minh"
            >
              Mẫu khoá ×
            </button>
          ) : (
            <span className="text-[10px] hidden md:inline" style={{ color: "var(--ink-3)" }}>
              Smart Donor · Alt+Click chọn mẫu
            </span>
          )}
          {healSpots.length > 0 && (
            <button
              type="button"
              onClick={() => {
                onHealSpotsChange([], "Xoá tất cả Spot Heal");
                setSelectedHealId(null);
              }}
              className="flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] cursor-pointer"
              style={{ background: "rgba(239,68,68,0.18)", color: "#FCA5A5" }}
              title="Xoá hết các điểm Heal"
            >
              <Trash2 className="w-3 h-3" /> ({healSpots.length})
            </button>
          )}
          <button
            type="button"
            onClick={onToggleHealMode}
            className="flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            <Check className="w-3 h-3" /> Xong
          </button>
        </div>
      )}

      {/* Aspect-Aware Interactive Crop Bar */}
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
          onClick={onToggleHealMode}
          title="Xoá khuyết điểm / vật thừa Spot Healing (Phím H)"
          className="p-1.5 rounded-full cursor-pointer transition-colors relative"
          style={{
            background: healMode ? "var(--accent-soft)" : "transparent",
            color: healMode ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Bandage className="w-3.5 h-3.5" />
          {healSpots.length > 0 && (
            <span
              className="absolute -top-0.5 -right-0.5 w-3.5 h-3.5 rounded-full text-[8px] font-mono-num flex items-center justify-center"
              style={{ background: "var(--accent)", color: "#FFFFFF" }}
            >
              {healSpots.length}
            </span>
          )}
        </button>
        <button
          type="button"
          onClick={onToggleObjectRemoveMode}
          title="Xoá vật thể AI Object Removal Brush (PatchMatch Full-Res)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: objectRemoveMode ? "var(--accent-soft)" : "transparent",
            color: objectRemoveMode ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Eraser className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={onToggleMaskBrushMode}
          title="Cọ vẽ mặt nạ cục bộ Freehand Brush (Phím B)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: maskBrushMode ? "var(--accent-soft)" : "transparent",
            color: maskBrushMode ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Brush className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={onToggleMaskOverlay}
          title="Hiện/Ẩn lớp phủ đỏ Ruby Mask Overlay (Phím O)"
          className="p-1.5 rounded-full cursor-pointer transition-colors"
          style={{
            background: showMaskOverlay ? "rgba(244,63,94,0.22)" : "transparent",
            color: showMaskOverlay ? "#FDA4AF" : "var(--ink-2)",
          }}
        >
          <Layers className="w-3.5 h-3.5" />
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
          onClick={onToggleMarkupMode}
          title="Chú thích ảnh: Mũi tên, Số 1-2-3, Che mờ Blur, Mosaic, Ô khung, Chữ (Phím A)"
          className="p-1.5 rounded-full cursor-pointer transition-colors relative"
          style={{
            background: markupMode ? "var(--accent-soft)" : "transparent",
            color: markupMode ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <PenTool className="w-3.5 h-3.5" />
          {annotations.length > 0 && (
            <span
              className="absolute -top-0.5 -right-0.5 w-3.5 h-3.5 rounded-full text-[8px] font-mono-num flex items-center justify-center"
              style={{ background: "var(--accent)", color: "#FFFFFF" }}
            >
              {annotations.length}
            </span>
          )}
        </button>
        <button
          type="button"
          onClick={onToggleLogoMode}
          title="Gắn Logo Thương hiệu PNG / Watermark Tile (Phím L)"
          className="p-1.5 rounded-full cursor-pointer transition-colors relative"
          style={{
            background: logoMode ? "var(--accent-soft)" : "transparent",
            color: logoMode ? "var(--accent-text)" : "var(--ink-2)",
          }}
        >
          <Stamp className="w-3.5 h-3.5" />
          {logoOverlay.enabled && logoOverlay.logo_path && (
            <span
              className="absolute top-0.5 right-0.5 w-1.5 h-1.5 rounded-full"
              style={{ background: "var(--ok)" }}
            />
          )}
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
        <button
          type="button"
          onClick={onToggleQuickAi}
          title="Thanh lệnh AI Director trực tiếp (⌘K)"
          className="px-2 py-1 rounded-full flex items-center gap-1 text-[11px] font-medium cursor-pointer transition-colors"
          style={{
            background: quickAiOpen ? "var(--accent)" : "var(--accent-soft)",
            color: quickAiOpen ? "#FFFFFF" : "var(--accent-text)",
          }}
        >
          <Sparkles className="w-3 h-3" /> AI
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

        {/* ICC Soft Proofing + Out-of-Gamut + Wide Display P3 / HDR EDR */}
        {onSoftProofModeChange && (
          <div className="flex items-center gap-1">
            <select
              value={softProofMode}
              onChange={(e) => onSoftProofModeChange(e.target.value as SoftProofMode)}
              title="ICC Soft Proofing (Giả lập không gian màu sRGB / Display P3 / AdobeRGB / In ấn CMYK)"
              className="px-1.5 py-0.5 rounded-full text-[10px] font-mono-num outline-none cursor-pointer"
              style={{
                background: softProofMode !== "off" ? "var(--accent-soft)" : "var(--control-bg)",
                color: softProofMode !== "off" ? "var(--accent-text)" : "var(--ink-2)",
              }}
            >
              <option value="off">{tr(lang, "viewport.proofOff")}</option>
              <option value="srgb">Proof: sRGB</option>
              <option value="display_p3">Proof: P3</option>
              <option value="adobe_rgb">Proof: AdobeRGB</option>
              <option value="cmyk_print">Proof: CMYK Print</option>
            </select>
            {softProofMode !== "off" && onToggleGamutWarning && (
              <button
                type="button"
                onClick={onToggleGamutWarning}
                title="Cảnh báo màu vượt gam (Out-of-Gamut Overlay)"
                className="px-1.5 py-0.5 rounded-full text-[10px] font-mono-num cursor-pointer"
                style={{
                  background: showGamutWarning ? "rgba(217,70,239,0.28)" : "var(--control-bg)",
                  color: showGamutWarning ? "#F0ABFC" : "var(--ink-2)",
                }}
              >
                {tr(lang, "viewport.gamutWarn")}
              </button>
            )}
            {onToggleHdrEdr && (
              <button
                type="button"
                onClick={onToggleHdrEdr}
                title="Bật Display P3 Wide Gamut + HDR EDR Headroom trên màn hình Apple XDR"
                className="px-1.5 py-0.5 rounded-full text-[10px] font-mono-num cursor-pointer"
                style={{
                  background: hdrEdr ? "var(--accent-soft)" : "var(--control-bg)",
                  color: hdrEdr ? "var(--accent-text)" : "var(--ink-2)",
                }}
              >
                {tr(lang, "viewport.edr")}
              </button>
            )}
          </div>
        )}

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
