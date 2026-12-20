// language: TypeScript, file: src/App.tsx, target: React 19 + Tauri v2
import React, { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api, type ExportOptions } from "./engine/tauriApi";
import type { LiveHistogram } from "./engine/webglPipeline";
import {
  type AiEditSuggestion,
  type AnnotationItem,
  type BrandLogoItem,
  type BrushStroke,
  type BuiltinLutInfo,
  type CanvasBackdrop,
  type CatalogCollection,
  type CatalogPhoto,
  type CompareMode,
  type DevelopParams,
  type FaceStudioAnalysis,
  type ImageAnalysis,
  type LlmConfig,
  type LlmDiscoveryResult,
  type LocalLutFile,
  type LocalMask,
  type LogoOverlayParams,
  type LutTexturePayload,
  type McpHubInfo,
  type PhotoPreset,
  type PhotoSnapshot,
  type PluginInfo,
  type ScopeFrame,
  type SoftProofMode,
  type StudioLang,
  type StudioMode,
  type TetherStatus,
  defaultDevelopParams,
  defaultLogoOverlayParams,
  defaultOpticalLensBlur,
  defaultPortraitParams,
  scaleDevelopParams,
} from "./types/photo";
import { studioMidi } from "./engine/midiController";
import type { PaletteCommand } from "./components/CommandPalette";
import { TopBar } from "./components/TopBar";
import { LeftPresetDock, type HistoryEntry } from "./components/LeftPresetDock";
import { ViewportCanvas } from "./components/ViewportCanvas";
import { RightInspector } from "./components/RightInspector";
import { Filmstrip } from "./components/Filmstrip";

// Code-split secondary studios & modals so initial Develop boot parses minimal JS
const CommandPalette = lazy(() =>
  import("./components/CommandPalette").then((m) => ({ default: m.CommandPalette })),
);
const LibraryView = lazy(() =>
  import("./components/LibraryView").then((m) => ({ default: m.LibraryView })),
);
const PluginsLabView = lazy(() =>
  import("./components/PluginsLabView").then((m) => ({ default: m.PluginsLabView })),
);
const AiMcpHubView = lazy(() =>
  import("./components/AiMcpHubView").then((m) => ({ default: m.AiMcpHubView })),
);
const ExportModal = lazy(() =>
  import("./components/ExportModal").then((m) => ({ default: m.ExportModal })),
);
const BatchFolderStudioModal = lazy(() =>
  import("./components/BatchFolderStudioModal").then((m) => ({ default: m.BatchFolderStudioModal })),
);
const ShortcutModal = lazy(() =>
  import("./components/ShortcutModal").then((m) => ({ default: m.ShortcutModal })),
);
const TrayPopoverView = lazy(() =>
  import("./components/TrayPopoverView").then((m) => ({ default: m.TrayPopoverView })),
);

async function loadBestPreviewUrl(photoId: string): Promise<string> {
  try {
    return await api.getPhotoPreviewUrl(photoId, 2048);
  } catch {
    const prev = await api.getPhotoPreview(photoId, 1800);
    return prev.data_url;
  }
}

const EMPTY_HISTOGRAM: LiveHistogram = {
  r: new Array(64).fill(0),
  g: new Array(64).fill(0),
  b: new Array(64).fill(0),
  luma: new Array(64).fill(0),
  shadowClip: false,
  highlightClip: false,
};

export const App: React.FC = () => {
  const isPopover = useMemo(
    () => new URLSearchParams(window.location.search).get("view") === "popover",
    [],
  );

  if (isPopover) {
    return (
      <Suspense fallback={null}>
        <TrayPopoverView />
      </Suspense>
    );
  }

  return <MainStudioApp />;
};

