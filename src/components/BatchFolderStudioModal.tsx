// language: TypeScript, file: src/components/BatchFolderStudioModal.tsx, target: React 19 + Tauri v2
import React, { useEffect, useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  CheckCircle2,
  Crop,
  FolderOpen,
  FolderOutput,
  ImagePlus,
  Layers,
  Play,
  Save,
  Search,
  SlidersHorizontal,
  Sparkles,
  Stamp,
  Type,
  X,
} from "lucide-react";
import { api } from "../engine/tauriApi";
import type {
  BatchFolderScanResult,
  BatchRenameConfig,
  BrandLogoItem,
  CatalogPhoto,
  DevelopParams,
  ExportColorSpace,
  ExportFormat,
  FolderBatchPipelineResult,
  LogoAnchor,
  LogoOverlayParams,
  PhotoPreset,
} from "../types/photo";
import { defaultLogoOverlayParams } from "../types/photo";

interface BatchProgressPayload {
  completed: number;
  total: number;
  succeeded: number;
  failed: number;
  current_file: string;
}

interface Props {
  open: boolean;
  onClose: () => void;
  photos: CatalogPhoto[];
  selectedIds: string[];
  activePhoto: CatalogPhoto | null;
  currentParams: DevelopParams;
  presets: PhotoPreset[];
  savedLogos: BrandLogoItem[];
  onSavePreset: (name: string, category: string) => Promise<void>;
  onImportLogo: () => Promise<void>;
  onOpenSampleInDevelop: (filePath: string) => Promise<void>;
  onNotify: (msg: string) => void;
}

const FORMAT_EXT: Record<ExportFormat, string> = {
  jpeg: "jpg",
  hdrjpeg: "jpg",
  png: "png",
  png16: "png",
  webp: "webp",
  tiff: "tiff",
  tiff16: "tiff",
  heic: "heic",
  avif: "avif",
};

