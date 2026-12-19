// language: TypeScript, file: src/components/PluginsLabView.tsx, target: React 19
import React, { useMemo, useState } from "react";
import { Download, FolderInput, Palette, Plus, Sparkles, Wand2, Zap } from "lucide-react";
import type { DevelopParams, PluginInfo } from "../types/photo";

interface Props {
  plugins: PluginInfo[];
  hasActivePhoto: boolean;
  activePhotoName: string | null;
  currentParams: DevelopParams;
  onRunPlugin: (pluginId: string, intensity: number) => void;
  onRunColorMatch: (strength: number) => void;
  onInstallCustomPlugin: (name: string, category: string, badge: string, desc: string) => void;
  onImportTplugin: () => void;
  onExportTplugin: () => void;
}

export const PluginsLabView: React.FC<Props> = ({
  plugins,
  hasActivePhoto,
  activePhotoName,
  onRunPlugin,
  onRunColorMatch,
  onInstallCustomPlugin,
  onImportTplugin,
  onExportTplugin,
}) => {
  const [category, setCategory] = useState<string>("Tất cả");
  const [intensity, setIntensity] = useState<number>(100);
  const [showBuilder, setShowBuilder] = useState(false);
  const [newName, setNewName] = useState("");
  const [newDesc, setNewDesc] = useState("");

  const categories = useMemo(() => {
    const set = new Set<string>(["Tất cả"]);
    plugins.forEach((p) => set.add(p.category));
    return Array.from(set);
  }, [plugins]);

  const filtered = useMemo(
    () => (category === "Tất cả" ? plugins : plugins.filter((p) => p.category === category)),
    [plugins, category],
  );

  return (
    <div className="flex-1 flex flex-col h-full overflow-hidden">
      {/* Header Bar */}
      <div
        className="px-6 py-4 border-b flex flex-wrap items-center justify-between gap-4 glass-panel"
        style={{ borderColor: "var(--hairline)" }}
      >
        <div>
          <h2 className="text-base font-semibold tracking-tight flex items-center gap-2">
            <Wand2 className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
            Kho Plugin 1 Chạm · Ấn Là Đẹp Nét ({plugins.length})
          </h2>
          <p className="text-xs mt-0.5" style={{ color: "var(--ink-2)" }}>
            {hasActivePhoto
              ? `Đang chọn ảnh: ${activePhotoName} — bấm bất kỳ Plugin nào để áp tức thì & mở Develop tinh chỉnh tiếp.`
              : "Chọn một ảnh trong Thư viện trước để áp Plugin."}
          </p>
        </div>

        <div className="flex items-center gap-4">
          <div className="flex items-center gap-2.5 px-3 py-1.5 rounded-xl" style={{ background: "var(--well-bg)" }}>
            <span className="text-xs" style={{ color: "var(--ink-2)" }}>Cường độ Plugin</span>
            <input
              type="range"
              className="lr-slider w-28"
              min={20}
              max={180}
              step={5}
              value={intensity}
              onChange={(e) => setIntensity(Number(e.target.value))}
            />
            <span className="text-xs font-mono-num w-9 text-right" style={{ color: "var(--accent-text)" }}>
              {intensity}%
            </span>
          </div>
          <button
            type="button"
            onClick={onImportTplugin}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-medium cursor-pointer"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            title="Cài gói plugin mở rộng chuẩn T-Photo SDK (.tplugin)"
          >
            <FolderInput className="w-3.5 h-3.5" /> Nhập .tplugin
          </button>
          <button
            type="button"
            onClick={onExportTplugin}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-medium cursor-pointer"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
            title="Đóng gói Grade + Film Lab + Effect Stack thành file .tplugin SDK v1.0 để chia sẻ"
          >
            <Download className="w-3.5 h-3.5" /> Xuất .tplugin
          </button>
          <button
            type="button"
            onClick={() => setShowBuilder((s) => !s)}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-medium cursor-pointer"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          >
            <Plus className="w-3.5 h-3.5" /> Tạo Plugin từ Grade hiện tại
          </button>
        </div>
      </div>

      {/* Category Filter Pills */}
      <div className="px-6 py-2.5 border-b flex items-center gap-1.5 overflow-x-auto" style={{ borderColor: "var(--hairline)" }}>
        {categories.map((cat) => (
          <button
            key={cat}
            type="button"
            onClick={() => setCategory(cat)}
            className="px-3 py-1 rounded-full text-xs font-medium whitespace-nowrap cursor-pointer"
            style={{
              background: category === cat ? "var(--accent-soft)" : "var(--control-bg)",
              color: category === cat ? "var(--accent-text)" : "var(--ink-2)",
            }}
          >
            {cat}
          </button>
        ))}
      </div>

      {/* Custom Plugin Creator Drawer */}
      {showBuilder && (
        <div className="px-6 py-3 border-b flex flex-wrap items-center gap-2" style={{ borderColor: "var(--hairline)", background: "var(--well-bg)" }}>
          <input
            type="text"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder="Tên Plugin riêng của bạn (vd: Da Trắng Nét Căng Studio)..."
            className="px-3 py-1.5 rounded-lg text-xs w-72 outline-none"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          />
          <input
            type="text"
            value={newDesc}
            onChange={(e) => setNewDesc(e.target.value)}
            placeholder="Mô tả ngắn hiệu quả plugin..."
            className="flex-1 min-w-52 px-3 py-1.5 rounded-lg text-xs outline-none"
            style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
          />
          <button
            type="button"
            onClick={() => {
              if (!newName.trim()) return;
              onInstallCustomPlugin(
                newName.trim(),
                "User Plugins",
                "Custom",
                newDesc.trim() || "Custom T-Photo 1-Click Plugin",
              );
              setNewName("");
              setNewDesc("");
              setShowBuilder(false);
            }}
            className="px-4 py-1.5 rounded-lg text-xs font-semibold cursor-pointer"
            style={{ background: "var(--accent)", color: "#FFFFFF" }}
          >
            Cài đặt Plugin
          </button>
        </div>
      )}

      {/* 18+ Plugin Bento Cards */}
      <div className="flex-1 overflow-y-auto p-6">
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4 max-w-6xl mx-auto">
          {filtered.map((plugin) => (
            <div
              key={plugin.id}
              className="glass-card p-4 flex flex-col justify-between gap-3"
              style={{ border: "1px solid var(--hairline)" }}
            >
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span
                    className="px-2 py-0.5 rounded-full text-[10px] font-semibold"
                    style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                  >
                    {plugin.badge}
                  </span>
                  <span className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>
                    {plugin.category}
                  </span>
                </div>
                <h3 className="text-sm font-semibold leading-snug">{plugin.name}</h3>
                <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
                  {plugin.description}
                </p>
              </div>

              <button
                type="button"
                disabled={!hasActivePhoto}
                onClick={() => {
                  if (plugin.requires_reference) {
                    onRunColorMatch(Math.min(1, intensity / 100));
                  } else {
                    onRunPlugin(plugin.id, intensity);
                  }
                }}
                className="w-full py-2 rounded-xl text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-40 transition-opacity hover:opacity-90"
                style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
              >
                {plugin.requires_reference ? (
                  <>
                    <Palette className="w-3.5 h-3.5" /> Chọn ảnh mẫu &amp; Copy Màu
                  </>
                ) : plugin.id === "ai-auto-enhance" ? (
                  <>
                    <Sparkles className="w-3.5 h-3.5" /> Áp dụng ngay ({intensity}%)
                  </>
                ) : (
                  <>
                    <Zap className="w-3.5 h-3.5" /> Chạy Plugin ({intensity}%)
                  </>
                )}
              </button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
