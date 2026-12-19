// language: TypeScript, file: src/types/photo.ts, target: React 19 + Tauri v2

export interface CurvePoint {
  x: number;
  y: number;
}

export interface ToneCurve {
  highlights: number;
  lights: number;
  darks: number;
  shadows: number;
  rgb: CurvePoint[];
  red: CurvePoint[];
  green: CurvePoint[];
  blue: CurvePoint[];
}

export interface HslChannels {
  red: number;
  orange: number;
  yellow: number;
  green: number;
  aqua: number;
  blue: number;
  purple: number;
  magenta: number;
}

export interface HslAdjustments {
  hue: HslChannels;
  saturation: HslChannels;
  luminance: HslChannels;
}

export interface ColorWheel {
  hue: number;
  saturation: number;
  luminance: number;
}

export interface ColorGrading {
  shadows: ColorWheel;
  midtones: ColorWheel;
  highlights: ColorWheel;
  global: ColorWheel;
  blending: number;
  balance: number;
}

export interface CameraCalibration {
  shadow_tint: number;
  red_hue: number;
  red_saturation: number;
  green_hue: number;
  green_saturation: number;
  blue_hue: number;
  blue_saturation: number;
}

export interface DetailParams {
  sharpen_amount: number;
  sharpen_radius: number;
  sharpen_detail: number;
  sharpen_masking: number;
  noise_luminance: number;
  noise_color: number;
  skin_smooth: number;
  deband?: number;
}

export interface EffectsParams {
  vignette_amount: number;
  vignette_midpoint: number;
  vignette_roundness: number;
  vignette_feather: number;
  grain_amount: number;
  grain_size: number;
  grain_roughness: number;
  halation: number;
  orton_glow: number;
  fade: number;
  chromatic_fix: number;
  lens_distortion?: number;
  lens_vignette?: number;
}

export interface PointColorSwatch {
  id: string;
  enabled: boolean;
  src_hue: number;
  src_sat: number;
  src_lum: number;
  hue_shift: number;
  sat_shift: number;
  lum_shift: number;
  range: number;
  hue_range: number;
  sat_range: number;
  lum_range: number;
}

export interface CropTransform {
  left: number;
  top: number;
  right: number;
  bottom: number;
  straighten: number;
  rotate_90: number;
  flip_horizontal: boolean;
  flip_vertical: boolean;
  perspective_v: number;
  perspective_h: number;
}

export type MaskCombineOp = "add" | "subtract" | "intersect";

export interface BrushStroke {
  points: Array<[number, number]>;
  radius: number;
  feather: number;
  flow: number;
  erase: boolean;
  auto_mask: boolean;
}

export interface OpticalLensBlurParams {
  enabled: boolean;
  blur_amount: number;
  focal_distance: number;
  blade_count: 5 | 7 | 9;
  cats_eye: number;
  specular_bloom: number;
  depth_mask_rle_b64: string;
  depth_mask_w: number;
  depth_mask_h: number;
}

export interface PortraitParams {
  skin_smooth_low: number;
  skin_texture_keep: number;
  blemish_remove: number;
  dark_circle_remove: number;
  skin_tone_even: number;
  shine_remove: number;
  teeth_whiten: number;
  eye_enhance: number;
  face_boxes: Array<[number, number, number, number]>;
}

export interface FilmLabParams {
  enabled: boolean;
  cmy_cyan: number;
  cmy_magenta: number;
  cmy_yellow: number;
  print_density: number;
  film_compression: number;
  optical_bloom: number;
  rgb_silver_grain: number;
}

export type EffectBlendMode = "normal" | "multiply" | "screen" | "overlay" | "soft_light";

export interface EffectLayer {
  id: string;
  name: string;
  kind:
    | "bleach_bypass"
    | "split_warmth"
    | "matte_lift"
    | "orton_dream"
    | "film_halation"
    | "clarity_punch"
    | string;
  enabled: boolean;
  opacity: number;
  intensity: number;
  blend_mode: EffectBlendMode;
}

export type SoftProofMode = "off" | "srgb" | "display_p3" | "adobe_rgb" | "cmyk_print";
export type StudioLang = "vi" | "en";