const MainStudioApp: React.FC = () => {
  const [mode, setMode] = useState<StudioMode>("develop");
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [glassLevel, setGlassLevel] = useState<number>(0.56);
  const [backdrop, setBackdrop] = useState<CanvasBackdrop>("dark");
  const [lang, setLang] = useState<StudioLang>("vi");
  const [softProofMode, setSoftProofMode] = useState<SoftProofMode>("off");
  const [showGamutWarning, setShowGamutWarning] = useState(false);
  const [hdrEdr, setHdrEdr] = useState(false);
  const [scopeFrame, setScopeFrame] = useState<ScopeFrame | null>(null);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [tetherStatus, setTetherStatus] = useState<TetherStatus>({
    active: false,
    watch_dir: null,
    imported_count: 0,
  });

  // Catalog & active photo
  const [photos, setPhotos] = useState<CatalogPhoto[]>([]);
  const [thumbnails, setThumbnails] = useState<Record<string, string>>({});
  const [collections, setCollections] = useState<CatalogCollection[]>([]);
  const [activeCollectionId, setActiveCollectionId] = useState<string | null>(null);
  const [collectionPhotoIds, setCollectionPhotoIds] = useState<string[] | null>(null);
  const [activePhotoId, setActivePhotoId] = useState<string | null>(null);
  const [activePreviewUrl, setActivePreviewUrl] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);

  // Develop state + undo/redo history + snapshots
  const [params, setParams] = useState<DevelopParams>(defaultDevelopParams);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [historyIndex, setHistoryIndex] = useState<number>(-1);
  const [snapshots, setSnapshots] = useState<PhotoSnapshot[]>([]);
  const [clipboardParams, setClipboardParams] = useState<DevelopParams | null>(null);

  // Presets, 3D LUTs & Plugins
  const [presets, setPresets] = useState<PhotoPreset[]>([]);
  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [activePresetRaw, setActivePresetRaw] = useState<DevelopParams | null>(null);
  const [hoverPreset, setHoverPreset] = useState<PhotoPreset | null>(null);
  const [presetAmount, setPresetAmount] = useState<number>(100);
  const [scanningAdobe, setScanningAdobe] = useState(false);

  const [builtinLuts, setBuiltinLuts] = useState<BuiltinLutInfo[]>([]);
  const [localLuts, setLocalLuts] = useState<LocalLutFile[]>([]);
  const [lutTexture, setLutTexture] = useState<LutTexturePayload | null>(null);
  const lutCacheRef = useRef<Map<string, LutTexturePayload>>(new Map());

  const [plugins, setPlugins] = useState<PluginInfo[]>([]);

  // Viewport tools & docks
  const [compareMode, setCompareMode] = useState<CompareMode>("off");
  const [showClipping, setShowClipping] = useState(false);
  const [cropMode, setCropMode] = useState(false);
  const [wbPickerActive, setWbPickerActive] = useState(false);
  const [healMode, setHealMode] = useState(false);
  const [showMaskOverlay, setShowMaskOverlay] = useState(false);
  const [maskBrushMode, setMaskBrushMode] = useState(false);
  const [objectRemoveMode, setObjectRemoveMode] = useState(false);
  const [objectRemoveBusy, setObjectRemoveBusy] = useState(false);
  const [markupMode, setMarkupMode] = useState(false);
  const [logoMode, setLogoMode] = useState(false);
  const [savedLogos, setSavedLogos] = useState<BrandLogoItem[]>([]);
  const [batchStudioOpen, setBatchStudioOpen] = useState(false);
  const [aiMaskBusy, setAiMaskBusy] = useState(false);
  const [faceAnalysis, setFaceAnalysis] = useState<FaceStudioAnalysis | null>(null);
  const [quickAiOpen, setQuickAiOpen] = useState(false);
  const [quickAiBusy, setQuickAiBusy] = useState(false);
  const [selectedMaskId, setSelectedMaskId] = useState<string | null>(null);
  const [upscale2xPhotos, setUpscale2xPhotos] = useState<Record<string, boolean>>({});
  const [showLeftDock, setShowLeftDock] = useState(true);
  const [showRightDock, setShowRightDock] = useState(true);
  const [showFilmstrip, setShowFilmstrip] = useState(true);
  const [histogram, setHistogram] = useState<LiveHistogram>(EMPTY_HISTOGRAM);

  // AI & MCP Hub (shared with inline Develop Quick AI Bar)
  const [analysis, setAnalysis] = useState<ImageAnalysis | null>(null);
  const [mcpInfo, setMcpInfo] = useState<McpHubInfo | null>(null);
  const [llmCfg, setLlmCfg] = useState<LlmConfig>({
    endpoint_url: "http://127.0.0.1:24180/v1/chat/completions",
    api_key: "",
    model: "auto",
    enabled: false,
    vision_enabled: true,
    two_pass_critique: false,
  });
  const [llmDiscovery, setLlmDiscovery] = useState<LlmDiscoveryResult | null>(null);

  // Modals & Toast
  const [exportOpen, setExportOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const activeId = useRef<string | null>(null);
  const openGeneration = useRef(0);
  const [booted, setBooted] = useState(false);
  const pendingSaves = useRef(new Map<string, number>());
  const cancelSave = useCallback((id: string) => {
    window.clearTimeout(pendingSaves.current.get(id));
    pendingSaves.current.delete(id);
  }, []);
  const historyTimerRef = useRef<number | null>(null);
  const historyIndexRef = useRef<number>(-1);
  const toastTimerRef = useRef<number | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 3200);
  }, []);

  const applyThemeAndGlass = useCallback((t: "dark" | "light", g: number) => {
    document.documentElement.setAttribute("data-theme", t);
    const solid = g <= 0.04;
    // Calibrated Tahoe 26 Liquid Glass alphas: genuine macOS translucency with razor-sharp WCAG text contrast
    const wAlpha = solid ? 1.0 : Number(Math.max(0.46, 0.94 - g * 0.42).toFixed(2));
    const sAlpha = solid ? 1.0 : Number(Math.max(0.58, 0.96 - g * 0.30).toFixed(2));
    const pAlpha = solid ? 1.0 : Number(Math.max(0.66, 0.98 - g * 0.24).toFixed(2));
    const cAlpha = solid ? 1.0 : Number(Math.max(0.62, 0.96 - g * 0.26).toFixed(2));
    document.documentElement.style.setProperty("--window-alpha", String(wAlpha));
    document.documentElement.style.setProperty("--sidebar-alpha", String(sAlpha));
    document.documentElement.style.setProperty("--panel-alpha", String(pAlpha));
    document.documentElement.style.setProperty("--card-alpha", String(cAlpha));
  }, []);

  useEffect(() => {
    applyThemeAndGlass(theme, glassLevel);
  }, [theme, glassLevel, applyThemeAndGlass]);

  const activePhoto = useMemo(
    () => photos.find((p) => p.id === activePhotoId) ?? null,
    [photos, activePhotoId],
  );

  // Effective params rendered on GPU (instant live preview when hovering over any of the 152+ presets!)
  const displayedParams = useMemo(() => {
    if (hoverPreset) {
      const scaled = scaleDevelopParams(hoverPreset.params, presetAmount);
      return {
        ...scaled,
        crop: params.crop,
        heal_spots: params.heal_spots ?? [],
        annotations: params.annotations ?? [],
        logo_overlay: params.logo_overlay ?? defaultLogoOverlayParams(),
      };
    }
    return params;
  }, [hoverPreset, presetAmount, params]);

  // Load 3D LUT texture on demand whenever displayedParams.lut_id changes
  useEffect(() => {
    const id = displayedParams.lut_id;
    if (!id) {
      setLutTexture(null);
      return;
    }
    const cached = lutCacheRef.current.get(id);
    if (cached) {
      setLutTexture(cached);
      return;
    }
    let cancelled = false;
    setLutTexture(null);
    api
      .loadLutTexture(id)
      .then((payload) => {
        if (cancelled) return;
        const cache = lutCacheRef.current;
        if (cache.size >= 6) {
          const oldest = cache.keys().next().value;
          if (oldest) cache.delete(oldest);
        }
        cache.set(id, payload);
        setLutTexture(payload);
      })
      .catch(() => { if (!cancelled) setLutTexture(null); });
    return () => { cancelled = true; };
  }, [displayedParams.lut_id]);

  // Load thumbnails via persistent disk cache (`asset://` zero-base64 pyramid!) with preview fallback
  const loadThumbnails = useCallback(async (list: CatalogPhoto[]) => {
    const queue = [...list];
    const concurrency = Math.min(6, queue.length);
    const workers = Array.from({ length: concurrency }, async () => {
      while (queue.length > 0) {
        const p = queue.shift();
        if (!p) break;
        try {
          const url = await api.getPhotoThumbnailUrl(p.id);
          setThumbnails((prev) => ({ ...prev, [p.id]: url }));
        } catch {
          try {
            const res = await api.getPhotoPreview(p.id, 420);
            setThumbnails((prev) => ({ ...prev, [p.id]: res.data_url }));
          } catch {
            // Ignore unreadable item
          }
        }
      }
    });
    await Promise.all(workers);
  }, []);

  // Open a photo in Develop studio
  const openPhoto = useCallback(async (photo: CatalogPhoto) => {
    if (historyTimerRef.current !== null) {
      window.clearTimeout(historyTimerRef.current);
      historyTimerRef.current = null;
    }
    const generation = ++openGeneration.current;
    const current = () => generation === openGeneration.current;
    activeId.current = photo.id;
    setActivePreviewUrl(null);
    setSnapshots([]);
    setAnalysis(null);
    setHistogram(EMPTY_HISTOGRAM);
    setScopeFrame(null);
    setActivePhotoId(photo.id);
    setSelectedMaskId(null);
    setFaceAnalysis(null);
    setMaskBrushMode(false);
    setObjectRemoveMode(false);
    setMarkupMode(false);
    setLogoMode(false);
    setParams(photo.develop);
    setActivePresetId(null);
    setActivePresetRaw(null);
    setPresetAmount(100);
    setHistory([
      {
        id: `init-${Date.now()}`,
        label: "Mở ảnh",
        params: photo.develop,
        timestamp: new Date().toLocaleTimeString("vi-VN"),
      },
    ]);
    historyIndexRef.current = 0;
    setHistoryIndex(0);
    api.setActivePhoto(photo.id).catch(() => {});

    api.listSnapshots(photo.id).then((items) => { if (current()) setSnapshots(items); }).catch(() => {});
    const url = await loadBestPreviewUrl(photo.id).catch(() => null);
    if (!current()) return;
    setActivePreviewUrl(url);
    if (!url) notify("Không thể đọc ảnh đã chọn.");
    api.analyzeCatalogPhoto(photo.id).then((result) => { if (current()) setAnalysis(result); }).catch(() => {});
  }, [notify]);

  const discoverLlm = useCallback(async (endpoint: string, apiKey: string, autoEnable = false) => {
    try {
      const disc = await api.discoverAiLlmModels(endpoint, apiKey);
      setLlmDiscovery(disc);
      if (disc.reachable && disc.selected_model) {
        setLlmCfg((prev) => ({
          ...prev,
          enabled: autoEnable ? true : prev.enabled,
          model: prev.model === "auto" || !prev.model ? disc.selected_model! : prev.model,
        }));
      }
    } catch {
      setLlmDiscovery(null);
    }
  }, []);

  // Initial Studio Boot: Restore persisted settings + Catalog first (<150ms canvas ready), then hydrate Presets/LUTs/Logos asynchronously
  useEffect(() => {
    let cancelled = false;
    const boot = async () => {
      const [cat, colls, luts, plugs, mcp, savedLlm, savedUpscale, savedAppearance, savedLang, tStatus] = await Promise.all([
        api.listCatalogPhotos().catch(() => [] as CatalogPhoto[]),
        api.listCollections().catch(() => [] as CatalogCollection[]),
        api.listBuiltinLuts().catch(() => [] as BuiltinLutInfo[]),
        api.listPlugins().catch(() => [] as PluginInfo[]),
        api.getMcpHubInfo().catch(() => null),
        api.getAppSetting("llm_config").catch(() => null),
        api.getAppSetting("upscale2x_photos").catch(() => null),
        api.getAppSetting("studio_appearance").catch(() => null),
        api.getAppSetting("studio_lang").catch(() => null),
        api.getTetherStatus().catch(() => ({ active: false, watch_dir: null, imported_count: 0 } as TetherStatus)),
      ]);
      if (cancelled) return;
      if (savedLang === "vi" || savedLang === "en") setLang(savedLang);
      setTetherStatus(tStatus);
      if (savedAppearance) {
        try {
          const parsed = JSON.parse(savedAppearance) as { theme?: "dark" | "light"; glassLevel?: number };
          if (parsed.theme === "dark" || parsed.theme === "light") setTheme(parsed.theme);
          if (typeof parsed.glassLevel === "number") setGlassLevel(parsed.glassLevel);
          if (parsed.theme && typeof parsed.glassLevel === "number") {
            api.syncAppearanceAcrossWindows(parsed.theme, parsed.glassLevel).catch(() => {});
          }
        } catch {
          // ignore malformed setting
        }
      }
      if (savedUpscale) {
        try {
          setUpscale2xPhotos(JSON.parse(savedUpscale) as Record<string, boolean>);
        } catch {
          // ignore
        }
      }
      let initialEndpoint = "http://127.0.0.1:24180/v1/chat/completions";
      let initialApiKey = "";
      let autoEnable = true;
      if (savedLlm) {
        try {
          const parsed = JSON.parse(savedLlm) as LlmConfig;
          setLlmCfg(parsed);
          initialEndpoint = parsed.endpoint_url || initialEndpoint;
          initialApiKey = parsed.api_key || "";
          autoEnable = parsed.enabled;
        } catch {
          // ignore
        }
      }
      setPhotos(cat);
      setCollections(colls);
      setBuiltinLuts(luts);
      setPlugins(plugs);
      setMcpInfo(mcp);
      loadThumbnails(cat);
      setBooted(true);
      if (cat.length > 0 && !activeId.current) {
        openPhoto(cat[0]);
      }
      // Hydrate 544+ presets, local Adobe/ON1 LUTs, Brand Logos & live agy-forge off the main thread without blocking canvas boot
      api
        .listAllPresets()
        .then(setPresets)
        .catch(() => {});
      api
        .listLocalLuts()
        .then(setLocalLuts)
        .catch(() => {});
      api
        .listBrandLogos()
        .then(setSavedLogos)
        .catch(() => {});
      discoverLlm(initialEndpoint, initialApiKey, autoEnable);
    };
    boot();
    return () => { cancelled = true; };
  }, [loadThumbnails, openPhoto, discoverLlm]);

  useEffect(() => {
    if (!booted) return;
    let disposed = false;
    let work = Promise.resolve();
    const drain = () => {
      work = work.then(async () => {
        if (disposed) return;
        const paths = await api.takeOpenDocuments();
        if (!paths.length) return;
        const request = openGeneration.current;
        const added = await api.importPhotos(paths);
        if (!added.length) { notify("Không đọc được ảnh từ Finder."); return; }
        const fresh = await api.listCatalogPhotos();
        if (disposed) return;
        setPhotos(fresh);
        void loadThumbnails(added);
        if (request !== openGeneration.current) return;
        setMode("develop");
        setActiveCollectionId(null);
        setSelectedIds(added.map((p) => p.id));
        void openPhoto(added[0]);
        if (added.length < paths.length) notify(`Đã mở ${added.length}/${paths.length} ảnh.`);
      }).catch((err) => notify(String(err)));
    };
    // Subscribe before draining so the transition from cold launch to live opens is lossless.
    const subscription = listen("open-documents", drain);
    subscription.then(drain).catch((err) => notify(String(err)));
    return () => {
      disposed = true;
      void subscription.then((stop) => stop()).catch(() => {});
    };
  }, [booted, loadThumbnails, notify, openPhoto]);

  const pushHistorySnapshot = useCallback((next: DevelopParams, label: string) => {
    setHistory((prev) => {
      const curIdx = Math.min(historyIndexRef.current, prev.length - 1);
      const sliced = curIdx >= 0 ? prev.slice(0, curIdx + 1) : prev;
      const entry: HistoryEntry = {
        id: `h-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        label,
        params: next,
        timestamp: new Date().toLocaleTimeString("vi-VN"),
      };
      const merged = [...sliced, entry].slice(-60);
      historyIndexRef.current = merged.length - 1;
      setHistoryIndex(merged.length - 1);
      return merged;
    });
  }, []);

  // Debounced SQLite persistence + immediate OR coalesced Undo/Redo history commit (fixes Undo on ALL sliders!)
  const commitParams = useCallback(
    (next: DevelopParams, label?: string) => {
      if (activePhotoId !== activeId.current) return;
      setParams(next);
      if (!activePhotoId) return;

      // Update in-memory catalog record
      setPhotos((prev) =>
        prev.map((p) => (p.id === activePhotoId ? { ...p, develop: next, edited: true } : p)),
      );

      if (historyTimerRef.current !== null) {
        window.clearTimeout(historyTimerRef.current);
        historyTimerRef.current = null;
      }

      if (label) {
        pushHistorySnapshot(next, label);
      } else {
        // Coalesce continuous slider / tone curve / color wheel / mask drags into one clean Undo step
        historyTimerRef.current = window.setTimeout(() => {
          historyTimerRef.current = null;
          pushHistorySnapshot(next, "Tinh chỉnh thông số");
        }, 420);
      }

      const pid = activePhotoId;
      cancelSave(pid);
      pendingSaves.current.set(pid, window.setTimeout(() => {
        pendingSaves.current.delete(pid);
        api.savePhotoDevelop(pid, next).catch((err) => notify(String(err)));
      }, 220));
    },
    [activePhotoId, pushHistorySnapshot, cancelSave, notify],
  );

  const handleUndo = useCallback(() => {
    if (historyTimerRef.current !== null) {
      window.clearTimeout(historyTimerRef.current);
      historyTimerRef.current = null;
    }
    if (historyIndex <= 0) return;
    const idx = historyIndex - 1;
    const target = history[idx];
    if (!target) return;
    historyIndexRef.current = idx;
    setHistoryIndex(idx);
    setParams(target.params);
    if (activePhotoId) {
      setPhotos((prev) =>
        prev.map((p) => (p.id === activePhotoId ? { ...p, develop: target.params } : p)),
      );
      cancelSave(activePhotoId);
      api.savePhotoDevelop(activePhotoId, target.params).catch(() => {});
    }
  }, [history, historyIndex, activePhotoId, cancelSave]);

  const handleRedo = useCallback(() => {
    if (historyIndex >= history.length - 1) return;
    const idx = historyIndex + 1;
    const target = history[idx];
    if (!target) return;
    historyIndexRef.current = idx;
    setHistoryIndex(idx);
    setParams(target.params);
    if (activePhotoId) {
      setPhotos((prev) =>
        prev.map((p) => (p.id === activePhotoId ? { ...p, develop: target.params } : p)),
      );
      cancelSave(activePhotoId);
      api.savePhotoDevelop(activePhotoId, target.params).catch(() => {});
    }
  }, [history, historyIndex, activePhotoId, cancelSave]);

  // Actions
  const handleImportFiles = useCallback(async () => {
    const paths = await api.pickPhotoFiles();
    if (!paths.length) return;
    const added = await api.importPhotos(paths);
    if (added.length > 0) {
      const fresh = await api.listCatalogPhotos();
      setPhotos(fresh);
      loadThumbnails(added);
      openPhoto(added[0]);
      notify(`Đã nhập ${added.length} ảnh vào Studio.`);
    }
  }, [loadThumbnails, openPhoto, notify]);

  const handleImportFolder = useCallback(async () => {
    const dir = await api.pickFolder();
    if (!dir) return;
    const added = await api.importPhotos([dir]);
    if (added.length > 0) {
      const fresh = await api.listCatalogPhotos();
      setPhotos(fresh);
      loadThumbnails(added);
      notify(`Đã nhập ${added.length} ảnh từ thư mục.`);
    } else {
      notify("Không tìm thấy ảnh hợp lệ trong thư mục đã chọn.");
    }
  }, [loadThumbnails, notify]);

  const handleAutoEnhance = useCallback(async () => {
    if (!activePhotoId) return;
    const auto = await api.computePhotoAutoEnhance(activePhotoId);
    commitParams(auto, "AI Auto Enhance");
    notify("Đã áp dụng AI Auto Enhance tối ưu ánh sáng & màu.");
  }, [activePhotoId, commitParams, notify]);

  const handleInstantCrisp = useCallback(async () => {
    if (!activePhotoId) return;
    const res = await api.runPlugin(activePhotoId, "ultra-crisp-hd", params, 100);
    commitParams(res.params, "Nét căng 1 chạm (Ultra Crisp HD)");
    notify(res.summary);
  }, [activePhotoId, params, commitParams, notify]);

  const handleSelectPreset = useCallback(
    (preset: PhotoPreset) => {
      setActivePresetId(preset.id);
      setActivePresetRaw(preset.params);
      setHoverPreset(null);
      const scaled = scaleDevelopParams(preset.params, presetAmount);
      commitParams(
        {
          ...scaled,
          crop: params.crop,
          heal_spots: params.heal_spots ?? [],
          annotations: params.annotations ?? [],
          logo_overlay: params.logo_overlay ?? defaultLogoOverlayParams(),
        },
        `Preset: ${preset.name}`,
      );
      notify(`Đã áp Preset "${preset.name}" (${Math.round(presetAmount)}%).`);
    },
    [presetAmount, params.crop, params.heal_spots, params.annotations, params.logo_overlay, commitParams, notify],
  );

  const handlePresetAmountChange = useCallback(
    (val: number) => {
      setPresetAmount(val);
      if (activePresetRaw) {
        const scaled = scaleDevelopParams(activePresetRaw, val);
        commitParams({
          ...scaled,
          crop: params.crop,
          heal_spots: params.heal_spots ?? [],
          annotations: params.annotations ?? [],
          logo_overlay: params.logo_overlay ?? defaultLogoOverlayParams(),
        });
      }
    },
    [activePresetRaw, params.crop, params.heal_spots, params.annotations, params.logo_overlay, commitParams],
  );

  const handleRunPlugin = useCallback(
    async (pluginId: string, intensity: number) => {
      if (!activePhotoId) return;
      const res = await api.runPlugin(activePhotoId, pluginId, params, intensity);
      commitParams(res.params, `Plugin: ${res.plugin_name}`);
      if (res.upscale_2x_requested) {
        setUpscale2xPhotos((prev) => {
          const updated = { ...prev, [activePhotoId]: true };
          api.setAppSetting("upscale2x_photos", JSON.stringify(updated)).catch(() => {});
          return updated;
        });
      }
      setMode("develop");
      notify(res.summary);
    },
    [activePhotoId, params, commitParams, notify],
  );

  const handleRunColorMatch = useCallback(
    async (strength: number) => {
      if (!activePhotoId) return;
      const picks = await api.pickPhotoFiles();
      if (!picks.length) return;
      notify("Đang chuyển bảng màu CIE-LAB bằng Rust Rayon...");
      const created = await api.runColorMatchExport(activePhotoId, picks[0], strength);
      const fresh = await api.listCatalogPhotos();
      setPhotos(fresh);
      loadThumbnails([created]);
      openPhoto(created);
      setMode("develop");
      notify(`Đã tạo bản Color Match: ${created.filename}`);
    },
    [activePhotoId, loadThumbnails, openPhoto, notify],
  );

  const handleScanLocalAdobe = useCallback(async () => {
    setScanningAdobe(true);
    try {
      const scan = await api.scanAndImportLocalAdobe(true);
      setLocalLuts(scan.luts);
      const refreshed = await api.listAllPresets();
      setPresets(refreshed);
      notify(
        `Đã quét Mac Adobe: nhập ${scan.presets.length} Lightroom Presets & ${scan.luts.length} Photoshop 3D LUTs!`,
      );
    } finally {
      setScanningAdobe(false);
    }
  }, [notify]);

  const handleImportXmp = useCallback(async () => {
    const files = await api.pickPresetFiles();
    if (!files.length) return;
    const added = await api.importPresetFiles(files);
    const refreshed = await api.listAllPresets();
    setPresets(refreshed);
    notify(`Đã nhập ${added.length} Lightroom Preset (.xmp / .lrtemplate).`);
  }, [notify]);

  const handleRunAiPrompt = useCallback(
    async (promptText: string, llmCfg: LlmConfig): Promise<AiEditSuggestion | null> => {
      const res = await api.aiDirectPhoto(activePhotoId, promptText, params, llmCfg);
      commitParams(res.params, `AI: ${promptText.slice(0, 28)}`);
      notify(res.explanation);
      return res;
    },
    [activePhotoId, params, commitParams, notify],
  );

  // Phase 2 Apple Vision ANE & Local AI Studio Handlers
  const handleAiGenerateMask = useCallback(
    async (
      kind: "subject" | "person" | "background" | "face_skin" | "face_eyes" | "face_lips" | "face_teeth",
    ) => {
      if (!activePhotoId) return;
      setAiMaskBusy(true);
      try {
        const res = await api.aiGenerateMask(activePhotoId, kind);
        const nextMasks = [...params.masks, res.mask];
        const nextPortrait =
          res.face_boxes.length > 0
            ? { ...(params.portrait ?? defaultPortraitParams()), face_boxes: res.face_boxes }
            : params.portrait;
        commitParams({ ...params, masks: nextMasks, portrait: nextPortrait }, `AI Mask: ${res.mask.name}`);
        setSelectedMaskId(res.mask.id);
        setShowMaskOverlay(true);
        notify(
          `Đã tạo mặt nạ "${res.mask.name}" (${res.used_vision ? "Apple Vision ANE" : "Optical Fallback"}) · Bấm O để tắt lớp đỏ.`,
        );
      } catch (err) {
        notify(`Lỗi tạo AI Mask: ${String(err)}`);
      } finally {
        setAiMaskBusy(false);
      }
    },
    [activePhotoId, params, commitParams, notify],
  );

  const handleToggleMaskBrushMode = useCallback(() => {
    setCropMode(false);
    setWbPickerActive(false);
    setHealMode(false);
    setObjectRemoveMode(false);
    if (maskBrushMode) {
      setMaskBrushMode(false);
      return;
    }
    const existing = params.masks.find((m) => m.id === selectedMaskId);
    if (!existing || existing.shape.type !== "brush_strokes") {
      const id = `mask-brush-${Date.now().toString(36)}`;
      const brushMask: LocalMask = {
        id,
        name: "Brush Mask",
        enabled: true,
        inverted: false,
        opacity: 100,
        combine_op: "add",
        shape: { type: "brush_strokes", strokes: [] },
        exposure: 0.25,
        contrast: 8,
        highlights: 0,
        shadows: 12,
        temp: 0,
        tint: 0,
        saturation: 0,
        clarity: 12,
        dehaze: 0,
        sharpness: 0,
      };
      commitParams({ ...params, masks: [...params.masks, brushMask] }, "Tạo Brush Mask");
      setSelectedMaskId(id);
    }
    setShowMaskOverlay(true);
    setMaskBrushMode(true);
  }, [maskBrushMode, params, selectedMaskId, commitParams]);

  const handleAiAutoStraighten = useCallback(async () => {
    if (!activePhotoId) return;
    try {
      const sug = await api.aiAutoStraightenAndCrop(activePhotoId);
      commitParams(
        {
          ...params,
          crop: {
            ...params.crop,
            straighten: Number(sug.straighten_deg.toFixed(1)),
            left: Number(sug.crop_left.toFixed(4)),
            top: Number(sug.crop_top.toFixed(4)),
            right: Number(sug.crop_right.toFixed(4)),
            bottom: Number(sug.crop_bottom.toFixed(4)),
          },
        },
        "AI Auto Straighten & Crop",
      );
      notify(
        `Đã tự căn đường chân trời ${sug.straighten_deg >= 0 ? "+" : ""}${sug.straighten_deg.toFixed(1)}° & bố cục 1/3.`,
      );
    } catch (err) {
      notify(`Lỗi AI Auto Straighten: ${String(err)}`);
    }
  }, [activePhotoId, params, commitParams, notify]);

  const handleAiDetectPortrait = useCallback(async () => {
    if (!activePhotoId) return;
    try {
      const res = await api.aiAnalyzePortraitFaces(activePhotoId);
      if (activeId.current !== activePhotoId) return;
      setFaceAnalysis(res);
      const cur = params.portrait ?? defaultPortraitParams();
      commitParams(
        { ...params, portrait: { ...cur, face_boxes: res.face_boxes } },
        "AI Portrait Face Detect (ANE)",
      );
      notify(
        res.faces.length > 0
          ? `ANE phát hiện ${res.faces.length} khuôn mặt · Độ nét mắt ${Math.round(res.eye_sharpness_score)}/100${res.blink_detected ? " · Cảnh báo nhắm mắt" : ""}.`
          : "Không phát hiện khuôn mặt rõ ràng trong ảnh (vẫn có thể chỉnh mịn da toàn ảnh).",
      );
    } catch (err) {
      notify(`Lỗi nhận diện khuôn mặt ANE: ${String(err)}`);
    }
  }, [activePhotoId, params, commitParams, notify]);

  const handleAiSyncPortraitBatch = useCallback(async () => {
    if (!activePhotoId) return;
    const targets =
      selectedIds.length > 0
        ? selectedIds.filter((id) => id !== activePhotoId)
        : photos.filter((p) => p.id !== activePhotoId).map((p) => p.id);
    if (targets.length === 0) {
      notify("Cần ít nhất 2 ảnh trong Catalog để chạy Batch Portrait Sync.");
      return;
    }
    try {
      const cur = params.portrait ?? defaultPortraitParams();
      const count = await api.aiSyncPortraitBatch(cur, targets);
      const fresh = await api.listCatalogPhotos();
      setPhotos(fresh);
      notify(`Đã đồng bộ công thức AI Portrait Studio lên ${count} ảnh (tự định vị mặt bằng ANE).`);
    } catch (err) {
      notify(`Lỗi Batch Portrait Sync: ${String(err)}`);
    }
  }, [activePhotoId, selectedIds, photos, params.portrait, notify]);

  const handleAiLensBlurAutoDepth = useCallback(async () => {
    if (!activePhotoId) return;
    try {
      const res = await api.aiGenerateMask(activePhotoId, "subject");
      if (res.mask.shape.type === "raster_mask") {
        const cur = params.lens_blur ?? defaultOpticalLensBlur();
        commitParams(
          {
            ...params,
            lens_blur: {
              ...cur,
              enabled: true,
              blur_amount: Math.max(38, cur.blur_amount),
              depth_mask_rle_b64: res.mask.shape.alpha_rle_b64,
              depth_mask_w: res.mask.shape.width,
              depth_mask_h: res.mask.shape.height,
            },
          },
          "AI Optical Lens Blur (ANE Depth)",
        );
        notify("Đã tách bản đồ độ sâu chủ thể (Apple Vision ANE) cho Optical Bokeh.");
      }
    } catch (err) {
      notify(`Lỗi tách Subject Depth: ${String(err)}`);
    }
  }, [activePhotoId, params, commitParams, notify]);

  const handleCommitObjectRemoval = useCallback(
    async (strokes: BrushStroke[]) => {
      if (!activePhotoId || strokes.length === 0) return;
      setObjectRemoveBusy(true);
      notify("Đang tái tạo nền độ phân giải gốc bằng 3-Level Pyramid PatchMatch + Harmonic Blend...");
      try {
        const updated = await api.aiRemoveObjectBrush(activePhotoId, strokes, true);
        const fresh = await api.listCatalogPhotos();
        setPhotos(fresh);
        const url = await loadBestPreviewUrl(updated.id);
        if (activeId.current === updated.id) setActivePreviewUrl(url);
        loadThumbnails([updated]);
        notify(`Đã xoá vật thể liền mạch tại chỗ (${updated.filename}) — có thể tô tiếp hoặc bấm Ảnh gốc để khôi phục.`);
      } catch (err) {
        notify(`Lỗi AI Object Removal: ${String(err)}`);
      } finally {
        setObjectRemoveBusy(false);
      }
    },
    [activePhotoId, loadThumbnails, notify],
  );

  const handleRestoreOriginalSource = useCallback(async () => {
    if (!activePhotoId) return;
    setObjectRemoveBusy(true);
    try {
      const restored = await api.restorePhotoOriginalSource(activePhotoId);
      const fresh = await api.listCatalogPhotos();
      setPhotos(fresh);
      const url = await loadBestPreviewUrl(restored.id);
      if (activeId.current === restored.id) setActivePreviewUrl(url);
      loadThumbnails([restored]);
      notify(`Đã khôi phục file ảnh gốc ban đầu (${restored.filename}).`);
    } catch (err) {
      notify(`${String(err)}`);
    } finally {
      setObjectRemoveBusy(false);
    }
  }, [activePhotoId, loadThumbnails, notify]);

  const handleImportBrandLogo = useCallback(async () => {
    const file = await api.pickLogoFile();
    if (!file) return;
    try {
      const added = await api.importBrandLogo(file);
      const list = await api.listBrandLogos();
      setSavedLogos(list);
      const curLogo = params.logo_overlay ?? defaultLogoOverlayParams();
      commitParams(
        {
          ...params,
          logo_overlay: { ...curLogo, enabled: true, logo_path: added.path },
        },
        `Nạp Logo: ${added.name}`,
      );
      notify(`Đã nạp & lưu Brand Logo "${added.name}" (${added.width}×${added.height}).`);
    } catch (err) {
      notify(`Lỗi nạp Logo: ${String(err)}`);
    }
  }, [params, commitParams, notify]);

  const handleDeleteBrandLogo = useCallback(
    async (logoId: string) => {
      try {
        await api.deleteBrandLogo(logoId);
        const list = await api.listBrandLogos();
        setSavedLogos(list);
        notify("Đã xoá Logo khỏi thư viện.");
      } catch (err) {
        notify(`Lỗi xoá Logo: ${String(err)}`);
      }
    },
    [notify],
  );

  const handleOpenSampleInDevelop = useCallback(
    async (filePath: string) => {
      const existing = photos.find((p) => p.path === filePath);
      if (existing) {
        await openPhoto(existing);
        setMode("develop");
        notify(`Đang mở ảnh mẫu "${existing.filename}" — chỉnh xong bấm Batch (⌘⇧B) để áp cho cả thư mục!`);
        return;
      }
      const added = await api.importPhotos([filePath]);
      if (added.length > 0) {
        const fresh = await api.listCatalogPhotos();
        setPhotos(fresh);
        loadThumbnails(added);
        await openPhoto(added[0]);
        setMode("develop");
        notify(`Đã mở ảnh mẫu "${added[0].filename}" trong Develop — chỉnh màu xong bấm Batch (⌘⇧B) để chạy toàn thư mục!`);
      }
    },
    [photos, openPhoto, loadThumbnails, notify],
  );

  // Keep mutable handlers in a ref so Tauri IPC event listeners mount ONCE and never thrash on slider drags!
  const eventHandlersRef = useRef({
    activePhotoId,
    photos,
    handleImportFiles,
    handleAutoEnhance,
    handleUndo,
    handleRedo,
    pushHistorySnapshot,
    loadThumbnails,
    openPhoto,
    notify,
  });
  eventHandlersRef.current = {
    activePhotoId,
    photos,
    handleImportFiles,
    handleAutoEnhance,
    handleUndo,
    handleRedo,
    pushHistorySnapshot,
    loadThumbnails,
    openPhoto,
    notify,
  };

  // Mount Tauri Event Listeners ONCE: Live MCP Bridge + Tray Popover + Appearance Sync + Native Drag&Drop
  useEffect(() => {
    const unsubs: Array<Promise<() => void>> = [];

    unsubs.push(
      listen<{ theme: "dark" | "light"; glassLevel: number }>("studio-appearance-changed", (ev) => {
        setTheme(ev.payload.theme);
        setGlassLevel(ev.payload.glassLevel);
      }),
    );

    unsubs.push(
      listen<{ presetsImported: number; luts: LocalLutFile[] }>("local-assets-ready", (ev) => {
        if (ev.payload.luts?.length) {
          setLocalLuts(ev.payload.luts);
        }
        api
          .listAllPresets()
          .then((fresh) => {
            setPresets(fresh);
            if (ev.payload.presetsImported > 0) {
              eventHandlersRef.current.notify(
                `Đã tự động đồng bộ ${ev.payload.presetsImported} Adobe Lightroom Presets & ${ev.payload.luts?.length ?? 0} LUTs trên Mac!`,
              );
            }
          })
          .catch(() => {});
      }),
    );

    unsubs.push(
      listen<{ photo: CatalogPhoto; watch_dir: string; imported_count: number }>(
        "tether-photo-imported",
        async (ev) => {
          const { photo, watch_dir, imported_count } = ev.payload;
          setTetherStatus({ active: true, watch_dir, imported_count });
          const fresh = await api.listCatalogPhotos().catch(() => []);
          if (fresh.length > 0) setPhotos(fresh);
          eventHandlersRef.current.loadThumbnails([photo]);
          eventHandlersRef.current.openPhoto(photo);
          eventHandlersRef.current.notify(`Tethered shot #${imported_count}: ${photo.filename}`);
        },
      ),
    );

    unsubs.push(
      listen<{ action: string }>("popover-quick-action", (ev) => {
        if (ev.payload.action === "import") eventHandlersRef.current.handleImportFiles();
        else if (ev.payload.action === "auto-enhance") eventHandlersRef.current.handleAutoEnhance();
        else if (ev.payload.action === "plugins") setMode("plugins");
      }),
    );

    unsubs.push(
      listen<{
        photo_id: string;
        params: DevelopParams;
        label: string;
        summary: string;
        upscale_2x_requested?: boolean;
      }>("mcp-studio-state-updated", (ev) => {
        const { photo_id, params: nextParams, label, summary, upscale_2x_requested } = ev.payload;
        setPhotos((prev) =>
          prev.map((p) => (p.id === photo_id ? { ...p, develop: nextParams, edited: true } : p)),
        );
        if (upscale_2x_requested) {
          setUpscale2xPhotos((prev) => {
            const updated = { ...prev, [photo_id]: true };
            api.setAppSetting("upscale2x_photos", JSON.stringify(updated)).catch(() => {});
            return updated;
          });
        }
        cancelSave(photo_id);
        if (activeId.current === photo_id) {
          setParams(nextParams);
          eventHandlersRef.current.pushHistorySnapshot(nextParams, label || "MCP Live Edit");
        } else {
          const match = eventHandlersRef.current.photos.find((p) => p.id === photo_id);
          if (match) {
            eventHandlersRef.current.openPhoto({ ...match, develop: nextParams, edited: true });
          }
        }
        eventHandlersRef.current.notify(summary || `MCP: ${label}`);
        api.getMcpHubInfo().then(setMcpInfo).catch(() => {});
      }),
    );

    unsubs.push(
      listen<{
        action: string;
        mode?: string;
        photo_id?: string;
        photo?: CatalogPhoto;
        payload?: {
          catalog_changed?: boolean;
          presets_changed?: boolean;
          logos_changed?: boolean;
          collections_changed?: boolean;
          open_photo_id?: string | null;
          photo_id?: string;
        };
      }>("mcp-studio-ui-action", async (ev) => {
        const { action, mode: nextMode, photo_id, photo, payload } = ev.payload;
        if (action === "set_mode" && nextMode) {
          if (nextMode === "batch_studio") {
            setBatchStudioOpen(true);
          } else if (nextMode === "export") {
            setExportOpen(true);
          } else if (
            nextMode === "library" ||
            nextMode === "develop" ||
            nextMode === "plugins" ||
            nextMode === "ai-mcp"
          ) {
            setBatchStudioOpen(false);
            setExportOpen(false);
            setMode(nextMode);
          }
        } else if (action === "undo") {
          eventHandlersRef.current.handleUndo();
        } else if (action === "redo") {
          eventHandlersRef.current.handleRedo();
        } else if (action === "open_photo" && photo_id) {
          let match = eventHandlersRef.current.photos.find((p) => p.id === photo_id);
          if (!match) {
            const fresh = await api.listCatalogPhotos().catch(() => []);
            if (fresh.length > 0) {
              setPhotos(fresh);
              match = fresh.find((p) => p.id === photo_id);
            }
          }
          if (match) {
            await eventHandlersRef.current.openPhoto(match);
            setMode("develop");
          }
        } else if (action === "photo_reloaded" && photo) {
          const fresh = await api.listCatalogPhotos().catch(() => []);
          if (fresh.length > 0) setPhotos(fresh);
          eventHandlersRef.current.loadThumbnails([photo]);
          if (eventHandlersRef.current.activePhotoId === photo.id) {
            const url = await loadBestPreviewUrl(photo.id).catch(() => null);
            if (activeId.current !== photo.id) return;
            if (url) setActivePreviewUrl(url);
            setParams(photo.develop);
          }
        } else if (action === "catalog_sync") {
          if (payload?.catalog_changed || payload?.photo_id || payload?.open_photo_id) {
            const fresh = await api.listCatalogPhotos().catch(() => []);
            setPhotos(fresh);
            eventHandlersRef.current.loadThumbnails(fresh);
            const targetId = payload?.open_photo_id ?? payload?.photo_id;
            if (targetId) {
              const target = fresh.find((p) => p.id === targetId);
              if (target && payload?.open_photo_id) {
                await eventHandlersRef.current.openPhoto(target);
              } else if (target && eventHandlersRef.current.activePhotoId === target.id) {
                setParams(target.develop);
              }
            }
          }
          if (payload?.presets_changed) {
            api.listAllPresets().then(setPresets).catch(() => {});
          }
          if (payload?.logos_changed) {
            api.listBrandLogos().then(setSavedLogos).catch(() => {});
          }
          if (payload?.collections_changed) {
            api.listCollections().then(setCollections).catch(() => {});
          }
        }
        api.getMcpHubInfo().then(setMcpInfo).catch(() => {});
      }),
    );

    const unlistenDrop = getCurrentWebview()
      .onDragDropEvent(async (event) => {
        if (event.payload.type === "drop" && event.payload.paths.length > 0) {
          const added = await api.importPhotos(event.payload.paths);
          if (added.length > 0) {
            const fresh = await api.listCatalogPhotos();
            setPhotos(fresh);
            eventHandlersRef.current.loadThumbnails(added);
            eventHandlersRef.current.openPhoto(added[0]);
            eventHandlersRef.current.notify(`Đã kéo thả ${added.length} ảnh vào T-Photo.`);
          }
        }
      })
      .catch(() => () => {});
    unsubs.push(unlistenDrop);

    return () => {
      unsubs.forEach((p) => p.then((u) => u()));
    };
  }, []);

  // Lightroom-Compatible Global Keyboard Shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;

      const meta = e.metaKey || e.ctrlKey;
      if (meta && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) handleRedo();
        else handleUndo();
      } else if (meta && e.key === "1") {
        e.preventDefault();
        setMode("library");
      } else if (meta && e.key === "2") {
        e.preventDefault();
        setMode("develop");
      } else if (meta && e.key === "3") {
        e.preventDefault();
        setMode("plugins");
      } else if (meta && e.key === "4") {
        e.preventDefault();
        setMode("ai-mcp");
      } else if (meta && e.key.toLowerCase() === "o") {
        e.preventDefault();
        handleImportFiles();
      } else if (meta && e.key.toLowerCase() === "e") {
        e.preventDefault();
        setExportOpen(true);
      } else if (meta && e.shiftKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setBatchStudioOpen(true);
      } else if (meta && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setCommandPaletteOpen((v) => !v);
      } else if (meta && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setMode("develop");
        setQuickAiOpen((v) => !v);
      } else if (meta && e.shiftKey && e.key.toLowerCase() === "a") {
        e.preventDefault();
        handleAutoEnhance();
      } else if (meta && e.shiftKey && e.key.toLowerCase() === "c") {
        e.preventDefault();
        setClipboardParams(params);
        notify("Đã copy thông số Develop.");
      } else if (meta && e.shiftKey && e.key.toLowerCase() === "v" && clipboardParams) {
        e.preventDefault();
        commitParams(
          { ...clipboardParams, crop: params.crop, heal_spots: params.heal_spots ?? [] },
          "Paste Develop Settings",
        );
        notify("Đã dán thông số Develop.");
      } else if (e.key === "\\") {
        setCompareMode((m) => (m === "before" ? "off" : "before"));
      } else if (e.key.toLowerCase() === "y") {
        setCompareMode((m) => (m === "split-v" ? "off" : "split-v"));
      } else if (e.key.toLowerCase() === "j") {
        setShowClipping((c) => !c);
      } else if (e.key.toLowerCase() === "r") {
        setHealMode(false);
        setMaskBrushMode(false);
        setObjectRemoveMode(false);
        setMarkupMode(false);
        setLogoMode(false);
        setCropMode((c) => !c);
      } else if (e.key.toLowerCase() === "h") {
        setCropMode(false);
        setWbPickerActive(false);
        setMaskBrushMode(false);
        setObjectRemoveMode(false);
        setMarkupMode(false);
        setLogoMode(false);
        setHealMode((h) => !h);
      } else if (e.key.toLowerCase() === "a") {
        setCropMode(false);
        setWbPickerActive(false);
        setHealMode(false);
        setMaskBrushMode(false);
        setObjectRemoveMode(false);
        setLogoMode(false);
        setMode("develop");
        setMarkupMode((v) => !v);
      } else if (e.key.toLowerCase() === "l") {
        setCropMode(false);
        setWbPickerActive(false);
        setHealMode(false);
        setMaskBrushMode(false);
        setObjectRemoveMode(false);
        setMarkupMode(false);
        setMode("develop");
        setLogoMode((v) => !v);
      } else if (e.key.toLowerCase() === "o") {
        setShowMaskOverlay((v) => !v);
      } else if (e.key.toLowerCase() === "b") {
        handleToggleMaskBrushMode();
      } else if (e.key === "Enter" && cropMode) {
        setCropMode(false);
      } else if (e.key.toLowerCase() === "w") {
        setHealMode(false);
        setMaskBrushMode(false);
        setObjectRemoveMode(false);
        setMarkupMode(false);
        setLogoMode(false);
        setWbPickerActive((w) => !w);
      } else if (e.key === "Escape") {
        setWbPickerActive(false);
        setCropMode(false);
        setHealMode(false);
        setMaskBrushMode(false);
        setObjectRemoveMode(false);
        setMarkupMode(false);
        setLogoMode(false);
        setQuickAiOpen(false);
        setShortcutsOpen(false);
        setCommandPaletteOpen(false);
        setExportOpen(false);
        setBatchStudioOpen(false);
      } else if (e.key === "F6") {
        setShowFilmstrip((v) => !v);
      } else if (e.key === "F7") {
        setShowLeftDock((v) => !v);
      } else if (e.key === "F8") {
        setShowRightDock((v) => !v);
      } else if (e.key === "?") {
        setShortcutsOpen((s) => !s);
      } else if (e.key === "ArrowRight" && activePhotoId && photos.length > 1) {
        const i = photos.findIndex((p) => p.id === activePhotoId);
        if (i >= 0) openPhoto(photos[(i + 1) % photos.length]);
      } else if (e.key === "ArrowLeft" && activePhotoId && photos.length > 1) {
        const i = photos.findIndex((p) => p.id === activePhotoId);
        if (i >= 0) openPhoto(photos[(i - 1 + photos.length) % photos.length]);
      } else if (/^[0-5]$/.test(e.key) && activePhotoId) {
        const star = Number(e.key);
        api.updatePhotoMetadata(activePhotoId, star).catch(() => {});
        setPhotos((prev) => prev.map((p) => (p.id === activePhotoId ? { ...p, rating: star } : p)));
      } else if (
        (e.key.toLowerCase() === "p" || e.key.toLowerCase() === "x" || e.key.toLowerCase() === "u") &&
        activePhotoId
      ) {
        const k = e.key.toLowerCase();
        const flag = k === "p" ? "pick" : k === "x" ? "reject" : "none";
        api.updatePhotoMetadata(activePhotoId, undefined, flag).catch(() => {});
        setPhotos((prev) => prev.map((p) => (p.id === activePhotoId ? { ...p, flag } : p)));
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    handleUndo,
    handleRedo,
    handleImportFiles,
    handleAutoEnhance,
    params,
    clipboardParams,
    commitParams,
    activePhotoId,
    photos,
    openPhoto,
    notify,
    cropMode,
    handleToggleMaskBrushMode,
  ]);

  // Live WebMIDI Hardware Controller binding into active Develop sliders & actions
  const midiLatestRef = useRef({ params, commitParams, handleUndo, handleRedo, activePhotoId });
  midiLatestRef.current = { params, commitParams, handleUndo, handleRedo, activePhotoId };
  useEffect(() => {
    const offParam = studioMidi.subscribeParamChange((paramKey, val) => {
      const { params: cur, commitParams: commit } = midiLatestRef.current;
      commit({ ...cur, [paramKey]: val });
    });
    const offAction = studioMidi.subscribeAction((act) => {
      const cur = midiLatestRef.current;
      if (act === "undo") cur.handleUndo();
      else if (act === "redo") cur.handleRedo();
      else if ((act === "pick" || act === "reject") && cur.activePhotoId) {
        api.updatePhotoMetadata(cur.activePhotoId, undefined, act).catch(() => {});
        setPhotos((prev) => prev.map((p) => (p.id === cur.activePhotoId ? { ...p, flag: act } : p)));
      }
    });
    return () => {
      offParam();
      offAction();
    };
  }, []);

  // Phase 4 Computational Photography (HDR / Panorama / Focus Stack), Tethered Shooting & .tplugin SDK
  const handleToggleTether = useCallback(async () => {
    try {
      if (tetherStatus.active) {
        const st = await api.stopTetherWatch();
        setTetherStatus(st);
        notify("Đã dừng Tethered Shooting.");
        return;
      }
      const dir = await api.pickFolder();
      if (!dir) return;
      const st = await api.startTetherWatch(dir);
      setTetherStatus(st);
      notify(`Đang theo dõi Tethered Shooting tại: ${dir}`);
    } catch (err) {
      notify(`Lỗi Tether: ${String(err)}`);
    }
  }, [tetherStatus.active, notify]);

  const handleComputationalMerge = useCallback(
    async (kind: "hdr" | "pano" | "focus") => {
      if (selectedIds.length < 2) {
        notify("Cần chọn ít nhất 2 ảnh trong Thư viện để ghép.");
        return;
      }
      const label = kind === "hdr" ? "HDR Exposure Fusion" : kind === "pano" ? "Panorama" : "Focus Stack";
      notify(`Đang chạy ${label} (${selectedIds.length} ảnh · Rust Rayon)…`);
      try {
        const created =
          kind === "hdr"
            ? await api.mergeHdrPhotos(selectedIds)
            : kind === "pano"
              ? await api.stitchPanoramaPhotos(selectedIds)
              : await api.mergeFocusStackPhotos(selectedIds);
        const fresh = await api.listCatalogPhotos();
        setPhotos(fresh);
        loadThumbnails([created]);
        openPhoto(created);
        setMode("develop");
        notify(`Hoàn tất ${label}: ${created.filename} (${created.width}×${created.height})`);
      } catch (err) {
        notify(`Lỗi ${label}: ${String(err)}`);
      }
    },
    [selectedIds, loadThumbnails, openPhoto, notify],
  );

  const handleImportTplugin = useCallback(async () => {
    const file = await api.pickTpluginFile();
    if (!file) return;
    try {
      const bundle = await api.importTpluginFile(file);
      const fresh = await api.listPlugins();
      setPlugins(fresh);
      notify(`Đã cài .tplugin SDK "${bundle.name}" (v${bundle.version}, ${bundle.effect_layers.length} effect layers).`);
    } catch (err) {
      notify(`Lỗi nhập .tplugin: ${String(err)}`);
    }
  }, [notify]);

  const handleExportTplugin = useCallback(async () => {
    const outPath = await api.pickSavePath("T-Photo_Look.tplugin", "tplugin");
    if (!outPath) return;
    try {
      const stem = outPath.split("/").pop()?.replace(/\.tplugin$/i, "") || "T-Photo Look";
      await api.exportTpluginBundle(
        {
          sdk_version: "1.0",
          id: `tplugin-${Date.now().toString(36)}`,
          name: stem,
          author: "T-Photo Studio",
          version: "1.0.0",
          category: "T-Plugin SDK",
          badge: "SDK",
          description: `Portable .tplugin bundle (${params.effect_stack?.length ?? 0} effect layers, Film Lab ${params.film_lab?.enabled ? "ON" : "OFF"}).`,
          params,
          effect_layers: params.effect_stack ?? [],
          sliders: [{ key: "intensity", label: "Intensity", min: 0, max: 150, default_value: 100 }],
          optional_glsl_snippet: null,
        },
        outPath,
      );
      notify(`Đã xuất gói .tplugin SDK: ${outPath}`);
    } catch (err) {
      notify(`Lỗi xuất .tplugin: ${String(err)}`);
    }
  }, [params, notify]);

  const handleStraightenDelta = useCallback(
    (deltaDeg: number) => {
      const nextAngle = Math.max(-45, Math.min(45, Number((params.crop.straighten + deltaDeg).toFixed(2))));
      commitParams({ ...params, crop: { ...params.crop, straighten: nextAngle } });
    },
    [params, commitParams],
  );

  const paletteCommands = useMemo<PaletteCommand[]>(() => {
    const base: PaletteCommand[] = [
      { id: "mode-lib", title: "Chuyển sang Thư viện (Library)", category: "Studio", shortcut: "⌘1", run: () => setMode("library") },
      { id: "mode-dev", title: "Chuyển sang Chỉnh sửa (Develop)", category: "Studio", shortcut: "⌘2", run: () => setMode("develop") },
      { id: "mode-plug", title: "Mở Kho Plugin 1 chạm", category: "Studio", shortcut: "⌘3", run: () => setMode("plugins") },
      { id: "mode-ai", title: "Mở AI Director & MCP 2.0 Hub", category: "Studio", shortcut: "⌘4", run: () => setMode("ai-mcp") },
      { id: "ai-auto", title: "AI Auto Enhance (Tối ưu sáng & màu)", category: "AI", shortcut: "⌘⇧A", run: handleAutoEnhance },
      { id: "ai-crisp", title: "Nét căng 1 chạm (Ultra Crisp HD)", category: "AI", run: handleInstantCrisp },
      { id: "ai-horizon", title: "AI Auto Straighten & Smart Crop (ANE)", category: "AI", run: handleAiAutoStraighten },
      { id: "ai-quick", title: "Bật thanh AI Director trực tiếp", category: "AI", shortcut: "⌘K", run: () => { setMode("develop"); setQuickAiOpen(true); } },
      { id: "proof-cmyk", title: "Soft Proofing: CMYK Print + Cảnh báo Gamut", category: "Color", keywords: "icc print gamut", run: () => { setMode("develop"); setSoftProofMode("cmyk_print"); setShowGamutWarning(true); notify("Đã bật CMYK Soft Proofing + Out-of-Gamut Warning."); } },
      { id: "proof-off", title: "Tắt ICC Soft Proofing", category: "Color", run: () => { setSoftProofMode("off"); setShowGamutWarning(false); } },
      { id: "toggle-edr", title: `Wide Display P3 & HDR EDR (${hdrEdr ? "Đang bật" : "Đang tắt"})`, category: "Color", run: () => setHdrEdr((v) => !v) },
      { id: "toggle-clip", title: "Cảnh báo cháy sáng / bệt tối (Clipping Zebra)", category: "Viewport", shortcut: "J", run: () => setShowClipping((v) => !v) },
      { id: "toggle-mask-ov", title: "Lớp phủ đỏ Ruby Mask Overlay", category: "Masking", shortcut: "O", run: () => setShowMaskOverlay((v) => !v) },
      { id: "merge-hdr", title: "Ghép ảnh HDR Exposure Fusion (từ ảnh đang chọn)", category: "Merge", run: () => handleComputationalMerge("hdr") },
      { id: "merge-pano", title: "Ghép ảnh toàn cảnh Panorama", category: "Merge", run: () => handleComputationalMerge("pano") },
      { id: "merge-focus", title: "Ghép Focus Stack siêu nét Macro", category: "Merge", run: () => handleComputationalMerge("focus") },
      { id: "tether", title: tetherStatus.active ? "Dừng Tethered Shooting" : "Bắt đầu Tethered Shooting (Theo dõi máy ảnh)", category: "Studio", run: handleToggleTether },
      { id: "tplugin-in", title: "Nhập gói mở rộng .tplugin SDK", category: "SDK", run: handleImportTplugin },
      { id: "tplugin-out", title: "Xuất Grade + Film Lab + Effect Stack ra .tplugin", category: "SDK", run: handleExportTplugin },
      { id: "import", title: "Nhập ảnh / Camera RAW vào Studio", category: "File", shortcut: "⌘O", run: handleImportFiles },
      { id: "batch-folder", title: "Lightroom Batch Folder Studio (Auto Crop + Preset + Logo + Đổi tên)", category: "Batch", shortcut: "⌘⇧B", keywords: "folder batch rename auto crop logo preset", run: () => setBatchStudioOpen(true) },
      { id: "markup-studio", title: "Chú thích ảnh: Mũi tên, Số 1-2-3, Che mờ Blur, Mosaic, Ô khung, Chữ", category: "Markup", shortcut: "A", keywords: "arrow blur mosaic badge text rect", run: () => { setMode("develop"); setMarkupMode(true); setLogoMode(false); setCropMode(false); setHealMode(false); setObjectRemoveMode(false); } },
      { id: "brand-logo", title: "Gắn Logo Thương hiệu PNG / Watermark Tile", category: "Brand", shortcut: "L", keywords: "logo png watermark brand", run: () => { setMode("develop"); setLogoMode(true); setMarkupMode(false); setCropMode(false); setHealMode(false); setObjectRemoveMode(false); } },
      { id: "restore-orig", title: "Khôi phục ảnh gốc ban đầu trước khi AI Xoá vật thể", category: "Retouch", run: () => void handleRestoreOriginalSource() },
      { id: "export", title: "Xuất ảnh (16-bit PNG/TIFF, HEIC, AVIF, HDR JPEG)", category: "File", shortcut: "⌘E", run: () => setExportOpen(true) },
      { id: "toggle-lang", title: `Chuyển ngôn ngữ giao diện (${lang === "vi" ? "Tiếng Việt → English" : "English → Tiếng Việt"})`, category: "UI", run: () => { const nxt: StudioLang = lang === "vi" ? "en" : "vi"; setLang(nxt); api.setAppSetting("studio_lang", nxt).catch(() => {}); } },
      { id: "toggle-theme", title: `Chuyển giao diện (${theme === "dark" ? "Tối → Sáng" : "Sáng → Tối"})`, category: "UI", run: () => { const nxt = theme === "dark" ? "light" : "dark"; setTheme(nxt); api.setAppSetting("studio_appearance", JSON.stringify({ theme: nxt, glassLevel })).catch(() => {}); api.syncAppearanceAcrossWindows(nxt, glassLevel).catch(() => {}); } },
    ];
    const presetCmds: PaletteCommand[] = presets.slice(0, 24).map((p) => ({
      id: `preset-${p.id}`,
      title: `Áp Preset: ${p.name}`,
      category: p.category,
      keywords: p.tags.join(" "),
      run: () => {
        setMode("develop");
        handleSelectPreset(p);
      },
    }));
    return [...base, ...presetCmds];
  }, [
    handleAutoEnhance,
    handleInstantCrisp,
    handleAiAutoStraighten,
    hdrEdr,
    handleComputationalMerge,
    tetherStatus.active,
    handleToggleTether,
    handleImportTplugin,
    handleExportTplugin,
    handleImportFiles,
    handleRestoreOriginalSource,
    lang,
    theme,
    glassLevel,
    presets,
    handleSelectPreset,
    notify,
  ]);

  const handleExportSingle = async (opts: ExportOptions) => {
    if (!activePhoto) return;
    const stem = activePhoto.filename.replace(/\.[^.]+$/, "");
    const extMap: Record<ExportOptions["format"], string> = {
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
    const ext = extMap[opts.format] ?? "jpg";
    const outPath = await api.pickSavePath(`${stem}_tphoto.${ext}`, ext);
    if (!outPath) return;
    notify("Đang render 32-bit float & xuất ảnh ICC / EXIF bằng Rust Rayon...");
    await api.exportSinglePhoto(activePhoto.id, params, outPath, opts);
    notify(`Đã xuất ảnh thành công: ${outPath}`);
  };

  const handleExportBatch = async (opts: ExportOptions, suffix: string) => {
    const outDir = await api.pickFolder();
    if (!outDir) return;
    const ids = selectedIds.length > 0 ? selectedIds : activePhotoId ? [activePhotoId] : [];
    notify(`Đang xuất song song ${ids.length} ảnh (32-bit float Rust Rayon)...`);
    const res = await api.batchExportPhotos({
      photo_ids: ids,
      output_dir: outDir,
      format: opts.format,
      quality: opts.quality,
      max_edge: opts.max_edge,
      upscale_2x: opts.upscale_2x,
      suffix,
      color_space: opts.color_space,
      strip_metadata: opts.strip_metadata,
      watermark_text: opts.watermark_text ?? null,
    });
    if (res.failed) {
      throw new Error(`Đã xuất ${res.succeeded}/${ids.length} ảnh. ${res.errors[0] ?? "Không thể ghi tệp."}`);
    }
    notify(`Đã xuất ${res.succeeded} ảnh.`);
  };

  return (
    <div className="w-full h-full flex flex-col studio-shell overflow-hidden">
      <TopBar
        mode={mode}
        onModeChange={setMode}
        theme={theme}
        onToggleTheme={() => {
          const next = theme === "dark" ? "light" : "dark";
          setTheme(next);
          api.setAppSetting("studio_appearance", JSON.stringify({ theme: next, glassLevel })).catch(() => {});
          api.syncAppearanceAcrossWindows(next, glassLevel).catch(() => {});
        }}
        glassLevel={glassLevel}
        onGlassChange={(g) => {
          setGlassLevel(g);
          api.setAppSetting("studio_appearance", JSON.stringify({ theme, glassLevel: g })).catch(() => {});
          api.syncAppearanceAcrossWindows(theme, g).catch(() => {});
        }}
        canUndo={historyIndex > 0}
        canRedo={historyIndex < history.length - 1}
        onUndo={handleUndo}
        onRedo={handleRedo}
        onImport={handleImportFiles}
        onOpenBatchStudio={() => setBatchStudioOpen(true)}
        onExport={() => setExportOpen(true)}
        onShowShortcuts={() => setShortcutsOpen(true)}
        onOpenPalette={() => setCommandPaletteOpen(true)}
        lang={lang}
        onToggleLang={() => {
          const next: StudioLang = lang === "vi" ? "en" : "vi";
          setLang(next);
          api.setAppSetting("studio_lang", next).catch(() => {});
        }}
        showLeftDock={showLeftDock}
        showRightDock={showRightDock}
        showFilmstrip={showFilmstrip}
        onToggleLeftDock={() => setShowLeftDock((v) => !v)}
        onToggleRightDock={() => setShowRightDock((v) => !v)}
        onToggleFilmstrip={() => setShowFilmstrip((v) => !v)}
      />

      {/* MODE 1: LIBRARY (Code-Split) */}
      {mode === "library" && (
        <Suspense fallback={null}>
        <LibraryView
          photos={photos}
          thumbnails={thumbnails}
          collections={collections}
          activeCollectionId={activeCollectionId}
          collectionPhotoIds={collectionPhotoIds}
          onSelectCollection={async (cid) => {
            setActiveCollectionId(cid);
            if (!cid) {
              setCollectionPhotoIds(null);
            } else {
              const ids = await api.listCollectionPhotoIds(cid).catch(() => []);
              setCollectionPhotoIds(ids);
            }
          }}
          onCreateCollection={async (name) => {
            await api.createCollection(name);
            const fresh = await api.listCollections();
            setCollections(fresh);
            notify(`Đã tạo Collection "${name}".`);
          }}
          onDeleteCollection={async (cid) => {
            await api.deleteCollection(cid);
            const fresh = await api.listCollections();
            setCollections(fresh);
            if (activeCollectionId === cid) {
              setActiveCollectionId(null);
              setCollectionPhotoIds(null);
            }
          }}
          onAddSelectedToCollection={async (cid) => {
            if (!selectedIds.length) return;
            const added = await api.addPhotosToCollection(cid, selectedIds);
            const fresh = await api.listCollections();
            setCollections(fresh);
            if (activeCollectionId === cid) {
              const ids = await api.listCollectionPhotoIds(cid).catch(() => []);
              setCollectionPhotoIds(ids);
            }
            notify(`Đã thêm ${added} ảnh vào Collection.`);
          }}
          activePhotoId={activePhotoId}
          selectedIds={selectedIds}
          onToggleSelect={(id) =>
            setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]))
          }
          onSelectAll={setSelectedIds}
          onClearSelection={() => setSelectedIds([])}
          onOpenDevelop={(id) => {
            const p = photos.find((x) => x.id === id);
            if (p) {
              openPhoto(p);
              setMode("develop");
            }
          }}
          onImportFiles={handleImportFiles}
          onImportFolder={handleImportFolder}
          onImportLrcat={async () => {
            const p = await api.pickLrcatFile();
            if (!p) return;
            notify("Đang đọc Lightroom Classic Catalog (.lrcat)...");
            try {
              const res = await api.importLrcatCatalog(p);
              const fresh = await api.listCatalogPhotos();
              setPhotos(fresh);
              loadThumbnails(res.photos);
              notify(
                `Đã nhập ${res.imported}/${res.total_rows} ảnh từ .lrcat (giữ Rating, Flag & Develop${res.missing_files > 0 ? `, thiếu ${res.missing_files} file gốc` : ""}).`,
              );
            } catch (err) {
              notify(`Lỗi nhập .lrcat: ${String(err)}`);
            }
          }}
          onAiCull={async (photoIds, applyFlags) => {
            try {
              const rep = await api.aiCullCatalogPhotos(photoIds, applyFlags);
              if (applyFlags) {
                const fresh = await api.listCatalogPhotos();
                setPhotos(fresh);
                notify(
                  `AI Smart Cull đã gắn cờ ${rep.picked} Pick, ${rep.rejected} Reject (${rep.burst_groups} nhóm Burst).`,
                );
              } else {
                notify(
                  `AI Smart Cull phân tích xong ${rep.total} ảnh: ${rep.picked} Pick, ${rep.rejected} Reject, ${rep.burst_groups} nhóm Burst.`,
                );
              }
              return rep;
            } catch (err) {
              notify(`Lỗi AI Smart Cull: ${String(err)}`);
              return null;
            }
          }}
          onUpdateMeta={(id, rating, flag, color) => {
            api.updatePhotoMetadata(id, rating, flag, color).catch(() => {});
            setPhotos((prev) =>
              prev.map((p) =>
                p.id === id
                  ? {
                      ...p,
                      rating: rating ?? p.rating,
                      flag: (flag as CatalogPhoto["flag"]) ?? p.flag,
                      color_label: (color as CatalogPhoto["color_label"]) ?? p.color_label,
                    }
                  : p,
              ),
            );
          }}
          onDeletePhoto={async (id) => {
            await api.removePhotoFromCatalog(id);
            const remaining = photos.filter((p) => p.id !== id);
            setPhotos(remaining);
            setSelectedIds((prev) => prev.filter((x) => x !== id));
            if (activePhotoId === id) {
              if (remaining.length > 0) {
                openPhoto(remaining[0]);
              } else {
                activeId.current = null;
                ++openGeneration.current;
                setActivePhotoId(null);
                setActivePreviewUrl(null);
                setParams(defaultDevelopParams());
                api.setActivePhoto(null).catch(() => {});
              }
            }
          }}
          onCreateVirtualCopy={async (id) => {
            const vc = await api.createVirtualCopy(id);
            const fresh = await api.listCatalogPhotos();
            setPhotos(fresh);
            loadThumbnails([vc]);
            notify(`Đã tạo ${vc.copy_name ?? "Virtual Copy"} cho ${vc.filename}`);
          }}
          onStackSelected={async () => {
            if (selectedIds.length < 2) return;
            const stackId = `stk-${Date.now().toString(36)}`;
            await api.setPhotoStack(selectedIds, stackId);
            const fresh = await api.listCatalogPhotos();
            setPhotos(fresh);
            notify(`Đã gộp ${selectedIds.length} ảnh vào Stack.`);
          }}
          onSyncXmpSidecar={async (id, direction) => {
            try {
              const updated = await api.syncXmpSidecar(id, direction);
              setPhotos((prev) => prev.map((p) => (p.id === id ? updated : p)));
              notify(
                direction === "write"
                  ? `Đã ghi file .xmp sidecar cạnh ${updated.filename}`
                  : `Đã đọc lại .xmp sidecar cho ${updated.filename}`,
              );
            } catch (err) {
              notify(`Lỗi đồng bộ .xmp sidecar: ${String(err)}`);
            }
          }}
          onSyncSelected={async () => {
            const count = await api.syncDevelopToPhotos(params, selectedIds, true);
            const fresh = await api.listCatalogPhotos();
            setPhotos(fresh);
            notify(`Đã đồng bộ công thức màu hiện tại lên ${count} ảnh!`);
          }}
          onBatchExport={() => setExportOpen(true)}
          onOpenBatchStudio={() => setBatchStudioOpen(true)}
          onMergeHdr={() => handleComputationalMerge("hdr")}
          onStitchPanorama={() => handleComputationalMerge("pano")}
          onMergeFocusStack={() => handleComputationalMerge("focus")}
          tetherStatus={tetherStatus}
          onToggleTether={handleToggleTether}
          lang={lang}
        />
        </Suspense>
      )}

      {/* MODE 2: DEVELOP STUDIO (LIGHTROOM CLONE + SURPASS) */}
      {mode === "develop" && (
        <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
          <div className="flex-1 flex min-h-0 overflow-hidden">
            {showLeftDock && (
              <LeftPresetDock
                presets={presets}
                previewImageUrl={activePreviewUrl}
                activePresetId={activePresetId}
                presetAmount={presetAmount}
                onPresetAmountChange={handlePresetAmountChange}
                onHoverPreset={setHoverPreset}
                onSelectPreset={handleSelectPreset}
                onToggleFavorite={async (id) => {
                  const fav = await api.togglePresetFavorite(id);
                  setPresets((prev) => prev.map((p) => (p.id === id ? { ...p, favorite: fav } : p)));
                }}
                onImportXmp={handleImportXmp}
                onScanLocalAdobe={handleScanLocalAdobe}
                scanningAdobe={scanningAdobe}
                onSaveUserPreset={async (name, category) => {
                  await api.saveCustomPreset(name, category, "T-Photo Custom Preset", params);
                  const fresh = await api.listAllPresets();
                  setPresets(fresh);
                  notify(`Đã lưu Preset "${name}".`);
                }}
                builtinLuts={builtinLuts}
                localLuts={localLuts}
                activeLutId={params.lut_id}
                onSelectLut={(lut_id) =>
                  commitParams({ ...params, lut_id, lut_intensity: lut_id ? 80 : 100 }, "Đổi 3D LUT")
                }
                snapshots={snapshots}
                onCreateSnapshot={async (name) => {
                  if (!activePhotoId) return;
                  const snap = await api.createSnapshot(activePhotoId, name, params);
                  setSnapshots((prev) => [snap, ...prev]);
                  notify(`Đã lưu Snapshot "${name}".`);
                }}
                onRestoreSnapshot={(snap) => {
                  commitParams(snap.develop, `Khôi phục Snapshot: ${snap.name}`);
                }}
                history={history}
                historyIndex={historyIndex}
                onJumpHistory={(idx) => {
                  const target = history[idx];
                  if (!target) return;
                  historyIndexRef.current = idx;
                  setHistoryIndex(idx);
                  setParams(target.params);
                  if (activePhotoId) {
                    setPhotos((prev) =>
                      prev.map((p) => (p.id === activePhotoId ? { ...p, develop: target.params } : p)),
                    );
                    cancelSave(activePhotoId);
                    api.savePhotoDevelop(activePhotoId, target.params).catch(() => {});
                  }
                }}
              />
            )}

            <ViewportCanvas
              photoId={activePhotoId}
              imageDataUrl={activePreviewUrl}
              params={displayedParams}
              lutTexture={lutTexture}
              compareMode={compareMode}
              onCompareModeChange={setCompareMode}
              showClipping={showClipping}
              cropMode={cropMode}
              onToggleCropMode={() => {
                setHealMode(false);
                setObjectRemoveMode(false);
                setMarkupMode(false);
                setLogoMode(false);
                setCropMode((c) => !c);
              }}
              wbPickerActive={wbPickerActive}
              onToggleWbPicker={() => {
                setHealMode(false);
                setObjectRemoveMode(false);
                setMarkupMode(false);
                setLogoMode(false);
                setWbPickerActive((w) => !w);
              }}
              onWbPickAbsolute={(temperature, tint) => {
                commitParams(
                  {
                    ...params,
                    temperature: Math.max(-100, Math.min(100, temperature)),
                    tint: Math.max(-100, Math.min(100, tint)),
                  },
                  "Eyedropper White Balance",
                );
                setWbPickerActive(false);
                notify(`Đã cân bằng trắng trung tính (Temp ${temperature >= 0 ? "+" : ""}${temperature}, Tint ${tint >= 0 ? "+" : ""}${tint}).`);
              }}
              healMode={healMode}
              onToggleHealMode={() => {
                setCropMode(false);
                setWbPickerActive(false);
                setObjectRemoveMode(false);
                setMaskBrushMode(false);
                setMarkupMode(false);
                setLogoMode(false);
                setHealMode((h) => !h);
              }}
              onHealSpotsChange={(heal_spots, label) =>
                commitParams({ ...params, heal_spots }, label)
              }
              quickAiOpen={quickAiOpen}
              onToggleQuickAi={() => setQuickAiOpen((v) => !v)}
              quickAiBusy={quickAiBusy}
              quickAiModelLabel={
                llmCfg.enabled && llmDiscovery?.reachable ? llmCfg.model : "Rust Local"
              }
              onQuickAiSubmit={async (q) => {
                setQuickAiBusy(true);
                try {
                  await handleRunAiPrompt(q, llmCfg);
                } finally {
                  setQuickAiBusy(false);
                }
              }}
              backdrop={backdrop}
              onBackdropChange={setBackdrop}
              onHistogramUpdate={setHistogram}
              onScopeFrameUpdate={setScopeFrame}
              softProofMode={softProofMode}
              onSoftProofModeChange={setSoftProofMode}
              showGamutWarning={showGamutWarning}
              onToggleGamutWarning={() => setShowGamutWarning((v) => !v)}
              hdrEdr={hdrEdr}
              onToggleHdrEdr={() => setHdrEdr((v) => !v)}
              onStraightenDelta={handleStraightenDelta}
              lang={lang}
              onCropRectChange={(left, top, right, bottom, commit) =>
                commitParams(
                  { ...params, crop: { ...params.crop, left, top, right, bottom } },
                  commit ? "Cắt khung ảnh (Crop)" : undefined,
                )
              }
              hoverPresetName={hoverPreset?.name ?? null}
              activeMask={params.masks.find((m) => m.id === selectedMaskId) ?? null}
              onUpdateMask={(updated, commitLabel) =>
                commitParams(
                  {
                    ...params,
                    masks: params.masks.map((m) => (m.id === updated.id ? updated : m)),
                  },
                  commitLabel,
                )
              }
              showMaskOverlay={showMaskOverlay}
              onToggleMaskOverlay={() => setShowMaskOverlay((v) => !v)}
              maskBrushMode={maskBrushMode}
              onToggleMaskBrushMode={handleToggleMaskBrushMode}
              objectRemoveMode={objectRemoveMode}
              onToggleObjectRemoveMode={() => {
                setCropMode(false);
                setWbPickerActive(false);
                setHealMode(false);
                setMaskBrushMode(false);
                setMarkupMode(false);
                setLogoMode(false);
                setObjectRemoveMode((v) => !v);
              }}
              onCommitObjectRemoval={handleCommitObjectRemoval}
              objectRemoveBusy={objectRemoveBusy}
              onRestoreOriginalSource={handleRestoreOriginalSource}
              markupMode={markupMode}
              onToggleMarkupMode={() => {
                setCropMode(false);
                setWbPickerActive(false);
                setHealMode(false);
                setMaskBrushMode(false);
                setObjectRemoveMode(false);
                setLogoMode(false);
                setMarkupMode((v) => !v);
              }}
              onAnnotationsChange={(annotations: AnnotationItem[], label?: string) =>
                commitParams({ ...params, annotations }, label)
              }
              logoMode={logoMode}
              onToggleLogoMode={() => {
                setCropMode(false);
                setWbPickerActive(false);
                setHealMode(false);
                setMaskBrushMode(false);
                setObjectRemoveMode(false);
                setMarkupMode(false);
                setLogoMode((v) => !v);
              }}
              savedLogos={savedLogos}
              onLogoOverlayChange={(logo_overlay: LogoOverlayParams, label?: string) =>
                commitParams({ ...params, logo_overlay }, label)
              }
              onImportBrandLogo={handleImportBrandLogo}
              onDeleteBrandLogo={handleDeleteBrandLogo}
            />

            {showRightDock && (
              <RightInspector
                key={activePhotoId}
                params={params}
                exif={activePhoto?.exif}
                histogram={histogram}
                scopeFrame={scopeFrame}
                lang={lang}
                showClipping={showClipping}
                onToggleClipping={() => setShowClipping((c) => !c)}
                onChange={(next, lbl) => commitParams(next, lbl)}
                onAutoEnhance={handleAutoEnhance}
                onInstantCrisp={handleInstantCrisp}
                onResetAll={() => {
                  setActivePresetId(null);
                  setActivePresetRaw(null);
                  setSelectedMaskId(null);
                  if (activePhotoId) {
                    setUpscale2xPhotos((prev) => {
                      const updated = { ...prev, [activePhotoId]: false };
                      api.setAppSetting("upscale2x_photos", JSON.stringify(updated)).catch(() => {});
                      return updated;
                    });
                  }
                  commitParams(defaultDevelopParams(), "Reset toàn bộ");
                  notify("Đã đưa ảnh về thông số gốc.");
                }}
                onCopySettings={() => {
                  setClipboardParams(params);
                  notify("Đã copy toàn bộ thông số Develop.");
                }}
                onPasteSettings={() => {
                  if (!clipboardParams) return;
                  commitParams(
                    { ...clipboardParams, crop: params.crop, heal_spots: params.heal_spots ?? [] },
                    "Paste Develop",
                  );
                  notify("Đã dán thông số Develop.");
                }}
                hasClipboard={clipboardParams !== null}
                builtinLuts={builtinLuts}
                localLuts={localLuts}
                onPickLutFile={async () => {
                  const p = await api.pickLutFile();
                  if (p) {
                    commitParams({ ...params, lut_id: p, lut_intensity: 85 }, "Nhập 3D LUT");
                    notify("Đã nạp file 3D LUT vào GPU.");
                  }
                }}
                onExportCubeLut={async () => {
                  const dst = await api.pickSavePath("T-Photo_Grade.cube", "cube");
                  if (!dst) return;
                  await api.exportGradeAsCubeLut(dst, activePhoto?.filename ?? "T-Photo LUT", params, 33);
                  notify(`Đã xuất 33×33×33 .cube LUT: ${dst}`);
                }}
                onExportXmp={async () => {
                  const dst = await api.pickSavePath("T-Photo_Preset.xmp", "xmp");
                  if (!dst) return;
                  await api.exportPresetToXmp(dst, "T-Photo Custom Grade", "T-Photo", params);
                  notify(`Đã xuất Lightroom .xmp Preset: ${dst}`);
                }}
                selectedMaskId={selectedMaskId}
                onSelectMaskId={setSelectedMaskId}
                activePhotoId={activePhotoId}
                showMaskOverlay={showMaskOverlay}
                onToggleMaskOverlay={() => setShowMaskOverlay((v) => !v)}
                maskBrushMode={maskBrushMode}
                onToggleMaskBrushMode={handleToggleMaskBrushMode}
                objectRemoveMode={objectRemoveMode}
                onToggleObjectRemoveMode={() => {
                  setCropMode(false);
                  setWbPickerActive(false);
                  setHealMode(false);
                  setMaskBrushMode(false);
                  setObjectRemoveMode((v) => !v);
                }}
                aiMaskBusy={aiMaskBusy}
                faceAnalysis={faceAnalysis}
                onAiGenerateMask={handleAiGenerateMask}
                onAiAutoStraighten={handleAiAutoStraighten}
                onAiDetectPortrait={handleAiDetectPortrait}
                onAiSyncPortraitBatch={handleAiSyncPortraitBatch}
                onAiLensBlurAutoDepth={handleAiLensBlurAutoDepth}
              />
            )}
          </div>

          {showFilmstrip && (
            <Filmstrip
              photos={photos}
              thumbnails={thumbnails}
              activePhotoId={activePhotoId}
              onSelectPhoto={(id) => {
                const target = photos.find((p) => p.id === id);
                if (target) openPhoto(target);
              }}
            />
          )}
        </div>
      )}

      {/* MODE 3: 24 ONE-CLICK PLUGINS LAB (Code-Split) */}
      {mode === "plugins" && (
        <Suspense fallback={null}>
        <PluginsLabView
          plugins={plugins}
          hasActivePhoto={activePhoto !== null}
          activePhotoName={activePhoto?.filename ?? null}
          currentParams={params}
          onRunPlugin={handleRunPlugin}
          onRunColorMatch={handleRunColorMatch}
          onInstallCustomPlugin={async (name, category, badge, desc) => {
            const id = `user-${Date.now().toString(36)}`;
            await api.installCustomPlugin({
              id,
              name,
              category,
              badge,
              description: desc,
              params,
            });
            const fresh = await api.listPlugins();
            setPlugins(fresh);
            notify(`Đã cài đặt Custom Plugin "${name}".`);
          }}
          onImportTplugin={handleImportTplugin}
          onExportTplugin={handleExportTplugin}
        />
        </Suspense>
      )}

      {/* MODE 4: AI DIRECTOR & NATIVE RUST MCP 3.0 HUB (Code-Split) */}
      {mode === "ai-mcp" && (
        <Suspense fallback={null}>
        <AiMcpHubView
          activePhotoId={activePhotoId}
          activePhotoName={activePhoto?.filename ?? null}
          editedPhotoCount={photos.filter((p) => p.edited).length}
          presetCount={presets.length}
          pluginCount={plugins.length}
          analysis={analysis}
          onRefreshAnalysis={() => {
            if (activePhotoId) {
              api.analyzeCatalogPhoto(activePhotoId, params).then(setAnalysis).catch(() => {});
            }
          }}
          llmCfg={llmCfg}
          onLlmCfgChange={(nextCfg) => {
            setLlmCfg(nextCfg);
            api.setAppSetting("llm_config", JSON.stringify(nextCfg)).catch(() => {});
          }}
          llmDiscovery={llmDiscovery}
          onRefreshModels={() => discoverLlm(llmCfg.endpoint_url, llmCfg.api_key, false)}
          onRunAiPrompt={handleRunAiPrompt}
          onMatchLookNondestructive={async () => {
            if (!activePhotoId) return;
            const refs = await api.pickPhotoFiles();
            if (!refs.length) return;
            try {
              const matched = await api.aiMatchLookNondestructive(activePhotoId, refs[0], 100);
              commitParams(matched, "AI Non-Destructive Look Match");
              setMode("develop");
              notify("Đã khớp màu không phá huỷ từ ảnh mẫu (có thể tinh chỉnh lại mọi thanh trượt)!");
            } catch (err) {
              notify(`Lỗi Khớp Look: ${String(err)}`);
            }
          }}
          onApplyStyleProfile={async (profileId, profileName, strength) => {
            if (!activePhotoId) return;
            try {
              const styled = await api.applyStyleProfile(profileId, activePhotoId, strength);
              commitParams(styled, `T-Style: ${profileName}`);
              setMode("develop");
              notify(`Đã áp phong cách cá nhân "${profileName}" (${strength}%) thích nghi theo ánh sáng ảnh.`);
            } catch (err) {
              notify(`Lỗi áp T-Style: ${String(err)}`);
            }
          }}
          onApplyStyleProfileBatch={async (profileId, profileName, strength) => {
            try {
              const targets = selectedIds.length > 0 ? selectedIds : [];
              const count = await api.applyStyleProfileBatch(profileId, targets, strength);
              const fresh = await api.listCatalogPhotos();
              setPhotos(fresh);
              if (activePhotoId) {
                const updatedActive = fresh.find((p) => p.id === activePhotoId);
                if (updatedActive) setParams(updatedActive.develop);
              }
              notify(`Đã áp T-Style "${profileName}" hàng loạt cho ${count} ảnh (thích nghi từng ảnh)!`);
            } catch (err) {
              notify(`Lỗi áp T-Style hàng loạt: ${String(err)}`);
            }
          }}
          mcpInfo={mcpInfo}
          onRefreshMcp={() => api.getMcpHubInfo().then(setMcpInfo).catch(() => {})}
          onApplyPresetById={(pid) => {
            const found = presets.find((p) => p.id === pid);
            if (found) {
              handleSelectPreset(found);
              setMode("develop");
            }
          }}
        />
        </Suspense>
      )}

      {/* Lazy-Mounted Modals (zero startup cost when closed!) */}
      {batchStudioOpen && (
        <Suspense fallback={null}>
          <BatchFolderStudioModal
            open={batchStudioOpen}
            onClose={() => setBatchStudioOpen(false)}
            photos={photos}
            selectedIds={selectedIds}
            activePhoto={activePhoto}
            currentParams={params}
            presets={presets}
            savedLogos={savedLogos}
            onSavePreset={async (name, category) => {
              await api.saveCustomPreset(name, category, "T-Photo Batch Sample Preset", params);
              const fresh = await api.listAllPresets();
              setPresets(fresh);
            }}
            onImportLogo={handleImportBrandLogo}
            onOpenSampleInDevelop={handleOpenSampleInDevelop}
            onNotify={notify}
          />
        </Suspense>
      )}
      {exportOpen && (
        <Suspense fallback={null}>
          <ExportModal
            open={exportOpen}
            batchCount={selectedIds.length > 1 ? selectedIds.length : 1}
            defaultFilename={activePhoto?.filename ?? "photo.jpg"}
            defaultUpscale2x={activePhotoId ? Boolean(upscale2xPhotos[activePhotoId]) : false}
            onClose={() => setExportOpen(false)}
            onExportSingle={handleExportSingle}
            onExportBatch={handleExportBatch}
          />
        </Suspense>
      )}
      {shortcutsOpen && (
        <Suspense fallback={null}>
          <ShortcutModal open={shortcutsOpen} onClose={() => setShortcutsOpen(false)} />
        </Suspense>
      )}
      {commandPaletteOpen && (
        <Suspense fallback={null}>
          <CommandPalette
            open={commandPaletteOpen}
            onClose={() => setCommandPaletteOpen(false)}
            commands={paletteCommands}
            lang={lang}
          />
        </Suspense>
      )}

      {/* Subtle Floating Toast */}
      {toast && (
        <div
          className="fixed bottom-16 right-5 z-50 px-4 py-2 rounded-xl text-xs font-medium glass-panel"
          style={{ border: "1px solid var(--accent-soft-hover)", color: "var(--ink-1)" }}
        >
          {toast}
        </div>
      )}
    </div>
  );
};
