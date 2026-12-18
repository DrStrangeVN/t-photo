// language: TypeScript, file: src/components/LibraryView.tsx, target: React 19
import React, { useMemo, useState } from "react";
import {
  Check,
  CheckSquare,
  Download,
  Flag,
  FolderPlus,
  ImagePlus,
  Search,
  SlidersHorizontal,
  Star,
  Trash2,
  X,
} from "lucide-react";
import type { CatalogPhoto } from "../types/photo";

interface Props {
  photos: CatalogPhoto[];
  thumbnails: Record<string, string>;
  activePhotoId: string | null;
  selectedIds: string[];
  onToggleSelect: (id: string) => void;
  onSelectAll: (ids: string[]) => void;
  onClearSelection: () => void;
  onOpenDevelop: (id: string) => void;
  onImportFiles: () => void;
  onImportFolder: () => void;
  onUpdateMeta: (id: string, rating?: number, flag?: string, colorLabel?: string) => void;
  onDeletePhoto: (id: string) => void;
  onSyncSelected: () => void;
  onBatchExport: () => void;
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
  activePhotoId,
  selectedIds,
  onToggleSelect,
  onSelectAll,
  onClearSelection,
  onOpenDevelop,
  onImportFiles,
  onImportFolder,
  onUpdateMeta,
  onDeletePhoto,
  onSyncSelected,
  onBatchExport,
}) => {
  const [query, setQuery] = useState("");
  const [minStars, setMinStars] = useState(0);
  const [flagFilter, setFlagFilter] = useState<"all" | "pick" | "edited">("all");
  const [gridCols, setGridCols] = useState(4);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return photos.filter((p) => {
      if (minStars > 0 && p.rating < minStars) return false;
      if (flagFilter === "pick" && p.flag !== "pick") return false;
      if (flagFilter === "edited" && !p.edited) return false;
      if (q && !p.filename.toLowerCase().includes(q) && !p.format_label.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [photos, query, minStars, flagFilter]);

  return (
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
                ["all", `Tất cả (${photos.length})`],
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

        <div className="flex items-center gap-2">
          <div className="flex items-center gap-1.5 mr-2">
            <span className="text-[10px]" style={{ color: "var(--ink-3)" }}>Cỡ lưới</span>
            <input
              type="range"
              className="lr-slider w-20"
              min={2}
              max={6}
              step={1}
              value={gridCols}
              onChange={(e) => setGridCols(Number(e.target.value))}
            />
          </div>
          <button
            type="button"
            onClick={onImportFiles}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
            style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
          >
            <ImagePlus className="w-3.5 h-3.5" /> Nhập ảnh
          </button>
          <button
            type="button"
            onClick={onImportFolder}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium cursor-pointer"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          >
            <FolderPlus className="w-3.5 h-3.5" /> Nhập thư mục
          </button>
        </div>
      </div>

      {/* Multi-Select Batch Action Strip */}
      {selectedIds.length > 0 && (
        <div
          className="px-4 py-2 border-b flex items-center justify-between text-xs"
          style={{ background: "var(--accent-soft)", borderColor: "var(--hairline)" }}
        >
          <span className="font-medium" style={{ color: "var(--accent-text)" }}>
            Đang chọn {selectedIds.length} ảnh
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onSelectAll(filtered.map((p) => p.id))}
              className="px-2.5 py-1 rounded-md cursor-pointer"
              style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            >
              Chọn tất cả ({filtered.length})
            </button>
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

      {/* Photo Grid */}
      <div className="flex-1 overflow-y-auto p-5">
        <div
          className="grid gap-4"
          style={{ gridTemplateColumns: `repeat(${gridCols}, minmax(0, 1fr))` }}
        >
          {filtered.map((photo) => {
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
                      className="w-full h-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                    />
                  ) : (
                    <span className="text-[11px]" style={{ color: "var(--ink-3)" }}>
                      Đang tải...
                    </span>
                  )}

                  {/* Top-Left Select Checkbox */}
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
                    {isSelected ? <Check className="w-3.5 h-3.5" /> : <CheckSquare className="w-3.5 h-3.5 opacity-60" />}
                  </button>

                  {/* Top-Right Format & Edited Badges */}
                  <div className="absolute top-2 right-2 flex items-center gap-1">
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

                  {/* Color label indicator */}
                  {photo.color_label !== "none" && COLOR_DOTS[photo.color_label] && (
                    <span
                      className="absolute bottom-2 left-2 w-2.5 h-2.5 rounded-full"
                      style={{ background: COLOR_DOTS[photo.color_label] }}
                    />
                  )}
                </div>

                {/* Metadata Footer */}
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
                    {/* Star Ratings 1..5 */}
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

                    {/* Pick Flag & Remove */}
                    <div className="flex items-center gap-1">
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

        {filtered.length === 0 && (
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
    </div>
  );
};
