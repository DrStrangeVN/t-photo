// language: TypeScript, file: src/components/LibraryView.tsx, target: React 19
import React, { useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Camera,
  Check,
  CheckSquare,
  Columns2,
  CopyPlus,
  Database,
  Download,
  EyeOff,
  FileCode2,
  Flag,
  Folder,
  FolderPlus,
  FolderSync,
  Grid2x2,
  ImagePlus,
  Layers,
  LayoutGrid,
  Plus,
  Search,
  SlidersHorizontal,
  Sparkles,
  Star,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import type {
  CatalogCollection,
  CatalogPhoto,
  CullBatchReport,
  CullPhotoScore,
  StudioLang,
  TetherStatus,
} from "../types/photo";
import { tr } from "../i18n";

interface Props {
  photos: CatalogPhoto[];
  thumbnails: Record<string, string>;
  collections: CatalogCollection[];
  activeCollectionId: string | null;
  collectionPhotoIds: string[] | null;
  onSelectCollection: (collectionId: string | null) => void;
  onCreateCollection: (name: string) => void;
  onDeleteCollection: (collectionId: string) => void;
  onAddSelectedToCollection: (collectionId: string) => void;
  activePhotoId: string | null;
  selectedIds: string[];
  onToggleSelect: (id: string) => void;
  onSelectAll: (ids: string[]) => void;
  onClearSelection: () => void;
  onOpenDevelop: (id: string) => void;
  onImportFiles: () => void;
  onImportFolder: () => void;
  onImportLrcat: () => void;
  onAiCull: (photoIds: string[], applyFlags: boolean) => Promise<CullBatchReport | null>;
  onUpdateMeta: (id: string, rating?: number, flag?: string, colorLabel?: string) => void;
  onDeletePhoto: (id: string) => void;
  onCreateVirtualCopy: (id: string) => void;
  onStackSelected: () => void;
  onSyncXmpSidecar: (id: string, direction: "read" | "write") => void;
  onSyncSelected: () => void;
  onBatchExport: () => void;
  onOpenBatchStudio: () => void;
  onMergeHdr: () => Promise<void>;
  onStitchPanorama: () => Promise<void>;
  onMergeFocusStack: () => Promise<void>;
  tetherStatus: TetherStatus;
  onToggleTether: () => Promise<void>;
  lang: StudioLang;
}

const COLOR_DOTS: Record<string, string> = {
  red: "#EF4444",
  yellow: "#EAB308",
  green: "#22C55E",
  blue: "#3B82F6",
  purple: "#A855F7",
};

export const LibraryView: React.FC<Props> = ({
  photos,
  thumbnails,
  collections,
  activeCollectionId,
  collectionPhotoIds,
  onSelectCollection,
  onCreateCollection,
  onDeleteCollection,
  onAddSelectedToCollection,
  activePhotoId,
  selectedIds,
  onToggleSelect,
  onSelectAll,
  onClearSelection,
  onOpenDevelop,
  onImportFiles,
  onImportFolder,
  onImportLrcat,
  onAiCull,
  onUpdateMeta,
  onDeletePhoto,
  onCreateVirtualCopy,
  onStackSelected,
  onSyncXmpSidecar,
  onSyncSelected,
  onBatchExport,
  onOpenBatchStudio,
  onMergeHdr,
  onStitchPanorama,
  onMergeFocusStack,
  tetherStatus,
  onToggleTether,
  lang,
}) => {
  const [mergeBusy, setMergeBusy] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [minStars, setMinStars] = useState(0);
  const [flagFilter, setFlagFilter] = useState<"all" | "pick" | "edited">("all");
  const [gridCols, setGridCols] = useState(4);
  const [viewMode, setViewMode] = useState<"grid" | "compare" | "survey">("grid");
  const [compareZoom, setCompareZoom] = useState(1.5);
  const [comparePan, setComparePan] = useState({ x: 0, y: 0 });
  const [compareDragging, setCompareDragging] = useState(false);
  const [compareDragStart, setCompareDragStart] = useState({ x: 0, y: 0 });
  const [compareLeftId, setCompareLeftId] = useState<string | null>(null);
  const [compareRightId, setCompareRightId] = useState<string | null>(null);
  const [cullBusy, setCullBusy] = useState(false);
  const [cullReport, setCullReport] = useState<CullBatchReport | null>(null);
  const [newCollectionName, setNewCollectionName] = useState("");
  const [showNewColl, setShowNewColl] = useState(false);

  const cullMap = useMemo(() => {
    const m: Record<string, CullPhotoScore> = {};
    if (cullReport) {
      for (const item of cullReport.items) {
        if (item.photo_id) m[item.photo_id] = item;
      }
    }
    return m;
  }, [cullReport]);

  const runSmartCull = async (applyFlags: boolean) => {
    if (cullBusy) return;
    setCullBusy(true);
    try {
      const ids = selectedIds.length > 0 ? selectedIds : filtered.map((p) => p.id);
      const rep = await onAiCull(ids, applyFlags);
      if (rep) setCullReport(rep);
    } finally {
      setCullBusy(false);
    }
  };

  const scrollParentRef = useRef<HTMLDivElement | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const collSet = collectionPhotoIds ? new Set(collectionPhotoIds) : null;
    return photos.filter((p) => {
      if (collSet && !collSet.has(p.id)) return false;
      if (minStars > 0 && p.rating < minStars) return false;
      if (flagFilter === "pick" && p.flag !== "pick") return false;
      if (flagFilter === "edited" && !p.edited) return false;
      if (
        q &&
        !p.filename.toLowerCase().includes(q) &&
        !p.format_label.toLowerCase().includes(q) &&
        !(p.copy_name ?? "").toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [photos, collectionPhotoIds, query, minStars, flagFilter]);

  const rowCount = Math.ceil(filtered.length / Math.max(1, gridCols));
  const rowVirtualizer = useVirtualizer({
    count: rowCount,
    getScrollElement: () => scrollParentRef.current,
    estimateSize: () => Math.round(780 / Math.max(2, gridCols)) + 96,
    overscan: 3,
  });

  return (
    <div className="flex-1 flex h-full overflow-hidden">
      {/* Left Collections Sidebar */}
      <aside
        className="w-[210px] shrink-0 h-full border-r glass-sidebar flex flex-col overflow-hidden"
        style={{ borderColor: "var(--hairline)" }}
      >
        <div className="px-3 py-2.5 border-b flex items-center justify-between" style={{ borderColor: "var(--hairline)" }}>
          <span className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: "var(--ink-2)" }}>
            Collections
          </span>
          <button
            type="button"
            onClick={() => setShowNewColl((v) => !v)}
            className="p-1 rounded-md cursor-pointer"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            title="Tạo Collection mới"
          >
            <Plus className="w-3 h-3" />
          </button>
        </div>

        {showNewColl && (
          <div className="p-2 border-b flex items-center gap-1" style={{ borderColor: "var(--hairline)" }}>
            <input
              type="text"
              value={newCollectionName}
              onChange={(e) => setNewCollectionName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && newCollectionName.trim()) {
                  onCreateCollection(newCollectionName.trim());
                  setNewCollectionName("");
                  setShowNewColl(false);
                }
              }}
              placeholder="Tên album..."
              className="flex-1 min-w-0 px-2 py-1 rounded text-xs outline-none"
              style={{ background: "var(--well-bg)", color: "var(--ink-1)" }}
            />
            <button
              type="button"
              onClick={() => {
                if (!newCollectionName.trim()) return;
                onCreateCollection(newCollectionName.trim());
                setNewCollectionName("");
                setShowNewColl(false);
              }}
              className="px-2 py-1 rounded text-[10px] font-semibold cursor-pointer"
              style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
            >
              Tạo
            </button>
          </div>
        )}

        <div className="flex-1 overflow-y-auto p-2 space-y-1 text-xs">
          <button
            type="button"
            onClick={() => onSelectCollection(null)}
            className="w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg cursor-pointer"
            style={{
              background: activeCollectionId === null ? "var(--accent-soft)" : "transparent",
              color: activeCollectionId === null ? "var(--accent-text)" : "var(--ink-1)",
            }}
          >
            <span className="flex items-center gap-1.5 truncate">
              <Folder className="w-3.5 h-3.5 shrink-0" /> Tất cả ảnh
            </span>
            <span className="text-[10px] font-mono-num opacity-75">{photos.length}</span>
          </button>

          {collections.map((c) => {
            const active = activeCollectionId === c.id;
            return (
              <div
                key={c.id}
                onClick={() => onSelectCollection(c.id)}
                className="group flex items-center justify-between gap-1 px-2.5 py-1.5 rounded-lg cursor-pointer"
                style={{
                  background: active ? "var(--accent-soft)" : "transparent",
                  color: active ? "var(--accent-text)" : "var(--ink-1)",
                }}
              >
                <span className="flex items-center gap-1.5 truncate">
                  <Folder className="w-3.5 h-3.5 shrink-0" />
                  <span className="truncate">{c.name}</span>
                </span>
                <div className="flex items-center gap-1 shrink-0">
                  {selectedIds.length > 0 && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onAddSelectedToCollection(c.id);
                      }}
                      className="px-1.5 py-0.5 rounded text-[9px] font-semibold cursor-pointer"
                      style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                      title={`Thêm ${selectedIds.length} ảnh đang chọn vào ${c.name}`}
                    >
                      +{selectedIds.length}
                    </button>
                  )}
                  <span className="text-[10px] font-mono-num opacity-70">{c.photo_count}</span>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteCollection(c.id);
                    }}
                    className="opacity-0 group-hover:opacity-80 p-0.5 text-red-400 cursor-pointer"
                    title="Xoá Collection"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </aside>

      {/* Main Virtualized Library Area */}
      <div className="flex-1 flex flex-col h-full overflow-hidden">
        {/* Clean Library Filter & Action Bar */}
        <div
          className="px-4 py-2.5 border-b flex flex-wrap items-center justify-between gap-2 glass-panel"
          style={{ borderColor: "var(--hairline)" }}
        >
          <div className="flex items-center gap-2 flex-wrap">
            <div
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg w-56"
              style={{ background: "var(--control-bg)" }}
            >
              <Search className="w-3.5 h-3.5" style={{ color: "var(--ink-3)" }} />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Tìm tên ảnh, RAW, JPG..."
                className="w-full bg-transparent text-xs outline-none"
                style={{ color: "var(--ink-1)" }}
              />
            </div>

            <div className="flex items-center gap-1">
              {(
                [
                  ["all", `Tất cả (${filtered.length})`],
                  ["pick", "Picked"],
                  ["edited", "Đã chỉnh"],
                ] as const
              ).map(([k, lbl]) => (
                <button
                  key={k}
                  type="button"
                  onClick={() => setFlagFilter(k)}
                  className="px-2.5 py-1 rounded-lg text-xs cursor-pointer"
                  style={{
                    background: flagFilter === k ? "var(--accent-soft)" : "var(--control-bg)",
                    color: flagFilter === k ? "var(--accent-text)" : "var(--ink-2)",
                  }}
                >
                  {lbl}
                </button>
              ))}
            </div>

            {/* Min Star Rating Filter */}
            <div
              className="flex items-center gap-0.5 px-2 py-1 rounded-lg"
              style={{ background: "var(--control-bg)" }}
              title="Lọc theo số sao tối thiểu"
            >
              {[1, 2, 3, 4, 5].map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => setMinStars(minStars === s ? 0 : s)}
                  className="cursor-pointer p-0.5"
                  style={{ color: s <= minStars ? "#FBBF24" : "var(--ink-3)" }}
                >
                  <Star className="w-3 h-3" fill={s <= minStars ? "currentColor" : "none"} />
                </button>
              ))}
            </div>
          </div>

          <div className="flex items-center gap-1.5 flex-wrap">
            {/* View Mode: Grid | Compare (2-photo synced zoom) | Survey */}
            <div
              className="flex items-center p-0.5 rounded-lg mr-1"
              style={{ background: "var(--control-bg)" }}
            >
              {(
                [
                  ["grid", "Lưới", Grid2x2],
                  ["compare", "So sánh 2 ảnh", Columns2],
                  ["survey", "Survey", LayoutGrid],
                ] as const
              ).map(([m, lbl, Icon]) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => setViewMode(m)}
                  className="flex items-center gap-1 px-2 py-1 rounded-md text-[11px] font-medium cursor-pointer"
                  style={{
                    background: viewMode === m ? "var(--accent-soft)" : "transparent",
                    color: viewMode === m ? "var(--accent-text)" : "var(--ink-2)",
                  }}
                >
                  <Icon className="w-3 h-3" /> {lbl}
                </button>
              ))}
            </div>

            {viewMode === "grid" && (
              <div className="flex items-center gap-1.5 mr-1">
                <span className="text-[10px]" style={{ color: "var(--ink-3)" }}>Cỡ lưới</span>
                <input
                  type="range"
                  className="lr-slider w-16"
                  min={2}
                  max={6}
                  step={1}
                  value={gridCols}
                  onChange={(e) => setGridCols(Number(e.target.value))}
                />
              </div>
            )}

            <button
              type="button"
              disabled={cullBusy || filtered.length === 0}
              onClick={() => runSmartCull(false)}
              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer disabled:opacity-45"
              style={{ background: "var(--control-bg)", color: "var(--accent-text)" }}
              title="Apple Vision ANE AI Culling: chấm độ nét mắt, phát hiện nhắm mắt & gom nhóm ảnh chụp liên thanh (Burst)"
            >
              <Sparkles className="w-3.5 h-3.5" /> {cullBusy ? "Đang chấm AI..." : "AI Cull"}
            </button>
            <button
              type="button"
              onClick={onImportFiles}
              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
              style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
            >
              <ImagePlus className="w-3.5 h-3.5" /> Nhập ảnh
            </button>
            <button
              type="button"
              onClick={onImportFolder}
              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            >
              <FolderPlus className="w-3.5 h-3.5" /> Thư mục
            </button>
            <button
              type="button"
              onClick={onOpenBatchStudio}
              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-semibold cursor-pointer"
              style={{ background: "var(--accent)", color: "#FFFFFF" }}
              title="Xử lý hàng loạt cả thư mục: Auto Straighten + Auto Crop + Preset + Logo PNG + Đổi tên Token (⌘⇧B)"
            >
              <FolderSync className="w-3.5 h-3.5" /> Batch Thư mục
            </button>
            <button
              type="button"
              onClick={onImportLrcat}
              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              title="Đọc trực tiếp file Adobe Lightroom Classic .lrcat (giữ nguyên Rating, Pick/Reject, Color Label & Develop)"
            >
              <Database className="w-3.5 h-3.5" /> .lrcat
            </button>
            <button
              type="button"
              onClick={onToggleTether}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
              style={{
                background: tetherStatus.active ? "rgba(34, 197, 94, 0.18)" : "var(--control-bg)",
                color: tetherStatus.active ? "#4ADE80" : "var(--ink-1)",
              }}
              title={
                tetherStatus.active
                  ? `Đang theo dõi Tether: ${tetherStatus.watch_dir} (${tetherStatus.imported_count} ảnh) — bấm để dừng`
                  : "Tethered Shooting: theo dõi thư mục máy ảnh (Canon/Sony/Nikon/Fuji) và tự mở ảnh ngay khi bấm chụp"
              }
            >
              <Camera className="w-3.5 h-3.5" />
              {tetherStatus.active
                ? `${tr(lang, "lib.tetherStop")} (${tetherStatus.imported_count})`
                : tr(lang, "lib.tetherStart")}
            </button>
          </div>
        </div>

        {/* AI Smart Culling Summary Bar */}
        {cullReport && (
          <div
            className="px-4 py-2 border-b flex flex-wrap items-center justify-between gap-2 text-xs"
            style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
          >
            <div className="flex items-center gap-3 flex-wrap">
              <span className="font-semibold flex items-center gap-1" style={{ color: "var(--accent-text)" }}>
                <Sparkles className="w-3.5 h-3.5" /> AI Smart Cull ({cullReport.total} ảnh)
              </span>
              <span className="font-mono-num" style={{ color: "var(--ok)" }}>
                Đề xuất Pick: {cullReport.picked}
              </span>
              <span className="font-mono-num" style={{ color: "var(--err)" }}>
                Đề xuất Reject: {cullReport.rejected}
              </span>
              <span className="font-mono-num" style={{ color: "var(--ink-2)" }}>
                Nhóm Burst trùng: {cullReport.burst_groups}
              </span>
            </div>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                disabled={cullBusy}
                onClick={() => runSmartCull(true)}
                className="px-2.5 py-1 rounded-md text-[11px] font-semibold cursor-pointer"
                style={{ background: "var(--accent)", color: "#FFFFFF" }}
              >
                Áp Pick / Reject &amp; Sao tự động
              </button>
              <button
                type="button"
                onClick={() => setCullReport(null)}
                className="p-1 rounded cursor-pointer"
                style={{ color: "var(--ink-3)" }}
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        )}

        {/* Multi-Select Batch Action Strip */}
        {selectedIds.length > 0 && (
          <div
            className="px-4 py-2 border-b flex flex-wrap items-center justify-between gap-2 text-xs"
            style={{ background: "var(--accent-soft)", borderColor: "var(--hairline)" }}
          >
            <span className="font-medium" style={{ color: "var(--accent-text)" }}>
              Đang chọn {selectedIds.length} ảnh
            </span>
            <div className="flex items-center gap-1.5 flex-wrap">
              <button
                type="button"
                onClick={() => onSelectAll(filtered.map((p) => p.id))}
                className="px-2.5 py-1 rounded-md cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              >
                Chọn tất cả ({filtered.length})
              </button>
              {selectedIds.length >= 2 && (
                <>
                  <button
                    type="button"
                    onClick={onStackSelected}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-md cursor-pointer"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  >
                    <Layers className="w-3.5 h-3.5" /> Gộp Stack
                  </button>
                  <button
                    type="button"
                    disabled={mergeBusy !== null}
                    onClick={async () => {
                      setMergeBusy("hdr");
                      try {
                        await onMergeHdr();
                      } finally {
                        setMergeBusy(null);
                      }
                    }}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-md cursor-pointer disabled:opacity-45"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    title="Ghép HDR Exposure Fusion (Mertens) giữ trọn chi tiết vùng sáng và vùng tối"
                  >
                    <Sun className="w-3.5 h-3.5" /> {mergeBusy === "hdr" ? "Đang ghép..." : tr(lang, "lib.hdrMerge")}
                  </button>
                  <button
                    type="button"
                    disabled={mergeBusy !== null}
                    onClick={async () => {
                      setMergeBusy("pano");
                      try {
                        await onStitchPanorama();
                      } finally {
                        setMergeBusy(null);
                      }
                    }}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-md cursor-pointer disabled:opacity-45"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    title="Ghép ảnh toàn cảnh Panorama ngang tự động khớp overlap NCC + làm mềm đường nối"
                  >
                    <Columns2 className="w-3.5 h-3.5" /> {mergeBusy === "pano" ? "Đang ghép..." : tr(lang, "lib.panorama")}
                  </button>
                  <button
                    type="button"
                    disabled={mergeBusy !== null}
                    onClick={async () => {
                      setMergeBusy("focus");
                      try {
                        await onMergeFocusStack();
                      } finally {
                        setMergeBusy(null);
                      }
                    }}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-md cursor-pointer disabled:opacity-45"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    title="Focus Stacking macro/sản phẩm: chọn vùng nét nhất theo Laplacian sharpness map"
                  >
                    <Sparkles className="w-3.5 h-3.5" /> {mergeBusy === "focus" ? "Đang ghép..." : tr(lang, "lib.focusStack")}
                  </button>
                </>
              )}
              <button
                type="button"
                onClick={onSyncSelected}
                className="flex items-center gap-1 px-2.5 py-1 rounded-md font-medium cursor-pointer"
                style={{ background: "var(--panel-bg)", color: "var(--ink-1)" }}
              >
                <SlidersHorizontal className="w-3.5 h-3.5" /> Đồng bộ màu Develop
              </button>
              <button
                type="button"
                onClick={onBatchExport}
                className="flex items-center gap-1 px-2.5 py-1 rounded-md font-medium cursor-pointer"
                style={{ background: "var(--accent)", color: "#FFFFFF" }}
              >
                <Download className="w-3.5 h-3.5" /> Xuất hàng loạt
              </button>
              <button
                type="button"
                onClick={onClearSelection}
                className="p-1 rounded-md cursor-pointer"
                style={{ color: "var(--ink-2)" }}
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        )}

        {/* Main View Area: Grid | Compare (2-photo synced zoom/pan) | Survey */}
        {viewMode === "compare" ? (
          (() => {
            const leftPhoto =
              filtered.find((p) => p.id === compareLeftId) ??
              filtered.find((p) => p.id === selectedIds[0]) ??
              filtered.find((p) => p.id === activePhotoId) ??
              filtered[0] ??
              null;
            const rightPhoto =
              filtered.find((p) => p.id === compareRightId) ??
              filtered.find((p) => p.id === selectedIds[1]) ??
              filtered.find((p) => p.id !== leftPhoto?.id) ??
              leftPhoto;
            return (
              <div className="flex-1 flex flex-col overflow-hidden p-4 gap-3">
                <div className="flex items-center justify-between gap-2 text-xs flex-wrap">
                  <div className="flex items-center gap-2">
                    <span className="font-semibold" style={{ color: "var(--ink-2)" }}>So sánh 1:1 đồng bộ Zoom &amp; Pan</span>
                    <input
                      type="range"
                      className="lr-slider w-28"
                      min={1}
                      max={4}
                      step={0.1}
                      value={compareZoom}
                      onChange={(e) => setCompareZoom(Number(e.target.value))}
                    />
                    <span className="font-mono-num text-[11px]" style={{ color: "var(--ink-2)" }}>
                      {Math.round(compareZoom * 100)}%
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        setCompareZoom(1);
                        setComparePan({ x: 0, y: 0 });
                      }}
                      className="px-2 py-0.5 rounded text-[11px] cursor-pointer"
                      style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                    >
                      Reset 100%
                    </button>
                  </div>
                  <div className="flex items-center gap-2">
                    <select
                      value={leftPhoto?.id ?? ""}
                      onChange={(e) => setCompareLeftId(e.target.value)}
                      className="px-2 py-1 rounded-lg text-[11px] max-w-[180px]"
                      style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    >
                      {filtered.map((p) => (
                        <option key={p.id} value={p.id}>A: {p.filename}</option>
                      ))}
                    </select>
                    <select
                      value={rightPhoto?.id ?? ""}
                      onChange={(e) => setCompareRightId(e.target.value)}
                      className="px-2 py-1 rounded-lg text-[11px] max-w-[180px]"
                      style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    >
                      {filtered.map((p) => (
                        <option key={p.id} value={p.id}>B: {p.filename}</option>
                      ))}
                    </select>
                  </div>
                </div>
                <div className="flex-1 grid grid-cols-2 gap-3 min-h-0">
                  {[
                    { slot: "A (Select)", photo: leftPhoto },
                    { slot: "B (Candidate)", photo: rightPhoto },
                  ].map(({ slot, photo }) => {
                    const cull = photo ? cullMap[photo.id] : undefined;
                    return (
                      <div
                        key={slot}
                        className="glass-card overflow-hidden flex flex-col min-h-0"
                        style={{ border: "1px solid var(--hairline)" }}
                      >
                        <div className="px-3 py-1.5 border-b flex items-center justify-between text-[11px]" style={{ borderColor: "var(--hairline)" }}>
                          <span className="font-semibold truncate">{slot}: {photo?.filename ?? "—"}</span>
                          {photo && (
                            <div className="flex items-center gap-1 shrink-0">
                              {cull && (
                                <span className="px-1.5 py-0.5 rounded font-mono-num text-[10px]" style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}>
                                  Score {Math.round(cull.quality_score)}
                                </span>
                              )}
                              <button
                                type="button"
                                onClick={() => onUpdateMeta(photo.id, undefined, photo.flag === "pick" ? "none" : "pick")}
                                className="px-2 py-0.5 rounded text-[10px] font-semibold cursor-pointer"
                                style={{
                                  background: photo.flag === "pick" ? "rgba(52,211,153,0.18)" : "var(--control-bg)",
                                  color: photo.flag === "pick" ? "var(--ok)" : "var(--ink-2)",
                                }}
                              >
                                Pick
                              </button>
                              <button
                                type="button"
                                onClick={() => onOpenDevelop(photo.id)}
                                className="px-2 py-0.5 rounded text-[10px] font-semibold cursor-pointer"
                                style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                              >
                                Develop
                              </button>
                            </div>
                          )}
                        </div>
                        <div
                          className="flex-1 overflow-hidden relative flex items-center justify-center cursor-grab active:cursor-grabbing select-none"
                          style={{ background: "#0B0D12" }}
                          onWheel={(e) => {
                            e.preventDefault();
                            const delta = e.deltaY < 0 ? 0.2 : -0.2;
                            setCompareZoom((z) => Math.max(1, Math.min(4, Number((z + delta).toFixed(2)))));
                          }}
                          onMouseDown={(e) => {
                            setCompareDragging(true);
                            setCompareDragStart({ x: e.clientX - comparePan.x, y: e.clientY - comparePan.y });
                          }}
                          onMouseMove={(e) => {
                            if (!compareDragging) return;
                            setComparePan({ x: e.clientX - compareDragStart.x, y: e.clientY - compareDragStart.y });
                          }}
                          onMouseUp={() => setCompareDragging(false)}
                          onMouseLeave={() => setCompareDragging(false)}
                        >
                          {photo && thumbnails[photo.id] ? (
                            <img
                              src={thumbnails[photo.id]}
                              alt={photo.filename}
                              draggable={false}
                              className="max-w-full max-h-full object-contain pointer-events-none"
                              style={{
                                transform: `translate(${comparePan.x}px, ${comparePan.y}px) scale(${compareZoom})`,
                                transition: compareDragging ? "none" : "transform 60ms linear",
                              }}
                            />
                          ) : (
                            <span className="text-xs" style={{ color: "var(--ink-3)" }}>Chọn ảnh để so sánh</span>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })()
        ) : viewMode === "survey" ? (
          (() => {
            const surveyList =
              selectedIds.length >= 2
                ? filtered.filter((p) => selectedIds.includes(p.id))
                : filtered.slice(0, 6);
            const cols = surveyList.length <= 2 ? 2 : surveyList.length <= 4 ? 2 : 3;
            return (
              <div className="flex-1 overflow-y-auto p-5">
                <div
                  className="grid gap-4 h-full"
                  style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}
                >
                  {surveyList.map((photo) => {
                    const cull = cullMap[photo.id];
                    return (
                      <div
                        key={photo.id}
                        className="glass-card overflow-hidden flex flex-col"
                        style={{
                          border: "1px solid var(--hairline)",
                          opacity: photo.flag === "reject" ? 0.45 : 1,
                        }}
                      >
                        <div
                          onClick={() => onOpenDevelop(photo.id)}
                          className="flex-1 min-h-[180px] relative flex items-center justify-center cursor-pointer overflow-hidden"
                          style={{ background: "#0B0D12" }}
                        >
                          {thumbnails[photo.id] && (
                            <img
                              src={thumbnails[photo.id]}
                              alt={photo.filename}
                              className="w-full h-full object-contain"
                            />
                          )}
                          {cull && (
                            <span
                              className="absolute top-2 left-2 px-1.5 py-0.5 rounded text-[10px] font-mono-num"
                              style={{
                                background: cull.blink_detected
                                  ? "rgba(239,68,68,0.85)"
                                  : "rgba(15,17,22,0.78)",
                                color: "#FFFFFF",
                              }}
                            >
                              {cull.blink_detected
                                ? "Nhắm mắt"
                                : `Score ${Math.round(cull.quality_score)}`}
                            </span>
                          )}
                        </div>
                        <div className="px-3 py-2 flex items-center justify-between text-xs gap-2">
                          <span className="truncate font-medium">{photo.filename}</span>
                          <div className="flex items-center gap-1 shrink-0">
                            <button
                              type="button"
                              onClick={() => onUpdateMeta(photo.id, undefined, photo.flag === "pick" ? "none" : "pick")}
                              className="px-2 py-0.5 rounded text-[10px] font-semibold cursor-pointer"
                              style={{
                                background: photo.flag === "pick" ? "rgba(52,211,153,0.18)" : "var(--control-bg)",
                                color: photo.flag === "pick" ? "var(--ok)" : "var(--ink-2)",
                              }}
                            >
                              Pick
                            </button>
                            <button
                              type="button"
                              onClick={() => onUpdateMeta(photo.id, undefined, photo.flag === "reject" ? "none" : "reject")}
                              className="px-2 py-0.5 rounded text-[10px] font-semibold cursor-pointer"
                              style={{
                                background: photo.flag === "reject" ? "rgba(239,68,68,0.18)" : "var(--control-bg)",
                                color: photo.flag === "reject" ? "var(--err)" : "var(--ink-2)",
                              }}
                            >
                              Reject
                            </button>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })()
        ) : (
        <div ref={scrollParentRef} className="flex-1 overflow-y-auto p-5">
          {filtered.length > 0 ? (
            <div
              style={{
                height: `${rowVirtualizer.getTotalSize()}px`,
                width: "100%",
                position: "relative",
              }}
            >
              {rowVirtualizer.getVirtualItems().map((vRow) => {
                const startIdx = vRow.index * gridCols;
                const rowItems = filtered.slice(startIdx, startIdx + gridCols);
                return (
                  <div
                    key={vRow.key}
                    data-index={vRow.index}
                    ref={rowVirtualizer.measureElement}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      transform: `translateY(${vRow.start}px)`,
                      paddingBottom: "16px",
                    }}
                  >
                    <div
                      className="grid gap-4"
                      style={{ gridTemplateColumns: `repeat(${gridCols}, minmax(0, 1fr))` }}
                    >
                      {rowItems.map((photo) => {
                        const isSelected = selectedIds.includes(photo.id);
                        const isActive = activePhotoId === photo.id;
                        const thumb = thumbnails[photo.id];
                        return (
                          <div
                            key={photo.id}
                            onDoubleClick={() => onOpenDevelop(photo.id)}
                            className="group glass-card overflow-hidden flex flex-col transition-transform duration-150"
                            style={{
                              outline: isSelected
                                ? "2px solid var(--accent)"
                                : isActive
                                  ? "1.5px solid var(--hairline-strong)"
                                  : "1px solid var(--hairline)",
                              opacity: photo.flag === "reject" ? 0.55 : 1,
                            }}
                          >
                            <div
                              onClick={() => onOpenDevelop(photo.id)}
                              className="relative aspect-[3/2] overflow-hidden cursor-pointer flex items-center justify-center"
                              style={{ background: "#0C0E13" }}
                            >
                              {thumb ? (
                                <img
                                  src={thumb}
                                  alt={photo.filename}
                                  loading="lazy"
                                  className="w-full h-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                                />
                              ) : (
                                <span className="text-[11px]" style={{ color: "var(--ink-3)" }}>
                                  Đang tải...
                                </span>
                              )}

                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onToggleSelect(photo.id);
                                }}
                                className="absolute top-2 left-2 w-6 h-6 rounded-md flex items-center justify-center cursor-pointer transition-opacity"
                                style={{
                                  background: isSelected ? "var(--accent)" : "rgba(15,17,22,0.68)",
                                  color: "#FFFFFF",
                                  opacity: isSelected ? 1 : 0.78,
                                }}
                              >
                                {isSelected ? (
                                  <Check className="w-3.5 h-3.5" />
                                ) : (
                                  <CheckSquare className="w-3.5 h-3.5 opacity-60" />
                                )}
                              </button>

                              <div className="absolute top-2 right-2 flex items-center gap-1">
                                {photo.copy_name && (
                                  <span
                                    className="px-1.5 py-0.5 rounded text-[9px] font-semibold"
                                    style={{ background: "rgba(59,130,246,0.85)", color: "#FFFFFF" }}
                                  >
                                    {photo.copy_name}
                                  </span>
                                )}
                                {photo.stack_id && (
                                  <span
                                    className="px-1.5 py-0.5 rounded text-[9px] font-semibold"
                                    style={{ background: "rgba(16,185,129,0.85)", color: "#FFFFFF" }}
                                  >
                                    STACK
                                  </span>
                                )}
                                {photo.edited && (
                                  <span
                                    className="px-1.5 py-0.5 rounded text-[9px] font-semibold"
                                    style={{ background: "rgba(244,63,94,0.85)", color: "#FFFFFF" }}
                                  >
                                    EDITED
                                  </span>
                                )}
                                <span
                                  className="px-1.5 py-0.5 rounded text-[9px] font-mono-num"
                                  style={{ background: "rgba(0,0,0,0.65)", color: "#E2E8F0" }}
                                >
                                  {photo.format_label}
                                </span>
                              </div>

                              {photo.color_label !== "none" && COLOR_DOTS[photo.color_label] && (
                                <span
                                  className="absolute bottom-2 left-2 w-2.5 h-2.5 rounded-full"
                                  style={{ background: COLOR_DOTS[photo.color_label] }}
                                />
                              )}

                              {cullMap[photo.id] && (
                                <div className="absolute bottom-2 right-2 flex items-center gap-1">
                                  {cullMap[photo.id].blink_detected && (
                                    <span
                                      className="px-1.5 py-0.5 rounded text-[9px] font-semibold flex items-center gap-0.5"
                                      style={{ background: "rgba(239,68,68,0.9)", color: "#FFFFFF" }}
                                    >
                                      <EyeOff className="w-2.5 h-2.5" /> Blink
                                    </span>
                                  )}
                                  {cullMap[photo.id].burst_group_id !== null && (
                                    <span
                                      className="px-1.5 py-0.5 rounded text-[9px] font-mono-num font-semibold"
                                      style={{
                                        background: cullMap[photo.id].is_burst_winner
                                          ? "rgba(16,185,129,0.9)"
                                          : "rgba(30,41,59,0.85)",
                                        color: "#FFFFFF",
                                      }}
                                    >
                                      B#{cullMap[photo.id].burst_group_id}
                                      {cullMap[photo.id].is_burst_winner ? " ★" : ""}
                                    </span>
                                  )}
                                  <span
                                    className="px-1.5 py-0.5 rounded text-[9px] font-mono-num"
                                    style={{ background: "rgba(0,0,0,0.72)", color: "#E2E8F0" }}
                                  >
                                    {Math.round(cullMap[photo.id].quality_score)}
                                  </span>
                                </div>
                              )}
                            </div>

                            <div className="p-2.5 space-y-1.5">
                              <div className="flex items-center justify-between gap-2">
                                <span className="text-xs font-medium truncate" title={photo.filename}>
                                  {photo.filename}
                                </span>
                                <span className="text-[10px] font-mono-num shrink-0" style={{ color: "var(--ink-3)" }}>
                                  {photo.width}×{photo.height}
                                </span>
                              </div>

                              <div className="flex items-center justify-between">
                                <div className="flex items-center gap-0.5">
                                  {[1, 2, 3, 4, 5].map((s) => (
                                    <button
                                      key={s}
                                      type="button"
                                      onClick={() => onUpdateMeta(photo.id, photo.rating === s ? 0 : s)}
                                      className="cursor-pointer p-0.5"
                                      style={{ color: s <= photo.rating ? "#FBBF24" : "var(--ink-3)" }}
                                    >
                                      <Star className="w-3 h-3" fill={s <= photo.rating ? "currentColor" : "none"} />
                                    </button>
                                  ))}
                                </div>

                                <div className="flex items-center gap-0.5">
                                  <button
                                    type="button"
                                    onClick={() => onCreateVirtualCopy(photo.id)}
                                    className="p-1 rounded cursor-pointer opacity-65 hover:opacity-100"
                                    style={{ color: "var(--ink-2)" }}
                                    title="Tạo Virtual Copy (không nhân đôi file gốc)"
                                  >
                                    <CopyPlus className="w-3 h-3" />
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => onSyncXmpSidecar(photo.id, "write")}
                                    className="p-1 rounded cursor-pointer opacity-65 hover:opacity-100"
                                    style={{ color: "var(--ink-2)" }}
                                    title="Ghi file .xmp sidecar cạnh ảnh gốc (Lightroom Classic sync)"
                                  >
                                    <FileCode2 className="w-3 h-3" />
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() =>
                                      onUpdateMeta(photo.id, undefined, photo.flag === "pick" ? "none" : "pick")
                                    }
                                    className="p-1 rounded cursor-pointer"
                                    style={{
                                      color: photo.flag === "pick" ? "var(--ok)" : "var(--ink-3)",
                                      background: photo.flag === "pick" ? "rgba(52,211,153,0.14)" : "transparent",
                                    }}
                                    title="Đánh dấu Pick (Phím P)"
                                  >
                                    <Flag className="w-3 h-3" />
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => onDeletePhoto(photo.id)}
                                    className="p-1 rounded cursor-pointer opacity-60 hover:opacity-100"
                                    style={{ color: "var(--ink-3)" }}
                                    title="Gỡ khỏi Catalog (không xoá file gốc)"
                                  >
                                    <Trash2 className="w-3 h-3" />
                                  </button>
                                </div>
                              </div>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="flex flex-col items-center justify-center py-20 gap-3" style={{ color: "var(--ink-3)" }}>
              <p className="text-sm">Thư viện đang trống hoặc không có ảnh khớp bộ lọc.</p>
              <button
                type="button"
                onClick={onImportFiles}
                className="px-4 py-2 rounded-xl text-xs font-semibold cursor-pointer"
                style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
              >
                Nhập ảnh JPG / PNG / HEIC / RAW ngay
              </button>
            </div>
          )}
        </div>
        )}
      </div>
    </div>
  );
};