export interface TPluginSliderDef {
  key: string;
  label: string;
  min: number;
  max: number;
  default_value: number;
}

export interface TPluginBundle {
  sdk_version: string;
  id: string;
  name: string;
  author: string;
  version: string;
  category: string;
  badge: string;
  description: string;
  params: DevelopParams;
  effect_layers: EffectLayer[];
  sliders: TPluginSliderDef[];
  optional_glsl_snippet?: string | null;
}

export interface TetherStatus {
  active: boolean;
  watch_dir: string | null;
  imported_count: number;
}

export interface ScopeFrame {
  width: number;
  height: number;
  pixels: Uint8Array;
}

export interface AutoGeometrySuggestion {
  straighten_deg: number;
  horizon_confidence: number;
  saliency_rect: [number, number, number, number];
  crop_left: number;
  crop_top: number;
  crop_right: number;
  crop_bottom: number;
}

export interface VisionFaceLandmarks {
  x: number;
  y: number;
  w: number;
  h: number;
  quality: number;
  face_contour: Array<[number, number]>;
  left_eye: Array<[number, number]>;
  right_eye: Array<[number, number]>;
  outer_lips: Array<[number, number]>;
  inner_lips: Array<[number, number]>;
}

export interface FaceStudioAnalysis {
  faces: VisionFaceLandmarks[];
  face_boxes: Array<[number, number, number, number]>;
  eye_sharpness_score: number;
  blink_detected: boolean;
  capture_quality: number;
  skin_mask: MaskShape | null;
  eyes_mask: MaskShape | null;
  lips_mask: MaskShape | null;
  teeth_mask: MaskShape | null;
}

export interface AiMaskResult {
  mask: LocalMask;
  used_vision: boolean;
  face_boxes: Array<[number, number, number, number]>;
}

export interface LocalAiModelSpec {
  id: string;
  name: string;
  task: string;
  license: string;
  commercial_safe: boolean;
  runtime: string;
  disk_mb: number;
  ram_mb: number;
  filename: string;
  builtin: boolean;
  installed: boolean;
  active_in_ram: boolean;
}

export interface LocalAiMemoryStatus {
  max_ram_budget_mb: number;
  active_ram_mb: number;
  active_models: string[];
  models_dir: string;
  models: LocalAiModelSpec[];
}

export type MaskShape =
  | { type: "linear_gradient"; start_x: number; start_y: number; end_x: number; end_y: number }
  | { type: "radial_gradient"; center_x: number; center_y: number; radius_x: number; radius_y: number; feather: number }
  | { type: "luminance_range"; min_luma: number; max_luma: number; smoothness: number }
  | { type: "color_range"; target_hue: number; hue_range: number; min_sat: number }
  | { type: "sky_auto"; horizon_y: number; feather: number }
  | { type: "subject_radial"; center_x: number; center_y: number; radius: number; feather: number }
  | { type: "raster_mask"; width: number; height: number; alpha_rle_b64: string; feather: number }
  | { type: "brush_strokes"; strokes: BrushStroke[] };

export interface LocalMask {
  id: string;
  name: string;
  enabled: boolean;
  inverted: boolean;
  opacity: number;
  combine_op?: MaskCombineOp;
  shape: MaskShape;
  exposure: number;
  contrast: number;
  highlights: number;
  shadows: number;
  temp: number;
  tint: number;
  saturation: number;
  clarity: number;
  dehaze: number;
  sharpness: number;
}

export interface HealSpot {
  id: string;
  x: number;
  y: number;
  source_x: number;
  source_y: number;
  radius: number;
  feather: number;
  opacity: number;
  heal_mode: boolean;
}

export type AnnotationKind =
  | "arrow"
  | "step_badge"
  | "blur_box"
  | "mosaic_box"
  | "rect"
  | "ellipse"
  | "line"
  | "text";

export interface AnnotationItem {
  id: string;
  kind: AnnotationKind;
  visible: boolean;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  color: string;
  bg_color: string;
  stroke_width: number;
  fill_opacity: number;
  strength: number;
  corner_radius: number;
  number: number;
  text: string;
  font_size: number;
  opacity: number;
  double_arrow: boolean;
}