function sanitizeStem(raw: string): string {
  const cleaned = raw.replace(/[/\\:*?"<>|\0]/g, "_").trim().replace(/^\.+|\.+$/g, "");
  return cleaned || "photo";
}

function previewBatchFilename(
  originalFilename: string,
  folderName: string,
  presetName: string,
  index: number,
  cfg: BatchRenameConfig,
  ext: string,
): string {
  const stem = originalFilename.replace(/\.[^.]+$/, "") || "photo";
  const seq = (cfg.start_number || 1) + index;
  const now = new Date();
  const pad2 = (n: number) => String(n).padStart(2, "0");
  const dateStr = `${now.getFullYear()}${pad2(now.getMonth() + 1)}${pad2(now.getDate())}`;
  const datetimeStr = `${dateStr}_${pad2(now.getHours())}${pad2(now.getMinutes())}${pad2(now.getSeconds())}`;

  const tpl = cfg.template.trim() || "{name}_{seq:03}";
  let out = tpl
    .replaceAll("{name}", stem)
    .replaceAll("{prefix}", cfg.prefix.trim() || "TPhoto")
    .replaceAll("{date}", dateStr)
    .replaceAll("{datetime}", datetimeStr)
    .replaceAll("{folder}", sanitizeStem(folderName))
    .replaceAll("{preset}", sanitizeStem(presetName))
    .replaceAll("{seq:06}", String(seq).padStart(6, "0"))
    .replaceAll("{seq:05}", String(seq).padStart(5, "0"))
    .replaceAll("{seq:04}", String(seq).padStart(4, "0"))
    .replaceAll("{seq:03}", String(seq).padStart(3, "0"))
    .replaceAll("{seq:02}", String(seq).padStart(2, "0"))
    .replaceAll("{seq}", String(seq));

  if (cfg.find_text) {
    out = out.split(cfg.find_text).join(cfg.replace_text);
  }
  if (cfg.case_mode === "lower") out = out.toLowerCase();
  else if (cfg.case_mode === "upper") out = out.toUpperCase();

  return `${sanitizeStem(out)}.${ext}`;
}

const ASPECT_OPTIONS: Array<{ id: string; label: string }> = [
  { id: "none", label: "Không cắt" },
  { id: "original", label: "Nguyên bản (gọn viền xoay)" },
  { id: "16:9", label: "16:9 Ngang" },
  { id: "3:2", label: "3:2 DSLR" },
  { id: "4:3", label: "4:3" },
  { id: "4:5", label: "4:5 Instagram" },
  { id: "1:1", label: "1:1 Vuông" },
  { id: "9:16", label: "9:16 Story" },
];

const RENAME_TOKENS = ["{prefix}", "{name}", "{seq:03}", "{seq:04}", "{date}", "{folder}", "{preset}"];

const LOGO_ANCHORS: Array<{ id: LogoAnchor; label: string }> = [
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

export const BatchFolderStudioModal: React.FC<Props> = ({
  open,
  onClose,
  photos,
  selectedIds,
  activePhoto,
  currentParams,
  presets,
  savedLogos,
  onSavePreset,
  onImportLogo,
  onOpenSampleInDevelop,
  onNotify,
}) => {
  // 1. Source state
  const [sourceMode, setSourceMode] = useState<"folder" | "catalog">("folder");
  const [folderScan, setFolderScan] = useState<BatchFolderScanResult | null>(null);
  const [catalogScope, setCatalogScope] = useState<"selected" | "all">(
    selectedIds.length > 0 ? "selected" : "all",
  );
  const [scanningFolder, setScanningFolder] = useState(false);

  // 2. Geometry (Auto Straighten + Auto Crop)
  const [autoStraighten, setAutoStraighten] = useState(true);
  const [autoCropAspect, setAutoCropAspect] = useState<string>("none");

  // 3. Color Look / Sample Photo / Preset
  const [lookMode, setLookMode] = useState<"sample" | "preset" | "none">("sample");
  const [selectedPresetId, setSelectedPresetId] = useState<string>("");
  const [presetQuery, setPresetQuery] = useState("");
  const [presetAmount, setPresetAmount] = useState(100);
  const [autoEnhance, setAutoEnhance] = useState(false);
  const [newPresetName, setNewPresetName] = useState("");
  const [savingPreset, setSavingPreset] = useState(false);

  // 4. Brand Logo & Watermark
  const [logoCfg, setLogoCfg] = useState<LogoOverlayParams>(() => {
    if (currentParams.logo_overlay?.enabled && currentParams.logo_overlay.logo_path) {
      return { ...currentParams.logo_overlay };
    }
    return defaultLogoOverlayParams();
  });
  const [watermarkText, setWatermarkText] = useState("");

  // 5. Batch Rename
  const [rename, setRename] = useState<BatchRenameConfig>({
    template: "{prefix}_{seq:03}",
    prefix: "TPhoto",
    start_number: 1,
    find_text: "",
    replace_text: "",
    case_mode: "keep",
  });

  // 6. Export Format & Output
  const [outputDir, setOutputDir] = useState("");
  const [format, setFormat] = useState<ExportFormat>("jpeg");
  const [quality, setQuality] = useState(94);
  const [colorSpace, setColorSpace] = useState<ExportColorSpace>("display_p3");
  const [maxEdge, setMaxEdge] = useState<string>("");
  const [upscale2x, setUpscale2x] = useState(false);
  const [stripMetadata, setStripMetadata] = useState(false);

  // Live run progress & result
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<BatchProgressPayload | null>(null);
  const [result, setResult] = useState<FolderBatchPipelineResult | null>(null);

  useEffect(() => {
    if (!open) return;
    const unlistenPromise = listen<BatchProgressPayload>("batch-pipeline-progress", (ev) => {
      setProgress(ev.payload);
    });
    return () => {
      unlistenPromise.then((u) => u());
    };
  }, [open]);

  // Sync catalog scope default when modal reopens
  useEffect(() => {
    if (open && selectedIds.length > 0) {
      setCatalogScope("selected");
    }
  }, [open, selectedIds.length]);

  const filteredPresets = useMemo(() => {
    const q = presetQuery.trim().toLowerCase();
    if (!q) return presets.slice(0, 80);
    return presets
      .filter(
        (p) =>
          p.name.toLowerCase().includes(q) ||
          p.category.toLowerCase().includes(q) ||
          p.tags.some((t) => t.toLowerCase().includes(q)),
      )
      .slice(0, 80);
  }, [presets, presetQuery]);

  const selectedPreset = useMemo(
    () => presets.find((p) => p.id === selectedPresetId) ?? null,
    [presets, selectedPresetId],
  );

  const sourceItems = useMemo(() => {
    if (sourceMode === "folder") {
      return folderScan?.files ?? [];
    }
    const list =
      catalogScope === "selected" && selectedIds.length > 0
        ? photos.filter((p) => selectedIds.includes(p.id))
        : photos;
    return list.map((p) => ({ path: p.path, filename: p.filename, size_bytes: p.file_size }));
  }, [sourceMode, folderScan, catalogScope, selectedIds, photos]);

  const folderName = sourceMode === "folder" ? folderScan?.folder_name || "Batch" : "Catalog";
  const presetLabel =
    lookMode === "preset"
      ? selectedPreset?.name || "Preset"
      : lookMode === "sample"
        ? activePhoto?.filename.replace(/\.[^.]+$/, "") || "SampleLook"
        : "Original";

  const renamePreviews = useMemo(() => {
    const ext = FORMAT_EXT[format] ?? "jpg";
    return sourceItems.slice(0, 5).map((item, idx) => ({
      src: item.filename,
      dst: previewBatchFilename(item.filename, folderName, presetLabel, idx, rename, ext),
    }));
  }, [sourceItems, folderName, presetLabel, rename, format]);

  if (!open) return null;

  const handlePickSourceFolder = async () => {
    const dir = await api.pickFolder();
    if (!dir) return;
    setScanningFolder(true);
    setResult(null);
    try {
      const scan = await api.scanBatchFolder(dir);
      setFolderScan(scan);
      setRename((prev) => ({
        ...prev,
        prefix: prev.prefix === "TPhoto" ? sanitizeStem(scan.folder_name) : prev.prefix,
      }));
      if (!outputDir) {
        setOutputDir(`${scan.folder_path}/TPhoto_Export`);
      }
      onNotify(`Đã quét thư mục "${scan.folder_name}": tìm thấy ${scan.total_count} ảnh.`);
    } catch (err) {
      onNotify(`Lỗi quét thư mục: ${String(err)}`);
    } finally {
      setScanningFolder(false);
    }
  };

  const handleSaveSampleAsPreset = async () => {
    const trimmed = newPresetName.trim();
    if (!trimmed || savingPreset) return;
    setSavingPreset(true);
    try {
      await onSavePreset(trimmed, "Batch Sample");
      setNewPresetName("");
      onNotify(`Đã lưu bộ lọc mẫu "${trimmed}" vào thư viện Preset!`);
    } finally {
      setSavingPreset(false);
    }
  };

  const handleRunBatch = async () => {
    if (running || sourceItems.length === 0) return;
    let targetOut = outputDir.trim();
    if (!targetOut) {
      const picked = await api.pickFolder();
      if (!picked) return;
      targetOut = picked;
      setOutputDir(picked);
    }

    const developTemplate: DevelopParams | null =
      lookMode === "sample"
        ? currentParams
        : lookMode === "preset" && selectedPreset
          ? selectedPreset.params
          : null;

    setRunning(true);
    setResult(null);
    setProgress({
      completed: 0,
      total: sourceItems.length,
      succeeded: 0,
      failed: 0,
      current_file: sourceItems[0]?.filename ?? "",
    });
    try {
      const res = await api.runFolderBatchPipeline({
        source_paths: sourceItems.map((i) => i.path),
        folder_name: folderName,
        output_dir: targetOut,
        auto_straighten: autoStraighten,
        auto_crop_aspect: autoCropAspect === "none" ? null : autoCropAspect,
        auto_enhance: autoEnhance,
        develop_template: developTemplate,
        preset_name: presetLabel,
        preset_amount: presetAmount,
        logo_overlay: logoCfg.enabled && logoCfg.logo_path ? logoCfg : null,
        rename,
        format,
        quality,
        max_edge: maxEdge.trim() ? Number(maxEdge) || null : null,
        upscale_2x: upscale2x,
        color_space: colorSpace,
        strip_metadata: stripMetadata,
        watermark_text: watermarkText.trim() || null,
      });
      setResult(res);
      onNotify(`Hoàn tất Batch Thư mục: ${res.succeeded}/${res.total} ảnh đã xuất tại ${res.output_dir}`);
    } catch (err) {
      onNotify(`Lỗi Batch Pipeline: ${String(err)}`);
    } finally {
      setRunning(false);
    }
  };

  const pct = progress && progress.total > 0 ? Math.round((progress.completed / progress.total) * 100) : 0;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ background: "rgba(5, 7, 12, 0.68)", backdropFilter: "blur(8px)" }}
      onClick={() => !running && onClose()}
    >
      <div
        className="w-full max-w-5xl max-h-[90vh] rounded-2xl overflow-hidden flex flex-col border glass-panel shadow-2xl"
        style={{ borderColor: "var(--hairline-strong)" }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Modal Header */}
        <div
          className="px-5 py-3.5 border-b flex items-center justify-between shrink-0"
          style={{ borderColor: "var(--hairline)" }}
        >
          <div className="flex items-center gap-2.5">
            <div
              className="w-8 h-8 rounded-xl flex items-center justify-center"
              style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
            >
              <Layers className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold" style={{ color: "var(--ink-1)" }}>
                Lightroom Batch Folder Studio · Xử lý & Đổi tên đồng loạt
              </h2>
              <p className="text-[11px]" style={{ color: "var(--ink-3)" }}>
                Chọn thư mục → Auto Straighten & Auto Crop → Áp Preset / Ảnh mẫu → Đóng Logo PNG → Đổi tên Token → Xuất song song Rust Rayon
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={running}
            onClick={onClose}
            className="p-1.5 rounded-lg cursor-pointer disabled:opacity-40"
            style={{ color: "var(--ink-2)" }}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Scrollable 2-Column Studio Body */}
        <div className="flex-1 overflow-y-auto p-5 grid grid-cols-1 lg:grid-cols-2 gap-4 text-xs">
          {/* LEFT COLUMN: Source + Geometry + Look/Preset */}
          <div className="space-y-4">
            {/* Step 1: Source Folder / Catalog */}
            <section
              className="p-3.5 rounded-xl border space-y-2.5"
              style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
            >
              <div className="flex items-center justify-between">
                <span className="font-semibold flex items-center gap-1.5" style={{ color: "var(--ink-1)" }}>
                  <FolderOpen className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                  1. Nguồn ảnh đầu vào ({sourceItems.length} ảnh)
                </span>
                <div className="flex items-center gap-1 p-0.5 rounded-lg" style={{ background: "var(--control-bg)" }}>
                  <button
                    type="button"
                    onClick={() => setSourceMode("folder")}
                    className="px-2 py-0.5 rounded-md text-[11px] font-medium cursor-pointer"
                    style={{
                      background: sourceMode === "folder" ? "var(--accent-soft)" : "transparent",
                      color: sourceMode === "folder" ? "var(--accent-text)" : "var(--ink-2)",
                    }}
                  >
                    Thư mục trên máy
                  </button>
                  <button
                    type="button"
                    onClick={() => setSourceMode("catalog")}
                    className="px-2 py-0.5 rounded-md text-[11px] font-medium cursor-pointer"
                    style={{
                      background: sourceMode === "catalog" ? "var(--accent-soft)" : "transparent",
                      color: sourceMode === "catalog" ? "var(--accent-text)" : "var(--ink-2)",
                    }}
                  >
                    Trong Catalog ({photos.length})
                  </button>
                </div>
              </div>

              {sourceMode === "folder" ? (
                <div className="space-y-2">
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={handlePickSourceFolder}
                      disabled={scanningFolder}
                      className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg font-semibold cursor-pointer"
                      style={{ background: "var(--accent)", color: "#FFFFFF" }}
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                      {scanningFolder ? "Đang quét..." : folderScan ? "Đổi thư mục ảnh" : "Chọn thư mục ảnh"}
                    </button>
                    {folderScan && (
                      <span className="text-[11px] truncate flex-1 font-mono-num" style={{ color: "var(--ink-2)" }}>
                        {folderScan.folder_path}
                      </span>
                    )}
                  </div>

                  {folderScan && folderScan.files.length > 0 && (
                    <div
                      className="max-h-28 overflow-y-auto rounded-lg p-1.5 space-y-1 border"
                      style={{ background: "var(--control-bg)", borderColor: "var(--hairline)" }}
                    >
                      {folderScan.files.slice(0, 40).map((f) => (
                        <div
                          key={f.path}
                          className="flex items-center justify-between px-2 py-1 rounded-md hover:bg-white/5"
                        >
                          <span className="truncate text-[11px]" style={{ color: "var(--ink-1)" }}>
                            {f.filename}
                          </span>
                          <button
                            type="button"
                            onClick={() => {
                              onClose();
                              void onOpenSampleInDevelop(f.path);
                            }}
                            className="px-2 py-0.5 rounded text-[10px] font-medium shrink-0 ml-2 cursor-pointer"
                            style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                            title="Mở bức ảnh này vào Develop để chỉnh mẫu rồi quay lại chạy Batch cả thư mục"
                          >
                            Mở chỉnh mẫu
                          </button>
                        </div>
                      ))}
                      {folderScan.files.length > 40 && (
                        <div className="text-center text-[10px] py-1" style={{ color: "var(--ink-3)" }}>
                          ...và {folderScan.files.length - 40} ảnh khác trong thư mục
                        </div>
                      )}
                    </div>
                  )}
                </div>
              ) : (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setCatalogScope("selected")}
                    disabled={selectedIds.length === 0}
                    className="flex-1 py-1.5 rounded-lg text-[11px] font-medium cursor-pointer disabled:opacity-40"
                    style={{
                      background: catalogScope === "selected" ? "var(--accent-soft)" : "var(--control-bg)",
                      color: catalogScope === "selected" ? "var(--accent-text)" : "var(--ink-2)",
                    }}
                  >
                    Ảnh đang chọn ({selectedIds.length})
                  </button>
                  <button
                    type="button"
                    onClick={() => setCatalogScope("all")}
                    className="flex-1 py-1.5 rounded-lg text-[11px] font-medium cursor-pointer"
                    style={{
                      background: catalogScope === "all" ? "var(--accent-soft)" : "var(--control-bg)",
                      color: catalogScope === "all" ? "var(--accent-text)" : "var(--ink-2)",
                    }}
                  >
                    Toàn bộ Catalog ({photos.length})
                  </button>
                </div>
              )}
            </section>

            {/* Step 2: Auto Straighten & Auto Crop */}
            <section
              className="p-3.5 rounded-xl border space-y-2.5"
              style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
            >
              <div className="flex items-center justify-between">
                <span className="font-semibold flex items-center gap-1.5" style={{ color: "var(--ink-1)" }}>
                  <Crop className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                  2. Auto Straighten & Auto Crop từng ảnh
                </span>
                <label className="flex items-center gap-1.5 cursor-pointer text-[11px]" style={{ color: "var(--ink-1)" }}>
                  <input
                    type="checkbox"
                    checked={autoStraighten}
                    onChange={(e) => setAutoStraighten(e.target.checked)}
                    className="accent-rose-500"
                  />
                  AI tự căn thẳng chân trời
                </label>
              </div>
              <div className="grid grid-cols-4 gap-1.5">
                {ASPECT_OPTIONS.map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setAutoCropAspect(opt.id)}
                    className="px-2 py-1.5 rounded-lg text-[10px] font-medium cursor-pointer truncate"
                    style={{
                      background: autoCropAspect === opt.id ? "var(--accent-soft)" : "var(--control-bg)",
                      color: autoCropAspect === opt.id ? "var(--accent-text)" : "var(--ink-2)",
                      border: autoCropAspect === opt.id ? "1px solid var(--accent)" : "1px solid transparent",
                    }}
                    title={opt.label}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </section>

            {/* Step 3: Sample Edits / Save Preset / Pick Preset + AI Auto Enhance */}
            <section
              className="p-3.5 rounded-xl border space-y-2.5"
              style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
            >
              <div className="flex items-center justify-between">
                <span className="font-semibold flex items-center gap-1.5" style={{ color: "var(--ink-1)" }}>
                  <SlidersHorizontal className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                  3. Bộ lọc màu / Công thức ảnh mẫu
                </span>
                <label className="flex items-center gap-1.5 cursor-pointer text-[11px]" style={{ color: "var(--ink-1)" }}>
                  <input
                    type="checkbox"
                    checked={autoEnhance}
                    onChange={(e) => setAutoEnhance(e.target.checked)}
                    className="accent-rose-500"
                  />
                  <Sparkles className="w-3 h-3" style={{ color: "var(--accent-text)" }} /> AI Auto Enhance
                </label>
              </div>

              <div className="grid grid-cols-3 gap-1.5">
                {(
                  [
                    ["sample", "Chỉnh sửa ảnh mẫu"],
                    ["preset", `Chọn Preset (${presets.length})`],
                    ["none", "Giữ màu gốc"],
                  ] as const
                ).map(([id, lbl]) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setLookMode(id)}
                    className="py-1.5 px-2 rounded-lg text-[11px] font-medium cursor-pointer"
                    style={{
                      background: lookMode === id ? "var(--accent-soft)" : "var(--control-bg)",
                      color: lookMode === id ? "var(--accent-text)" : "var(--ink-2)",
                    }}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              {lookMode === "sample" && (
                <div className="space-y-2">
                  <div
                    className="px-2.5 py-2 rounded-lg text-[11px] flex items-center justify-between"
                    style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                  >
                    <span className="truncate">
                      Mẫu đang mở:{" "}
                      <strong style={{ color: "var(--ink-1)" }}>
                        {activePhoto?.filename ?? "Thông số Develop hiện tại"}
                      </strong>
                    </span>
                    <span className="font-mono-num text-[10px] shrink-0 ml-2">
                      Exp {currentParams.exposure >= 0 ? "+" : ""}
                      {currentParams.exposure.toFixed(2)} · Temp {currentParams.temperature}
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <input
                      type="text"
                      value={newPresetName}
                      onChange={(e) => setNewPresetName(e.target.value)}
                      placeholder="Đặt tên để lưu công thức mẫu thành Preset tái sử dụng..."
                      className="flex-1 px-2.5 py-1.5 rounded-lg text-[11px] outline-none"
                      style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    />
                    <button
                      type="button"
                      disabled={!newPresetName.trim() || savingPreset}
                      onClick={handleSaveSampleAsPreset}
                      className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg text-[11px] font-semibold cursor-pointer disabled:opacity-40 shrink-0"
                      style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                    >
                      <Save className="w-3 h-3" /> Lưu lọc
                    </button>
                  </div>
                </div>
              )}

              {lookMode === "preset" && (
                <div className="space-y-2">
                  <div
                    className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg"
                    style={{ background: "var(--control-bg)" }}
                  >
                    <Search className="w-3.5 h-3.5" style={{ color: "var(--ink-3)" }} />
                    <input
                      type="text"
                      value={presetQuery}
                      onChange={(e) => setPresetQuery(e.target.value)}
                      placeholder="Tìm trong 152+ Built-in, User & Adobe Lightroom Presets..."
                      className="flex-1 bg-transparent text-[11px] outline-none"
                      style={{ color: "var(--ink-1)" }}
                    />
                  </div>
                  <div
                    className="max-h-32 overflow-y-auto rounded-lg p-1 grid grid-cols-2 gap-1 border"
                    style={{ background: "var(--control-bg)", borderColor: "var(--hairline)" }}
                  >
                    {filteredPresets.map((p) => {
                      const sel = selectedPresetId === p.id;
                      return (
                        <button
                          key={p.id}
                          type="button"
                          onClick={() => setSelectedPresetId(p.id)}
                          className="text-left px-2 py-1 rounded-md cursor-pointer truncate"
                          style={{
                            background: sel ? "var(--accent-soft)" : "transparent",
                            color: sel ? "var(--accent-text)" : "var(--ink-1)",
                          }}
                        >
                          <div className="text-[11px] font-medium truncate">{p.name}</div>
                          <div className="text-[9px] opacity-65 truncate">{p.category}</div>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {lookMode !== "none" && (
                <label className="flex items-center gap-2 text-[11px]" style={{ color: "var(--ink-2)" }}>
                  Cường độ áp màu
                  <input
                    type="range"
                    className="lr-slider flex-1"
                    min={10}
                    max={200}
                    value={presetAmount}
                    onChange={(e) => setPresetAmount(Number(e.target.value))}
                  />
                  <span className="font-mono-num w-9 text-right" style={{ color: "var(--ink-1)" }}>
                    {presetAmount}%
                  </span>
                </label>
              )}
            </section>
          </div>

          {/* RIGHT COLUMN: Brand Logo + Token Batch Rename + Export */}
          <div className="space-y-4">
            {/* Step 4: Brand Logo PNG Overlay */}
            <section
              className="p-3.5 rounded-xl border space-y-2.5"
              style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
            >
              <div className="flex items-center justify-between">
                <span className="font-semibold flex items-center gap-1.5" style={{ color: "var(--ink-1)" }}>
                  <Stamp className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                  4. Đóng Logo Thương hiệu PNG & Watermark
                </span>
                <label className="flex items-center gap-1.5 cursor-pointer text-[11px]" style={{ color: "var(--ink-1)" }}>
                  <input
                    type="checkbox"
                    checked={logoCfg.enabled}
                    onChange={(e) => setLogoCfg((prev) => ({ ...prev, enabled: e.target.checked }))}
                    className="accent-rose-500"
                  />
                  Bật Logo ảnh
                </label>
              </div>

              <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5">
                <button
                  type="button"
                  onClick={onImportLogo}
                  className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 cursor-pointer"
                  style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                >
                  <ImagePlus className="w-3 h-3" /> Nạp Logo PNG
                </button>
                {savedLogos.map((item) => {
                  const sel = logoCfg.enabled && logoCfg.logo_path === item.path;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setLogoCfg((prev) => ({ ...prev, enabled: true, logo_path: item.path }))}
                      className="flex items-center gap-1.5 px-2 py-1 rounded-lg shrink-0 cursor-pointer"
                      style={{
                        background: sel ? "var(--accent-soft)" : "var(--control-bg)",
                        border: sel ? "1px solid var(--accent)" : "1px solid var(--hairline)",
                        color: sel ? "var(--accent-text)" : "var(--ink-1)",
                      }}
                    >
                      <img
                        src={convertFileSrc(item.path)}
                        alt={item.name}
                        className="w-4 h-4 object-contain"
                      />
                      <span className="text-[11px] max-w-[80px] truncate">{item.name}</span>
                    </button>
                  );
                })}
              </div>

              {logoCfg.enabled && (
                <div className="space-y-2">
                  <div className="flex items-center gap-1 flex-wrap">
                    {LOGO_ANCHORS.map((a) => (
                      <button
                        key={a.id}
                        type="button"
                        onClick={() => setLogoCfg((p) => ({ ...p, anchor: a.id }))}
                        className="w-6 h-6 rounded text-[11px] cursor-pointer"
                        style={{
                          background: logoCfg.anchor === a.id ? "var(--accent-soft)" : "var(--control-bg)",
                          color: logoCfg.anchor === a.id ? "var(--accent-text)" : "var(--ink-2)",
                        }}
                      >
                        {a.label}
                      </button>
                    ))}
                    <button
                      type="button"
                      onClick={() =>
                        setLogoCfg((p) => ({
                          ...p,
                          anchor: p.anchor === "tile" ? "bottom_right" : "tile",
                          rotation: p.anchor === "tile" ? 0 : -24,
                          opacity: p.anchor === "tile" ? 85 : 35,
                        }))
                      }
                      className="px-2 h-6 rounded text-[10px] font-medium cursor-pointer"
                      style={{
                        background: logoCfg.anchor === "tile" ? "var(--accent-soft)" : "var(--control-bg)",
                        color: logoCfg.anchor === "tile" ? "var(--accent-text)" : "var(--ink-2)",
                      }}
                    >
                      Lát chéo Tile
                    </button>
                  </div>
                  <div className="grid grid-cols-2 gap-2">
                    <label className="flex items-center gap-1.5 text-[11px]" style={{ color: "var(--ink-2)" }}>
                      Cỡ
                      <input
                        type="range"
                        className="lr-slider flex-1"
                        min={5}
                        max={55}
                        value={Math.round(logoCfg.scale)}
                        onChange={(e) => setLogoCfg((p) => ({ ...p, scale: Number(e.target.value) }))}
                      />
                      <span className="font-mono-num w-7">{Math.round(logoCfg.scale)}%</span>
                    </label>
                    <label className="flex items-center gap-1.5 text-[11px]" style={{ color: "var(--ink-2)" }}>
                      Mờ
                      <input
                        type="range"
                        className="lr-slider flex-1"
                        min={10}
                        max={100}
                        value={Math.round(logoCfg.opacity)}
                        onChange={(e) => setLogoCfg((p) => ({ ...p, opacity: Number(e.target.value) }))}
                      />
                      <span className="font-mono-num w-7">{Math.round(logoCfg.opacity)}%</span>
                    </label>
                  </div>
                </div>
              )}

              <input
                type="text"
                value={watermarkText}
                onChange={(e) => setWatermarkText(e.target.value)}
                placeholder="Watermark chữ tùy chọn (để trống nếu chỉ dùng Logo PNG)..."
                className="w-full px-2.5 py-1.5 rounded-lg text-[11px] outline-none"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              />
            </section>

            {/* Step 5: Lightroom Token Batch Rename + Live Preview */}
            <section
              className="p-3.5 rounded-xl border space-y-2.5"
              style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
            >
              <span className="font-semibold flex items-center gap-1.5" style={{ color: "var(--ink-1)" }}>
                <Type className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                5. Đổi tên đồng loạt chuẩn Lightroom (Token Rename)
              </span>

              <div className="space-y-1.5">
                <input
                  type="text"
                  value={rename.template}
                  onChange={(e) => setRename((r) => ({ ...r, template: e.target.value }))}
                  placeholder="{prefix}_{seq:03}"
                  className="w-full px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                  style={{
                    background: "var(--control-bg)",
                    color: "var(--ink-1)",
                    border: "1px solid var(--hairline-strong)",
                  }}
                />
                <div className="flex flex-wrap gap-1">
                  {RENAME_TOKENS.map((tok) => (
                    <button
                      key={tok}
                      type="button"
                      onClick={() =>
                        setRename((r) => ({
                          ...r,
                          template: r.template ? `${r.template}_${tok}` : tok,
                        }))
                      }
                      className="px-1.5 py-0.5 rounded text-[10px] font-mono-num cursor-pointer"
                      style={{ background: "var(--control-bg)", color: "var(--accent-text)" }}
                    >
                      +{tok}
                    </button>
                  ))}
                </div>
              </div>

              <div className="grid grid-cols-3 gap-2">
                <label className="space-y-0.5 text-[10px]" style={{ color: "var(--ink-3)" }}>
                  Tiền tố (Prefix)
                  <input
                    type="text"
                    value={rename.prefix}
                    onChange={(e) => setRename((r) => ({ ...r, prefix: e.target.value }))}
                    className="w-full px-2 py-1 rounded-lg text-[11px] outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  />
                </label>
                <label className="space-y-0.5 text-[10px]" style={{ color: "var(--ink-3)" }}>
                  Số bắt đầu
                  <input
                    type="number"
                    min={0}
                    value={rename.start_number}
                    onChange={(e) => setRename((r) => ({ ...r, start_number: Math.max(0, Number(e.target.value) || 0) }))}
                    className="w-full px-2 py-1 rounded-lg text-[11px] font-mono-num outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  />
                </label>
                <label className="space-y-0.5 text-[10px]" style={{ color: "var(--ink-3)" }}>
                  Kiểu chữ
                  <select
                    value={rename.case_mode}
                    onChange={(e) => setRename((r) => ({ ...r, case_mode: e.target.value as BatchRenameConfig["case_mode"] }))}
                    className="w-full px-2 py-1 rounded-lg text-[11px] outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  >
                    <option value="keep">Giữ nguyên</option>
                    <option value="lower">chữ thường</option>
                    <option value="upper">CHỮ HOA</option>
                  </select>
                </label>
              </div>

              <div className="grid grid-cols-2 gap-2">
                <input
                  type="text"
                  value={rename.find_text}
                  onChange={(e) => setRename((r) => ({ ...r, find_text: e.target.value }))}
                  placeholder="Tìm chuỗi trong tên..."
                  className="px-2 py-1 rounded-lg text-[11px] outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
                <input
                  type="text"
                  value={rename.replace_text}
                  onChange={(e) => setRename((r) => ({ ...r, replace_text: e.target.value }))}
                  placeholder="Thay bằng..."
                  className="px-2 py-1 rounded-lg text-[11px] outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
              </div>

              {/* Live Rename Preview Table */}
              {renamePreviews.length > 0 && (
                <div
                  className="rounded-lg p-2 space-y-1 border"
                  style={{ background: "rgba(0,0,0,0.22)", borderColor: "var(--hairline)" }}
                >
                  <div className="text-[10px] font-semibold uppercase tracking-wide" style={{ color: "var(--ink-3)" }}>
                    Xem trước tên xuất (5 ảnh đầu)
                  </div>
                  {renamePreviews.map((row, idx) => (
                    <div key={idx} className="flex items-center justify-between gap-2 text-[10px] font-mono-num">
                      <span className="truncate opacity-65" style={{ color: "var(--ink-2)" }}>
                        {row.src}
                      </span>
                      <span className="opacity-50">→</span>
                      <span className="truncate font-semibold" style={{ color: "#34D399" }}>
                        {row.dst}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </section>

            {/* Step 6: Export Destination & Format */}
            <section
              className="p-3.5 rounded-xl border space-y-2.5"
              style={{ background: "var(--well-bg)", borderColor: "var(--hairline)" }}
            >
              <span className="font-semibold flex items-center gap-1.5" style={{ color: "var(--ink-1)" }}>
                <FolderOutput className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                6. Định dạng & Thư mục xuất
              </span>

              <div className="flex items-center gap-2">
                <input
                  type="text"
                  value={outputDir}
                  onChange={(e) => setOutputDir(e.target.value)}
                  placeholder="Chọn thư mục đích xuất ảnh..."
                  className="flex-1 px-2.5 py-1.5 rounded-lg text-[11px] font-mono-num outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
                <button
                  type="button"
                  onClick={async () => {
                    const dir = await api.pickFolder();
                    if (dir) setOutputDir(dir);
                  }}
                  className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium cursor-pointer shrink-0"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                >
                  Chọn đích...
                </button>
              </div>

              <div className="grid grid-cols-3 gap-2">
                <select
                  value={format}
                  onChange={(e) => setFormat(e.target.value as ExportFormat)}
                  className="px-2 py-1.5 rounded-lg text-[11px] outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                >
                  <option value="jpeg">JPEG (94%)</option>
                  <option value="png">PNG 8-bit</option>
                  <option value="png16">PNG 16-bit</option>
                  <option value="webp">WebP</option>
                  <option value="heic">HEIC (Apple)</option>
                  <option value="avif">AVIF</option>
                  <option value="tiff16">TIFF 16-bit</option>
                  <option value="hdrjpeg">HDR Gain Map JPEG</option>
                </select>
                <select
                  value={colorSpace}
                  onChange={(e) => setColorSpace(e.target.value as ExportColorSpace)}
                  className="px-2 py-1.5 rounded-lg text-[11px] outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                >
                  <option value="display_p3">Display P3</option>
                  <option value="srgb">sRGB (Web)</option>
                  <option value="adobe_rgb">Adobe RGB</option>
                  <option value="pro_photo_rgb">ProPhoto RGB</option>
                </select>
                <input
                  type="number"
                  value={maxEdge}
                  onChange={(e) => setMaxEdge(e.target.value)}
                  placeholder="Cạnh dài px (gốc)"
                  className="px-2 py-1.5 rounded-lg text-[11px] font-mono-num outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
              </div>

              <div className="flex items-center justify-between gap-2 text-[11px]">
                <label className="flex items-center gap-1.5" style={{ color: "var(--ink-2)" }}>
                  Chất lượng
                  <input
                    type="range"
                    className="lr-slider w-20"
                    min={60}
                    max={100}
                    value={quality}
                    onChange={(e) => setQuality(Number(e.target.value))}
                  />
                  <span className="font-mono-num">{quality}%</span>
                </label>
                <label className="flex items-center gap-1 cursor-pointer" style={{ color: "var(--ink-2)" }}>
                  <input
                    type="checkbox"
                    checked={upscale2x}
                    onChange={(e) => setUpscale2x(e.target.checked)}
                    className="accent-rose-500"
                  />
                  Upscale 2×
                </label>
                <label className="flex items-center gap-1 cursor-pointer" style={{ color: "var(--ink-2)" }}>
                  <input
                    type="checkbox"
                    checked={stripMetadata}
                    onChange={(e) => setStripMetadata(e.target.checked)}
                    className="accent-rose-500"
                  />
                  Xoá EXIF
                </label>
              </div>
            </section>
          </div>
        </div>

        {/* Live Progress & Footer Actions */}
        <div
          className="px-5 py-3.5 border-t space-y-2.5 shrink-0"
          style={{ borderColor: "var(--hairline)", background: "var(--well-bg)" }}
        >
          {(running || result) && (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-xs">
                {running && progress ? (
                  <span style={{ color: "var(--ink-1)" }}>
                    Đang xử lý song song ({progress.completed}/{progress.total}):{" "}
                    <strong className="font-mono-num">{progress.current_file}</strong>
                  </span>
                ) : result ? (
                  <span className="flex items-center gap-1.5 font-semibold" style={{ color: "#34D399" }}>
                    <CheckCircle2 className="w-4 h-4" />
                    Hoàn tất {result.succeeded}/{result.total} ảnh
                    {result.failed > 0 ? ` (${result.failed} lỗi)` : ""} · Đã xuất vào {result.output_dir}
                  </span>
                ) : null}
                <span className="font-mono-num text-[11px]" style={{ color: "var(--ink-2)" }}>
                  {result ? "100%" : `${pct}%`}
                </span>
              </div>
              <div className="w-full h-2 rounded-full overflow-hidden" style={{ background: "var(--control-bg)" }}>
                <div
                  className="h-full transition-all duration-150"
                  style={{
                    width: `${result ? 100 : pct}%`,
                    background: result && result.failed === 0 ? "#10B981" : "var(--accent)",
                  }}
                />
              </div>
              {result && result.errors.length > 0 && (
                <div className="text-[10px] text-red-400 max-h-14 overflow-y-auto">
                  {result.errors.slice(0, 4).join(" · ")}
                </div>
              )}
            </div>
          )}

          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              {result && (
                <button
                  type="button"
                  onClick={() => void api.openFolderInFinder(result.output_dir)}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold cursor-pointer"
                  style={{ background: "rgba(16,185,129,0.2)", color: "#34D399" }}
                >
                  <FolderOpen className="w-3.5 h-3.5" /> Mở thư mục trong Finder
                </button>
              )}
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={running}
                onClick={onClose}
                className="px-3.5 py-2 rounded-xl text-xs font-medium cursor-pointer disabled:opacity-40"
                style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
              >
                Đóng
              </button>
              <button
                type="button"
                disabled={running || sourceItems.length === 0}
                onClick={handleRunBatch}
                className="flex items-center gap-1.5 px-4 py-2 rounded-xl text-xs font-bold cursor-pointer disabled:opacity-40"
                style={{ background: "var(--accent)", color: "#FFFFFF" }}
              >
                <Play className="w-3.5 h-3.5" />
                {running
                  ? `Đang xử lý (${progress?.completed ?? 0}/${sourceItems.length})...`
                  : `Chạy Batch toàn bộ (${sourceItems.length} ảnh)`}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
