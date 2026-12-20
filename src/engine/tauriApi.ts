// language: TypeScript, file: src/engine/tauriApi.ts, target: Tauri v2 IPC
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AiEditSuggestion,
  AiMaskResult,
  AutoGeometrySuggestion,
  BatchFolderScanResult,
  BrandLogoItem,
  BrushStroke,
  BuiltinLutInfo,
  CatalogCollection,
  CatalogPhoto,
  CullBatchReport,
  DevelopParams,
  ExportColorSpace,
  ExportFormat,
  ExportOptions,
  FaceStudioAnalysis,
  FolderBatchPipelineRequest,
  FolderBatchPipelineResult,
  ImageAnalysis,
  LlmConfig,
  LlmDiscoveryResult,
  LlmTestResult,
  LocalAdobeScanResult,
  LocalAiMemoryStatus,
  LocalLutFile,
  LrcatImportResult,
  LutTexturePayload,
  McpHubInfo,
  MuseRemoteMcpPermission,
  MuseRemoteMcpStatus,
  MuseRemoteMcpTokenResult,
  PhotoPreset,
  PhotoSnapshot,
  PluginApplyResult,
  PluginInfo,
  PortraitParams,
  StyleProfileSummary,
  TetherStatus,
  TPluginBundle,
} from "../types/photo";

export type { ExportOptions };

export interface PreviewPayload {
  photo_id: string;
  data_url: string;
  width: number;
  height: number;
}

export interface PreviewPathPayload {
  photo_id: string;
  file_path: string;
  width: number;
  height: number;
  modified_ms: number;
}

export interface BatchExportRequest {
  photo_ids: string[];
  output_dir: string;
  format: ExportFormat;
  quality: number;
  max_edge: number | null;
  upscale_2x: boolean;
  suffix: string;
  color_space?: ExportColorSpace;
  strip_metadata?: boolean;
  watermark_text?: string | null;
}

export interface BatchExportResult {
  succeeded: number;
  failed: number;
  outputs: string[];
  errors: string[];
}