export type LogoAnchor =
  | "top_left"
  | "top_center"
  | "top_right"
  | "center_left"
  | "center"
  | "center_right"
  | "bottom_left"
  | "bottom_center"
  | "bottom_right"
  | "custom"
  | "tile";

export type LogoBlendMode = "normal" | "multiply" | "screen" | "soft_light";

export interface LogoOverlayParams {
  enabled: boolean;
  logo_path: string;
  anchor: LogoAnchor | string;
  x: number;
  y: number;
  scale: number;
  opacity: number;
  rotation: number;
  margin: number;
  blend_mode: LogoBlendMode | string;
}

export interface BrandLogoItem {
  id: string;
  name: string;
  path: string;
  width: number;
  height: number;
}

export interface BatchRenameConfig {
  template: string;
  prefix: string;
  start_number: number;
  find_text: string;
  replace_text: string;
  case_mode: "keep" | "lower" | "upper";
}

export interface BatchFolderScanItem {
  path: string;
  filename: string;
  size_bytes: number;
}

export interface BatchFolderScanResult {
  folder_path: string;
  folder_name: string;
  total_count: number;
  files: BatchFolderScanItem[];
}

export interface FolderBatchPipelineRequest {
  source_paths: string[];
  folder_name: string;
  output_dir: string;
  auto_straighten: boolean;
  auto_crop_aspect: string | null;
  auto_enhance: boolean;
  develop_template: DevelopParams | null;
  preset_name: string;
  preset_amount: number;
  logo_overlay: LogoOverlayParams | null;
  rename: BatchRenameConfig;
  format: ExportFormat;
  quality: number;
  max_edge: number | null;
  upscale_2x: boolean;
  color_space: ExportColorSpace;
  strip_metadata: boolean;
  watermark_text: string | null;
}

export interface FolderBatchPipelineResult {
  total: number;
  succeeded: number;
  failed: number;
  output_dir: string;
  outputs: string[];
  errors: string[];
}

export interface DevelopParams {
  temperature: number;
  tint: number;
  exposure: number;
  contrast: number;
  highlights: number;
  shadows: number;
  whites: number;
  blacks: number;
  texture: number;
  clarity: number;
  dehaze: number;
  vibrance: number;
  saturation: number;
  black_and_white: boolean;
  bw_mix: HslChannels;
  tone_curve: ToneCurve;
  hsl: HslAdjustments;
  color_grading: ColorGrading;
  calibration: CameraCalibration;
  detail: DetailParams;
  effects: EffectsParams;
  crop: CropTransform;
  lut_id: string | null;
  lut_intensity: number;
  masks: LocalMask[];
  heal_spots: HealSpot[];
  linear_color_science?: boolean;
  point_colors?: PointColorSwatch[];
  lens_profile_name?: string | null;
  lens_blur?: OpticalLensBlurParams;
  portrait?: PortraitParams;
  film_lab?: FilmLabParams;
  effect_stack?: EffectLayer[];
  annotations?: AnnotationItem[];
  logo_overlay?: LogoOverlayParams;
}

export interface ExifMetadata {
  camera_make: string | null;
  camera_model: string | null;
  lens_model: string | null;
  focal_length: string | null;
  aperture: string | null;
  shutter_speed: string | null;
  iso: string | null;
  date_taken: string | null;
  width: number;
  height: number;
  file_size_bytes: number;
  format_label: string;
}

export interface CatalogPhoto {
  id: string;
  path: string;
  filename: string;
  width: number;
  height: number;
  file_size: number;
  format_label: string;
  rating: number;
  flag: "none" | "pick" | "reject";
  color_label: "none" | "red" | "yellow" | "green" | "blue" | "purple";
  edited: boolean;
  develop: DevelopParams;
  exif: ExifMetadata;
  imported_at: string;
  stack_id?: string | null;
  parent_photo_id?: string | null;
  copy_name?: string | null;
}

export interface CatalogCollection {
  id: string;
  name: string;
  kind: "manual" | "smart";
  query_json: string | null;
  photo_count: number;
  created_at: string;
}

export type ExportFormat =
  | "jpeg"
  | "png"
  | "png16"
  | "webp"
  | "tiff"
  | "tiff16"
  | "heic"
  | "avif"
  | "hdrjpeg";

export type ExportColorSpace = "srgb" | "display_p3" | "adobe_rgb" | "pro_photo_rgb";

export interface ExportOptions {
  format: ExportFormat;
  quality: number;
  max_edge: number | null;
  upscale_2x: boolean;
  color_space: ExportColorSpace;
  strip_metadata: boolean;
  watermark_text: string | null;
}

export interface PhotoPreset {
  id: string;
  name: string;
  category: string;
  description: string;
  tags: string[];
  source: string;
  favorite: boolean;
  params: DevelopParams;
}

export interface BuiltinLutInfo {
  id: string;
  name: string;
  category: string;
  description: string;
}

export interface LutTexturePayload {
  id: string;
  title: string;
  size: number;
  rgb_u8: number[];
  rgb_f32?: number[];
}

export interface PluginInfo {
  id: string;
  name: string;
  category: string;
  badge: string;
  description: string;
  requires_reference: boolean;
  supports_intensity: boolean;
  source: string;
}

export interface PluginApplyResult {
  plugin_id: string;
  plugin_name: string;
  params: DevelopParams;
  summary: string;
  upscale_2x_requested: boolean;
}

export interface HistogramData {
  r: number[];
  g: number[];
  b: number[];
  luma: number[];
  shadow_clip_pct: number;
  highlight_clip_pct: number;
}

export interface ImageAnalysis {
  width: number;
  height: number;
  mean_luma: number;
  contrast_std: number;
  p02_luma: number;
  p98_luma: number;
  dynamic_range: number;
  avg_saturation: number;
  color_cast_rb: number;
  color_cast_gm: number;
  sharpness_score: number;
  scene_tags: string[];
  diagnosis: string[];
  histogram: HistogramData;
}

export interface AiEditSuggestion {
  params: DevelopParams;
  explanation: string;
  matched_intents: string[];
  recommended_preset_ids: string[];
  provider: string;
}

export interface LlmConfig {
  endpoint_url: string;
  api_key: string;
  model: string;
  enabled: boolean;
  vision_enabled?: boolean;
  two_pass_critique?: boolean;
}

export interface StyleProfileSummary {
  id: string;
  name: string;
  sample_count: number;
  bw_ratio: number;
  preferred_lut_id: string | null;
  created_at: string;
}

export interface CullPhotoScore {
  photo_id: string | null;
  path: string;
  filename: string;
  quality_score: number;
  sharpness_score: number;
  eye_sharpness_score: number;
  face_count: number;
  blink_detected: boolean;
  exposure_score: number;
  dhash_hex: string;
  burst_group_id: number | null;
  is_burst_winner: boolean;
  recommended_flag: "pick" | "reject" | "none";
  recommended_rating: number;
  reasons: string[];
}

export interface CullBatchReport {
  total: number;
  picked: number;
  rejected: number;
  burst_groups: number;
  items: CullPhotoScore[];
}

export interface LrcatImportResult {
  catalog_path: string;
  total_rows: number;
  imported: number;
  missing_files: number;
  photos: CatalogPhoto[];
}

export interface LlmDiscoveryResult {
  reachable: boolean;
  models_url: string;
  models: string[];
  selected_model: string | null;
  error: string | null;
}

export interface LlmTestResult {
  ok: boolean;
  resolved_model: string;
  latency_ms: number;
  explanation: string;
  error: string | null;
}

export interface PhotoSnapshot {
  id: string;
  photo_id: string;
  name: string;
  develop: DevelopParams;
  created_at: string;
}

export interface LocalLutFile {
  id: string;
  name: string;
  path: string;
  source: string;
}

export interface LocalAdobeScanResult {
  presets: PhotoPreset[];
  luts: LocalLutFile[];
  scanned_roots: string[];
}

export interface McpLogEntry {
  id: number;
  action: string;
  summary: string;
  timestamp: string;
}

export interface McpHubInfo {
  bridge_url: string;
  mcp_binary_path: string;
  mcp_config_json: string;
  tools: Array<{ name: string; description: string; inputSchema: Record<string, unknown> }>;
  logs: McpLogEntry[];
}

export type MuseRemoteMcpPermission = "read_only" | "safe_control" | "full";