export const api = {
  takeOpenDocuments: () => invoke<string[]>("take_open_documents"),
  listCatalogPhotos: () => invoke<CatalogPhoto[]>("list_catalog_photos"),
  setActivePhoto: (photoId: string | null) => invoke<void>("set_active_photo", { photoId }),
  importPhotos: (paths: string[]) => invoke<CatalogPhoto[]>("import_photos", { paths }),
  getPhotoPreview: (photoId: string, maxEdge?: number) =>
    invoke<PreviewPayload>("get_photo_preview", { photoId, maxEdge }),
  getPhotoPreviewUrl: async (photoId: string, maxEdge = 2048): Promise<string> => {
    const res = await invoke<PreviewPathPayload>("get_photo_preview_path", { photoId, maxEdge });
    const url = convertFileSrc(res.file_path);
    return res.modified_ms > 0 ? `${url}?v=${res.modified_ms}` : url;
  },
  getPhotoThumbnailUrl: async (photoId: string): Promise<string> => {
    const path = await invoke<string>("get_photo_thumbnail_path", { photoId });
    return convertFileSrc(path);
  },
  getPhotoLoupeTile: (
    photoId: string,
    normX: number,
    normY: number,
    normW: number,
    normH: number,
    params: DevelopParams,
    maxEdge?: number,
  ) =>
    invoke<PreviewPayload>("get_photo_loupe_tile", {
      photoId,
      normX,
      normY,
      normW,
      normH,
      maxEdge,
      params,
    }),
  syncXmpSidecar: (photoId: string, direction: "read" | "write") =>
    invoke<CatalogPhoto>("sync_xmp_sidecar", { photoId, direction }),
  createVirtualCopy: (photoId: string, copyName?: string) =>
    invoke<CatalogPhoto>("create_virtual_copy", { photoId, copyName }),
  setPhotoStack: (photoIds: string[], stackId: string | null) =>
    invoke<void>("set_photo_stack", { photoIds, stackId }),
  listCollections: () => invoke<CatalogCollection[]>("list_collections"),
  createCollection: (name: string, kind?: string, queryJson?: string) =>
    invoke<CatalogCollection>("create_collection", { name, kind, queryJson }),
  deleteCollection: (collectionId: string) =>
    invoke<void>("delete_collection", { collectionId }),
  addPhotosToCollection: (collectionId: string, photoIds: string[]) =>
    invoke<number>("add_photos_to_collection", { collectionId, photoIds }),
  removePhotoFromCollection: (collectionId: string, photoId: string) =>
    invoke<void>("remove_photo_from_collection", { collectionId, photoId }),
  listCollectionPhotoIds: (collectionId: string) =>
    invoke<string[]>("list_collection_photo_ids", { collectionId }),

  aiGenerateMask: (
    photoId: string,
    kind: "subject" | "person" | "background" | "face_skin" | "face_eyes" | "face_lips" | "face_teeth",
  ) => invoke<AiMaskResult>("ai_generate_mask", { photoId, kind }),
  aiAutoStraightenAndCrop: (photoId: string) =>
    invoke<AutoGeometrySuggestion>("ai_auto_straighten_and_crop", { photoId }),
  aiAnalyzePortraitFaces: (photoId: string) =>
    invoke<FaceStudioAnalysis>("ai_analyze_portrait_faces", { photoId }),
  aiRemoveObjectBrush: (photoId: string, strokes: BrushStroke[], inPlace = true) =>
    invoke<CatalogPhoto>("ai_remove_object_brush", { photoId, strokes, inPlace }),
  restorePhotoOriginalSource: (photoId: string) =>
    invoke<CatalogPhoto>("restore_photo_original_source", { photoId }),
  scanBatchFolder: (folderPath: string) =>
    invoke<BatchFolderScanResult>("scan_batch_folder", { folderPath }),
  runFolderBatchPipeline: (req: FolderBatchPipelineRequest) =>
    invoke<FolderBatchPipelineResult>("run_folder_batch_pipeline", { req }),
  importBrandLogo: (sourcePath: string, name?: string) =>
    invoke<BrandLogoItem>("import_brand_logo", { sourcePath, name }),
  listBrandLogos: () => invoke<BrandLogoItem[]>("list_brand_logos"),
  deleteBrandLogo: (logoId: string) => invoke<void>("delete_brand_logo", { logoId }),
  openFolderInFinder: (path: string) => invoke<void>("open_folder_in_finder", { path }),
  aiSyncPortraitBatch: (sourcePortrait: PortraitParams, targetPhotoIds: string[]) =>
    invoke<number>("ai_sync_portrait_batch", { sourcePortrait, targetPhotoIds }),
  getLocalAiModelsStatus: () => invoke<LocalAiMemoryStatus>("get_local_ai_models_status"),
  acquireLocalAiModel: (modelId: string) =>
    invoke<LocalAiMemoryStatus>("acquire_local_ai_model", { modelId }),
  unloadLocalAiModels: () => invoke<LocalAiMemoryStatus>("unload_local_ai_models"),
  renderProcessedPreview: (photoId: string, params: DevelopParams, maxEdge?: number) =>
    invoke<PreviewPayload>("render_processed_preview", { photoId, params, maxEdge }),
  savePhotoDevelop: (photoId: string, params: DevelopParams) =>
    invoke<void>("save_photo_develop", { photoId, params }),
  updatePhotoMetadata: (
    photoId: string,
    rating?: number,
    flag?: string,
    colorLabel?: string,
  ) => invoke<void>("update_photo_metadata", { photoId, rating, flag, colorLabel }),
  removePhotoFromCatalog: (photoId: string) =>
    invoke<void>("remove_photo_from_catalog", { photoId }),
  syncDevelopToPhotos: (
    sourceParams: DevelopParams,
    targetPhotoIds: string[],
    preserveCrop: boolean,
  ) => invoke<number>("sync_develop_to_photos", { sourceParams, targetPhotoIds, preserveCrop }),
  analyzeCatalogPhoto: (photoId: string, params?: DevelopParams) =>
    invoke<ImageAnalysis>("analyze_catalog_photo", { photoId, params }),
  computePhotoAutoEnhance: (photoId: string) =>
    invoke<DevelopParams>("compute_photo_auto_enhance", { photoId }),

  listAllPresets: () => invoke<PhotoPreset[]>("list_all_presets"),
  togglePresetFavorite: (presetId: string) =>
    invoke<boolean>("toggle_preset_favorite", { presetId }),
  saveCustomPreset: (name: string, category: string, description: string, params: DevelopParams) =>
    invoke<PhotoPreset>("save_custom_preset", { name, category, description, params }),
  importPresetFiles: (paths: string[]) => invoke<PhotoPreset[]>("import_preset_files", { paths }),
  scanAndImportLocalAdobe: (importIntoCatalog: boolean) =>
    invoke<LocalAdobeScanResult>("scan_and_import_local_adobe", { importIntoCatalog }),
  exportPresetToXmp: (outputPath: string, name: string, category: string, params: DevelopParams) =>
    invoke<string>("export_preset_to_xmp", { outputPath, name, category, params }),

  listBuiltinLuts: () => invoke<BuiltinLutInfo[]>("list_builtin_luts"),
  listLocalLuts: () => invoke<LocalLutFile[]>("list_local_luts"),
  loadLutTexture: (lutId: string) => invoke<LutTexturePayload>("load_lut_texture", { lutId }),
  exportGradeAsCubeLut: (
    outputPath: string,
    title: string,
    params: DevelopParams,
    size?: number,
  ) => invoke<string>("export_grade_as_cube_lut", { outputPath, title, params, size }),

  listPlugins: () => invoke<PluginInfo[]>("list_plugins"),
  runPlugin: (
    photoId: string,
    pluginId: string,
    baseParams: DevelopParams,
    intensity: number,
  ) => invoke<PluginApplyResult>("run_plugin", { photoId, pluginId, baseParams, intensity }),
  runColorMatchExport: (photoId: string, referencePath: string, strength: number) =>
    invoke<CatalogPhoto>("run_color_match_export", { photoId, referencePath, strength }),
  installCustomPlugin: (manifest: {
    id: string;
    name: string;
    category: string;
    badge: string;
    description: string;
    params: DevelopParams;
  }) => invoke<string>("install_custom_plugin", { manifest }),
  importTpluginFile: (filePath: string) =>
    invoke<TPluginBundle>("import_tplugin_file_cmd", { filePath }),
  exportTpluginBundle: (bundle: TPluginBundle, outputPath: string) =>
    invoke<string>("export_tplugin_bundle_cmd", { bundle, outputPath }),
  mergeHdrPhotos: (photoIds: string[]) =>
    invoke<CatalogPhoto>("merge_hdr_photos", { photoIds }),
  stitchPanoramaPhotos: (photoIds: string[]) =>
    invoke<CatalogPhoto>("stitch_panorama_photos", { photoIds }),
  mergeFocusStackPhotos: (photoIds: string[]) =>
    invoke<CatalogPhoto>("merge_focus_stack_photos", { photoIds }),
  startTetherWatch: (watchDir: string) =>
    invoke<TetherStatus>("start_tether_watch", { watchDir }),
  stopTetherWatch: () => invoke<TetherStatus>("stop_tether_watch"),
  getTetherStatus: () => invoke<TetherStatus>("get_tether_status"),

  aiDirectPhoto: (
    photoId: string | null,
    prompt: string,
    baseParams: DevelopParams,
    llmConfig?: LlmConfig,
  ) => invoke<AiEditSuggestion>("ai_direct_photo", { photoId, prompt, baseParams, llmConfig }),
  importLrcatCatalog: (lrcatPath: string) =>
    invoke<LrcatImportResult>("import_lrcat_catalog", { lrcatPath }),
  aiCullCatalogPhotos: (photoIds: string[], applyFlags: boolean) =>
    invoke<CullBatchReport>("ai_cull_catalog_photos", { photoIds, applyFlags }),
  aiMatchLookNondestructive: (photoId: string, referencePath: string, strength: number) =>
    invoke<DevelopParams>("ai_match_look_nondestructive", { photoId, referencePath, strength }),
  listStyleProfiles: () => invoke<StyleProfileSummary[]>("list_style_profiles"),
  trainStyleProfile: (name: string, photoIds: string[]) =>
    invoke<StyleProfileSummary>("train_style_profile", { name, photoIds }),
  applyStyleProfile: (profileId: string, photoId: string, strength: number) =>
    invoke<DevelopParams>("apply_style_profile", { profileId, photoId, strength }),
  applyStyleProfileBatch: (profileId: string, targetPhotoIds: string[], strength: number) =>
    invoke<number>("apply_style_profile_batch", { profileId, targetPhotoIds, strength }),
  deleteStyleProfile: (profileId: string) =>
    invoke<void>("delete_style_profile", { profileId }),
  discoverAiLlmModels: (endpointUrl: string, apiKey: string) =>
    invoke<LlmDiscoveryResult>("discover_ai_llm_models", { endpointUrl, apiKey }),
  testAiLlmBridge: (llmConfig: LlmConfig) =>
    invoke<LlmTestResult>("test_ai_llm_bridge", { llmConfig }),

  createSnapshot: (photoId: string, name: string, params: DevelopParams) =>
    invoke<PhotoSnapshot>("create_snapshot", { photoId, name, params }),
  listSnapshots: (photoId: string) => invoke<PhotoSnapshot[]>("list_snapshots", { photoId }),

  exportSinglePhoto: (
    photoId: string,
    params: DevelopParams,
    outputPath: string,
    options: ExportOptions,
  ) => invoke<string>("export_single_photo", { photoId, params, outputPath, options }),
  batchExportPhotos: (req: BatchExportRequest) =>
    invoke<BatchExportResult>("batch_export_photos", { req }),

  getMcpHubInfo: () => invoke<McpHubInfo>("get_mcp_hub_info"),
  getMuseRemoteMcpStatus: () => invoke<MuseRemoteMcpStatus>("get_muse_remote_mcp_status"),
  updateMuseRemoteMcpConfig: (cfg: {
    enabled?: boolean;
    permission?: MuseRemoteMcpPermission;
    port?: number;
  }) =>
    invoke<MuseRemoteMcpStatus>("update_muse_remote_mcp_config", {
      enabled: cfg.enabled ?? null,
      permission: cfg.permission ?? null,
      port: cfg.port ?? null,
    }),
  revealMuseRemoteMcpToken: () => invoke<MuseRemoteMcpTokenResult>("reveal_muse_remote_mcp_token"),
  rotateMuseRemoteMcpToken: () => invoke<MuseRemoteMcpTokenResult>("rotate_muse_remote_mcp_token"),
  getAppSetting: (key: string) => invoke<string | null>("get_app_setting", { key }),
  setAppSetting: (key: string, value: string) =>
    invoke<void>("set_app_setting", { key, value }),
  syncAppearanceAcrossWindows: (theme: string, glassLevel: number) =>
    invoke<void>("sync_appearance_across_windows", { theme, glassLevel }),
  openMainWindow: () => invoke<void>("open_main_window"),
  triggerQuickActionFromPopover: (action: string) =>
    invoke<void>("trigger_quick_action_from_popover", { action }),
  quitApp: () => invoke<void>("quit_app"),

  pickPhotoFiles: async (): Promise<string[]> => {
    const res = await open({
      multiple: true,
      filters: [
        {
          name: "Photos & Camera RAW",
          extensions: [
            "jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif", "avif",
            "dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2",
          ],
        },
      ],
    });
    if (!res) return [];
    return Array.isArray(res) ? res : [res];
  },

  pickFolder: async (): Promise<string | null> => {
    const res = await open({ directory: true, multiple: false });
    return typeof res === "string" ? res : null;
  },

  pickPresetFiles: async (): Promise<string[]> => {
    const res = await open({
      multiple: true,
      filters: [{ name: "Lightroom Presets (.xmp / .lrtemplate)", extensions: ["xmp", "lrtemplate"] }],
    });
    if (!res) return [];
    return Array.isArray(res) ? res : [res];
  },

  pickLutFile: async (): Promise<string | null> => {
    const res = await open({
      multiple: false,
      filters: [{ name: "3D LUT (.cube / .3dl / .look)", extensions: ["cube", "3dl", "look"] }],
    });
    return typeof res === "string" ? res : null;
  },

  pickLrcatFile: async (): Promise<string | null> => {
    const res = await open({
      multiple: false,
      filters: [{ name: "Lightroom Classic Catalog (.lrcat)", extensions: ["lrcat"] }],
    });
    return typeof res === "string" ? res : null;
  },

  pickTpluginFile: async (): Promise<string | null> => {
    const res = await open({
      multiple: false,
      filters: [{ name: "T-Photo Plugin SDK (.tplugin)", extensions: ["tplugin", "json"] }],
    });
    return typeof res === "string" ? res : null;
  },

  pickLogoFile: async (): Promise<string | null> => {
    const res = await open({
      multiple: false,
      filters: [{ name: "Brand Logo Image (PNG / WebP / JPG)", extensions: ["png", "webp", "jpg", "jpeg"] }],
    });
    return typeof res === "string" ? res : null;
  },

  pickSavePath: async (defaultName: string, ext: string): Promise<string | null> => {
    const res = await save({
      defaultPath: defaultName,
      filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
    });
    return typeof res === "string" ? res : null;
  },
};