export interface MuseRemoteMcpStatus {
  slug: string;
  enabled: boolean;
  running: boolean;
  port: number;
  configured_port: number;
  env_port_override: boolean;
  listen_addr: string;
  permission: MuseRemoteMcpPermission;
  allowed_tool_count: number;
  total_tool_count: number;
  allowed_tools: string[];
  token_hint: string;
  token_storage: string;
  tailscale_host: string | null;
  local_mcp_url: string;
  muse_mcp_url: string;
  remote_url: string;
  serve_command: string;
  error: string | null;
}

export interface MuseRemoteMcpTokenResult {
  token: string;
  hint: string;
  storage: string;
  rotated: boolean;
}

export type StudioMode = "library" | "develop" | "plugins" | "ai-mcp";
export type CompareMode = "off" | "before" | "split-v" | "split-h";
export type CanvasBackdrop = "dark" | "gray" | "black" | "light";

export function defaultHslChannels(): HslChannels {
  return { red: 0, orange: 0, yellow: 0, green: 0, aqua: 0, blue: 0, purple: 0, magenta: 0 };
}

export function defaultDevelopParams(): DevelopParams {
  const linear = (): CurvePoint[] => [
    { x: 0, y: 0 },
    { x: 255, y: 255 },
  ];
  return {
    temperature: 0,
    tint: 0,
    exposure: 0,
    contrast: 0,
    highlights: 0,
    shadows: 0,
    whites: 0,
    blacks: 0,
    texture: 0,
    clarity: 0,
    dehaze: 0,
    vibrance: 0,
    saturation: 0,
    black_and_white: false,
    bw_mix: defaultHslChannels(),
    tone_curve: {
      highlights: 0,
      lights: 0,
      darks: 0,
      shadows: 0,
      rgb: linear(),
      red: linear(),
      green: linear(),
      blue: linear(),
    },
    hsl: {
      hue: defaultHslChannels(),
      saturation: defaultHslChannels(),
      luminance: defaultHslChannels(),
    },
    color_grading: {
      shadows: { hue: 0, saturation: 0, luminance: 0 },
      midtones: { hue: 0, saturation: 0, luminance: 0 },
      highlights: { hue: 0, saturation: 0, luminance: 0 },
      global: { hue: 0, saturation: 0, luminance: 0 },
      blending: 50,
      balance: 0,
    },
    calibration: {
      shadow_tint: 0,
      red_hue: 0,
      red_saturation: 0,
      green_hue: 0,
      green_saturation: 0,
      blue_hue: 0,
      blue_saturation: 0,
    },
    detail: {
      sharpen_amount: 0,
      sharpen_radius: 1.0,
      sharpen_detail: 25,
      sharpen_masking: 0,
      noise_luminance: 0,
      noise_color: 0,
      skin_smooth: 0,
      deband: 0,
    },
    effects: {
      vignette_amount: 0,
      vignette_midpoint: 50,
      vignette_roundness: 0,
      vignette_feather: 50,
      grain_amount: 0,
      grain_size: 25,
      grain_roughness: 50,
      halation: 0,
      orton_glow: 0,
      fade: 0,
      chromatic_fix: 0,
      lens_distortion: 0,
      lens_vignette: 0,
    },
    crop: {
      left: 0,
      top: 0,
      right: 1,
      bottom: 1,
      straighten: 0,
      rotate_90: 0,
      flip_horizontal: false,
      flip_vertical: false,
      perspective_v: 0,
      perspective_h: 0,
    },
    lut_id: null,
    lut_intensity: 100,
    masks: [],
    heal_spots: [],
    linear_color_science: false,
    point_colors: [],
    lens_profile_name: null,
    lens_blur: defaultOpticalLensBlur(),
    portrait: defaultPortraitParams(),
    film_lab: defaultFilmLabParams(),
    effect_stack: [],
    annotations: [],
    logo_overlay: defaultLogoOverlayParams(),
  };
}

export function defaultLogoOverlayParams(): LogoOverlayParams {
  return {
    enabled: false,
    logo_path: "",
    anchor: "bottom_right",
    x: 0.86,
    y: 0.88,
    scale: 16,
    opacity: 85,
    rotation: 0,
    margin: 3.5,
    blend_mode: "normal",
  };
}

export function defaultFilmLabParams(): FilmLabParams {
  return {
    enabled: false,
    cmy_cyan: 0,
    cmy_magenta: 0,
    cmy_yellow: 0,
    print_density: 0,
    film_compression: 0,
    optical_bloom: 0,
    rgb_silver_grain: 0,
  };
}

export function defaultOpticalLensBlur(): OpticalLensBlurParams {
  return {
    enabled: false,
    blur_amount: 0,
    focal_distance: 0.15,
    blade_count: 7,
    cats_eye: 25,
    specular_bloom: 35,
    depth_mask_rle_b64: "",
    depth_mask_w: 0,
    depth_mask_h: 0,
  };
}

export function defaultPortraitParams(): PortraitParams {
  return {
    skin_smooth_low: 0,
    skin_texture_keep: 75,
    blemish_remove: 0,
    dark_circle_remove: 0,
    skin_tone_even: 0,
    shine_remove: 0,
    teeth_whiten: 0,
    eye_enhance: 0,
    face_boxes: [],
  };
}

export function scaleDevelopParams(src: DevelopParams, amountPercent: number): DevelopParams {
  const f = Math.max(0, Math.min(2, amountPercent / 100));
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
  const scHsl = (c: HslChannels): HslChannels => ({
    red: clamp(c.red * f, -100, 100),
    orange: clamp(c.orange * f, -100, 100),
    yellow: clamp(c.yellow * f, -100, 100),
    green: clamp(c.green * f, -100, 100),
    aqua: clamp(c.aqua * f, -100, 100),
    blue: clamp(c.blue * f, -100, 100),
    purple: clamp(c.purple * f, -100, 100),
    magenta: clamp(c.magenta * f, -100, 100),
  });
  const scCurve = (pts: CurvePoint[]): CurvePoint[] =>
    pts.map((p) => ({ x: p.x, y: clamp(p.x + (p.y - p.x) * f, 0, 255) }));
  const scWheel = (w: ColorWheel): ColorWheel => ({
    hue: w.hue,
    saturation: clamp(w.saturation * f, 0, 100),
    luminance: clamp(w.luminance * f, -100, 100),
  });

  return {
    ...src,
    temperature: clamp(src.temperature * f, -100, 100),
    tint: clamp(src.tint * f, -100, 100),
    exposure: clamp(src.exposure * f, -5, 5),
    contrast: clamp(src.contrast * f, -100, 100),
    highlights: clamp(src.highlights * f, -100, 100),
    shadows: clamp(src.shadows * f, -100, 100),
    whites: clamp(src.whites * f, -100, 100),
    blacks: clamp(src.blacks * f, -100, 100),
    texture: clamp(src.texture * f, -100, 100),
    clarity: clamp(src.clarity * f, -100, 100),
    dehaze: clamp(src.dehaze * f, -100, 100),
    vibrance: clamp(src.vibrance * f, -100, 100),
    saturation: clamp(src.saturation * f, -100, 100),
    black_and_white: src.black_and_white && f > 0.01,
    bw_mix: scHsl(src.bw_mix),
    tone_curve: {
      highlights: clamp(src.tone_curve.highlights * f, -100, 100),
      lights: clamp(src.tone_curve.lights * f, -100, 100),
      darks: clamp(src.tone_curve.darks * f, -100, 100),
      shadows: clamp(src.tone_curve.shadows * f, -100, 100),
      rgb: scCurve(src.tone_curve.rgb),
      red: scCurve(src.tone_curve.red),
      green: scCurve(src.tone_curve.green),
      blue: scCurve(src.tone_curve.blue),
    },
    hsl: {
      hue: scHsl(src.hsl.hue),
      saturation: scHsl(src.hsl.saturation),
      luminance: scHsl(src.hsl.luminance),
    },
    color_grading: {
      ...src.color_grading,
      shadows: scWheel(src.color_grading.shadows),
      midtones: scWheel(src.color_grading.midtones),
      highlights: scWheel(src.color_grading.highlights),
      global: scWheel(src.color_grading.global),
    },
    calibration: {
      shadow_tint: clamp(src.calibration.shadow_tint * f, -100, 100),
      red_hue: clamp(src.calibration.red_hue * f, -100, 100),
      red_saturation: clamp(src.calibration.red_saturation * f, -100, 100),
      green_hue: clamp(src.calibration.green_hue * f, -100, 100),
      green_saturation: clamp(src.calibration.green_saturation * f, -100, 100),
      blue_hue: clamp(src.calibration.blue_hue * f, -100, 100),
      blue_saturation: clamp(src.calibration.blue_saturation * f, -100, 100),
    },
    detail: {
      ...src.detail,
      sharpen_amount: clamp(src.detail.sharpen_amount * f, 0, 150),
      noise_luminance: clamp(src.detail.noise_luminance * f, 0, 100),
      noise_color: clamp(src.detail.noise_color * f, 0, 100),
      skin_smooth: clamp(src.detail.skin_smooth * f, 0, 100),
      deband: clamp((src.detail.deband ?? 0) * f, 0, 100),
    },
    effects: {
      ...src.effects,
      vignette_amount: clamp(src.effects.vignette_amount * f, -100, 100),
      grain_amount: clamp(src.effects.grain_amount * f, 0, 100),
      halation: clamp(src.effects.halation * f, 0, 100),
      orton_glow: clamp(src.effects.orton_glow * f, 0, 100),
      fade: clamp(src.effects.fade * f, 0, 100),
      chromatic_fix: clamp(src.effects.chromatic_fix * f, 0, 100),
      lens_distortion: src.effects.lens_distortion ?? 0,
      lens_vignette: clamp((src.effects.lens_vignette ?? 0) * f, -100, 100),
    },
    lut_intensity: clamp(src.lut_intensity * f, 0, 100),
    masks: src.masks.map((m) => ({ ...m, opacity: clamp(m.opacity * f, 0, 100) })),
    heal_spots: src.heal_spots ? [...src.heal_spots] : [],
    linear_color_science: src.linear_color_science ?? false,
    point_colors: (src.point_colors ?? []).map((sw) => ({
      ...sw,
      hue_shift: clamp(sw.hue_shift * f, -100, 100),
      sat_shift: clamp(sw.sat_shift * f, -100, 100),
      lum_shift: clamp(sw.lum_shift * f, -100, 100),
    })),
    lens_profile_name: src.lens_profile_name ?? null,
    lens_blur: src.lens_blur
      ? { ...src.lens_blur, blur_amount: clamp(src.lens_blur.blur_amount * f, 0, 100) }
      : defaultOpticalLensBlur(),
    portrait: src.portrait
      ? {
          ...src.portrait,
          skin_smooth_low: clamp(src.portrait.skin_smooth_low * f, 0, 100),
          blemish_remove: clamp(src.portrait.blemish_remove * f, 0, 100),
          dark_circle_remove: clamp(src.portrait.dark_circle_remove * f, 0, 100),
          skin_tone_even: clamp(src.portrait.skin_tone_even * f, 0, 100),
          shine_remove: clamp(src.portrait.shine_remove * f, 0, 100),
          teeth_whiten: clamp(src.portrait.teeth_whiten * f, 0, 100),
          eye_enhance: clamp(src.portrait.eye_enhance * f, 0, 100),
        }
      : defaultPortraitParams(),
    film_lab: src.film_lab
      ? {
          enabled: src.film_lab.enabled && f > 0.01,
          cmy_cyan: clamp(src.film_lab.cmy_cyan * f, -100, 100),
          cmy_magenta: clamp(src.film_lab.cmy_magenta * f, -100, 100),
          cmy_yellow: clamp(src.film_lab.cmy_yellow * f, -100, 100),
          print_density: clamp(src.film_lab.print_density * f, -100, 100),
          film_compression: clamp(src.film_lab.film_compression * f, 0, 100),
          optical_bloom: clamp(src.film_lab.optical_bloom * f, 0, 100),
          rgb_silver_grain: clamp(src.film_lab.rgb_silver_grain * f, 0, 100),
        }
      : defaultFilmLabParams(),
    effect_stack: (src.effect_stack ?? []).map((layer) => ({
      ...layer,
      opacity: clamp(layer.opacity * f, 0, 100),
    })),
    annotations: src.annotations ? [...src.annotations] : [],
    logo_overlay: src.logo_overlay ? { ...src.logo_overlay } : defaultLogoOverlayParams(),
  };
}
