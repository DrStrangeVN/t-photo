// language: TypeScript, file: src/engine/webglPipeline.ts, target: WebGL2 Multi-Pass FBO GPU Develop Engine (Full Stage 1-5 Parity)
import type {
  BrushStroke,
  CompareMode,
  CropTransform,
  CurvePoint,
  DevelopParams,
  EffectBlendMode,
  LocalMask,
  LutTexturePayload,
  PortraitParams,
  ScopeFrame,
  SoftProofMode,
  ToneCurve,
} from "../types/photo";

const MASK_BATCH_SIZE = 8;

const VERT_SRC = `#version 300 es
precision highp float;
const vec2 POS[4] = vec2[4](
  vec2(-1.0, -1.0),
  vec2( 1.0, -1.0),
  vec2(-1.0,  1.0),
  vec2( 1.0,  1.0)
);
out vec2 v_uv;      // Top-left (0,0) -> Bottom-right (1,1), matches HTML image & Rust coords
out vec2 v_fboUv;   // Bottom-left (0,0) -> Top-right (1,1), matches WebGL FBO texture storage
void main() {
  vec2 p = POS[gl_VertexID];
  v_uv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
  v_fboUv = p * 0.5 + 0.5;
  gl_Position = vec4(p, 0.0, 1.0);
}
`;

// Shared GLSL helpers for geometry + unlimited masks + color space
const SHARED_GLSL = `
float luma(vec3 c) {
  return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

vec3 rgb2hsl(vec3 c) {
  float mx = max(max(c.r, c.g), c.b);
  float mn = min(min(c.r, c.g), c.b);
  float l = 0.5 * (mx + mn);
  float d = mx - mn;
  if (d < 1e-5) return vec3(0.0, 0.0, l);
  float s = l > 0.5 ? d / max(2.0 - mx - mn, 1e-5) : d / max(mx + mn, 1e-5);
  float h = 0.0;
  if (mx == c.r) h = (c.g - c.b) / d + (c.g < c.b ? 6.0 : 0.0);
  else if (mx == c.g) h = (c.b - c.r) / d + 2.0;
  else h = (c.r - c.g) / d + 4.0;
  return vec3(mod(h * 60.0, 360.0), clamp(s, 0.0, 1.0), clamp(l, 0.0, 1.0));
}

float hue2rgb(float p, float q, float t) {
  if (t < 0.0) t += 1.0;
  if (t > 1.0) t -= 1.0;
  if (t < 1.0 / 6.0) return p + (q - p) * 6.0 * t;
  if (t < 0.5) return q;
  if (t < 2.0 / 3.0) return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
  return p;
}

vec3 hsl2rgb(vec3 hsl) {
  float h = mod(hsl.x, 360.0) / 360.0;
  float s = hsl.y;
  float l = hsl.z;
  if (s <= 1e-5) return vec3(l);
  float q = l < 0.5 ? l * (1.0 + s) : l + s - l * s;
  float p = 2.0 * l - q;
  return clamp(vec3(
    hue2rgb(p, q, h + 1.0 / 3.0),
    hue2rgb(p, q, h),
    hue2rgb(p, q, h - 1.0 / 3.0)
  ), 0.0, 1.0);
}

vec2 mapUvShared(vec2 uv, vec4 cropRect, vec4 geom, int rot90, int flipH, int flipV, float rotAspect) {
  vec2 c = mix(cropRect.xy, cropRect.zw, uv);
  vec2 n = c * 2.0 - 1.0;
  float pv = geom.y / 100.0 * 0.25;
  float ph = geom.z / 100.0 * 0.25;
  n.x /= max(1.0 + n.y * pv, 0.35);
  n.y /= max(1.0 + n.x * ph, 0.35);

  float rad = -geom.x;
  if (abs(rad) > 1e-4) {
    float zoom = 1.0 + sin(abs(rad)) * 0.45;
    float cs = cos(rad);
    float sn = sin(rad);
    // Aspect-corrected pixel-space rotation matching Rust pipeline::apply_geometry identically (zero shear!)
    vec2 p = vec2(n.x * rotAspect, n.y) / zoom;
    vec2 pr = vec2(p.x * cs - p.y * sn, p.x * sn + p.y * cs);
    n = vec2(pr.x / max(rotAspect, 1e-4), pr.y);
  }

  float kDist = (geom.w / 100.0) * 0.28;
  if (abs(kDist) > 1e-4) {
    float r2 = dot(n, n);
    float scale = 1.0 + kDist * r2 + kDist * 0.25 * r2 * r2;
    float distZoom = kDist < 0.0 ? (1.0 + abs(kDist) * 0.45) : 1.0;
    n = (n / distZoom) * scale;
  }

  vec2 mapped = n * 0.5 + 0.5;
  if (flipH == 1) mapped.x = 1.0 - mapped.x;
  if (flipV == 1) mapped.y = 1.0 - mapped.y;
  int r90 = ((rot90 % 4) + 4) % 4;
  if (r90 == 1) mapped = vec2(mapped.y, 1.0 - mapped.x);
  else if (r90 == 2) mapped = vec2(1.0 - mapped.x, 1.0 - mapped.y);
  else if (r90 == 3) mapped = vec2(1.0 - mapped.y, mapped.x);
  return mapped;
}

float evalMaskWeightShared(int idx, vec2 uv, vec3 col, vec4 maskMeta[${MASK_BATCH_SIZE}], vec4 maskGeom[${MASK_BATCH_SIZE}]) {
  int kind = int(maskMeta[idx].x + 0.5);
  vec4 g = maskGeom[idx];
  float raw = 0.0;
  if (kind == 0) {
    vec2 v = g.zw - g.xy;
    float l2 = max(dot(v, v), 1e-5);
    float t = clamp(1.0 - dot(uv - g.xy, v) / l2, 0.0, 1.0);
    raw = t * t * (3.0 - 2.0 * t);
  } else if (kind == 1) {
    vec2 d = (uv - g.xy) / max(g.zw, vec2(0.01));
    float dist = length(d);
    float f = clamp(maskMeta[idx].w / 100.0, 0.02, 1.0);
    float w = clamp(1.0 - (dist - (1.0 - f)) / max(f, 0.01), 0.0, 1.0);
    raw = w * w * (3.0 - 2.0 * w);
  } else if (kind == 2) {
    float l = luma(col);
    float sm = clamp(g.z, 0.02, 0.5);
    raw = clamp((l - (g.x - sm)) / sm, 0.0, 1.0) * clamp(((g.y + sm) - l) / sm, 0.0, 1.0);
  } else if (kind == 3) {
    vec3 h = rgb2hsl(col);
    float d = abs(h.x - g.x);
    d = min(d, 360.0 - d);
    float hw = clamp(1.0 - d / max(g.y, 5.0), 0.0, 1.0);
    float sw = clamp((h.y - g.z) / 0.15 + 1.0, 0.0, 1.0);
    raw = hw * sw;
  } else if (kind == 4) {
    float l = luma(col);
    float f = clamp(g.y / 100.0, 0.05, 0.6);
    float vert = clamp((g.x + f - uv.y) / (2.0 * f), 0.0, 1.0);
    float skyTone = clamp((col.b - col.r * 0.55) * 1.4 + l * 0.65, 0.0, 1.0);
    raw = clamp(vert * skyTone, 0.0, 1.0);
  } else {
    vec2 d = (uv - g.xy) / max(vec2(g.z, g.z * 1.2), vec2(0.05));
    float dist = length(d);
    float f = clamp(g.w / 100.0, 0.05, 1.0);
    float w = clamp(1.0 - (dist - (1.0 - f)) / f, 0.0, 1.0);
    raw = w * w * (3.0 - 2.0 * w);
  }
  if (maskMeta[idx].y > 0.5) raw = 1.0 - raw;
  return raw * clamp(maskMeta[idx].z / 100.0, 0.0, 1.0);
}
`;

// STAGE 1a: Geometry + Spot Healing + Global Color Grade (Tone Curve, HSL, Grading, Calibration, 3D LUT)
const BASE_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler3D;
in vec2 v_uv;
out vec4 outColor;

uniform sampler2D u_image;
uniform sampler2D u_curveLut; // 256x1 RGBA16F
uniform sampler3D u_lut3d;    // RGB16F or RGB8 3D LUT
uniform float u_hasLut;
uniform float u_lutSize;
uniform float u_lutIntensity;

uniform vec4 u_cropRect;
uniform vec4 u_effectCropRect;
uniform float u_inCropMode;
uniform vec4 u_geom;
uniform int u_rot90;
uniform int u_flipH;
uniform int u_flipV;
uniform float u_rotAspect;

uniform vec4 u_basic1;        // temperature, tint, exposure, contrast
uniform vec4 u_basic2;        // highlights, shadows, whites, blacks
uniform vec4 u_presence;      // texture, clarity, dehaze, vibrance
uniform vec4 u_satBw;         // saturation, bwFlag, fade, 0

uniform float u_hslHue[8];
uniform float u_hslSat[8];
uniform float u_hslLum[8];
uniform float u_bwMix[8];

uniform vec4 u_cgShadows;     // hue, sat, lum, blending
uniform vec4 u_cgMidtones;    // hue, sat, lum, balance
uniform vec4 u_cgHighlights;  // hue, sat, lum, 0
uniform vec4 u_cgGlobal;      // hue, sat, lum, 0

uniform vec4 u_cal1;          // shadowTint, redHue, redSat, greenHue
uniform vec4 u_cal2;          // greenSat, blueHue, blueSat, lensVignette

uniform int u_pointCount;
uniform vec4 u_pointSrc[8];   // src_hue, src_sat, src_lum, range
uniform vec4 u_pointShift[8]; // hue_shift, sat_shift, lum_shift, 0
uniform vec4 u_pointRange[8]; // hue_range, sat_range, lum_range, 0

uniform int u_healCount;
uniform float u_outAspect;
uniform vec4 u_healPos[64];  // x, y, source_x, source_y
uniform vec4 u_healMeta[64]; // radius, feather, opacity, heal_mode (>0.5 heal, <=0.5 clone)

${SHARED_GLSL}

vec3 wheelTint(vec4 w) {
  if (w.y <= 1e-4) return vec3(0.0);
  vec3 tintRgb = hsl2rgb(vec3(w.x, 1.0, 0.5));
  return (tintRgb - 0.5) * (w.y / 100.0) * 0.32;
}

float srgbToLinear1(float c) {
  float x = clamp(c, 0.0, 1.0);
  return x <= 0.04045 ? (x / 12.92) : pow((x + 0.055) / 1.055, 2.4);
}

float linearToSrgb1(float c) {
  float x = clamp(c, 0.0, 1.0);
  return x <= 0.0031308 ? (x * 12.92) : (1.055 * pow(x, 1.0 / 2.4) - 0.055);
}

vec3 srgbToLinear(vec3 c) {
  return vec3(srgbToLinear1(c.r), srgbToLinear1(c.g), srgbToLinear1(c.b));
}

vec3 linearToSrgb(vec3 c) {
  return vec3(linearToSrgb1(c.r), linearToSrgb1(c.g), linearToSrgb1(c.b));
}

vec3 applyCat16Wb(vec3 lin, float tempPct, float tintPct) {
  if (abs(tempPct) <= 1e-4 && abs(tintPct) <= 1e-4) return lin;
  float t = tempPct / 100.0;
  float g = tintPct / 100.0;
  float l = 0.3139902 * lin.r + 0.6395129 * lin.g + 0.0464975 * lin.b;
  float m = 0.1553724 * lin.r + 0.7578945 * lin.g + 0.0867014 * lin.b;
  float s = 0.0177524 * lin.r + 0.1094421 * lin.g + 0.8725692 * lin.b;
  float l2 = l * exp2(t * 0.42 + g * 0.16);
  float m2 = m * exp2(-g * 0.24);
  float s2 = s * exp2(-t * 0.68 + g * 0.14);
  return max(vec3(
    5.4722120 * l2 - 4.6419601 * m2 + 0.1696371 * s2,
   -1.1252419 * l2 + 2.2931709 * m2 - 0.1678952 * s2,
    0.0298016 * l2 - 0.1931807 * m2 + 1.1636479 * s2
  ), 0.0);
}

vec3 agxHighlightShoulder(vec3 lin) {
  float peak = max(max(lin.r, lin.g), lin.b);
  if (peak <= 0.78) return max(lin, 0.0);
  float over = peak - 0.78;
  float cPeak = 0.78 + over / (1.0 + over * 4.5454545);
  vec3 c1 = max(lin * (cPeak / max(peak, 1e-6)), 0.0);
  float desat = clamp(over / (over + 1.35), 0.0, 0.55);
  float l = luma(c1);
  return mix(c1, vec3(l), desat);
}

vec3 applyPointColors(vec3 c) {
  for (int i = 0; i < 8; i++) {
    if (i >= u_pointCount) break;
    vec4 src = u_pointSrc[i];
    vec4 sh = u_pointShift[i];
    vec4 rng = u_pointRange[i];
    if (abs(sh.x) < 1e-4 && abs(sh.y) < 1e-4 && abs(sh.z) < 1e-4) continue;
    vec3 hsl = rgb2hsl(c);
    float master = clamp(src.w / 50.0, 0.15, 2.5);
    float hRad = max((12.0 + (rng.x / 100.0) * 58.0) * master, 4.0);
    float sRad = max((0.10 + (rng.y / 100.0) * 0.55) * master, 0.05);
    float lRad = max((0.12 + (rng.z / 100.0) * 0.60) * master, 0.05);
    float dh0 = abs(hsl.x - src.x);
    dh0 = min(dh0, 360.0 - dh0);
    float dh = dh0 / hRad;
    float ds = abs(hsl.y - src.y) / sRad;
    float dl = abs(hsl.z - src.z) / lRad;
    float d3 = sqrt(dh * dh + ds * ds * 0.75 + dl * dl * 0.55);
    if (d3 >= 1.0) continue;
    float wRaw = clamp(1.0 - d3, 0.0, 1.0);
    float w = wRaw * wRaw * (3.0 - 2.0 * wRaw);
    float eff = w * clamp(hsl.y / 0.06, 0.0, 1.0);
    float nh = mod(hsl.x + (sh.x / 100.0) * 60.0 * eff, 360.0);
    float ns = sh.y >= 0.0
      ? hsl.y + (1.0 - hsl.y) * sqrt(hsl.y) * (sh.y / 100.0) * 0.9 * eff
      : hsl.y * (1.0 + (sh.y / 100.0) * eff);
    float nl = hsl.z + (sh.z / 100.0) * 0.34 * eff * (1.0 - pow(abs(2.0 * hsl.z - 1.0), 2.0));
    c = hsl2rgb(vec3(nh, clamp(ns, 0.0, 1.0), clamp(nl, 0.0, 1.0)));
  }
  return c;
}

// 6-tetrahedra Tetrahedral 3D LUT interpolation matching Rust Lut3D::sample bit-for-bit!
vec3 sampleLutTetrahedral(vec3 col, float sz) {
  int n = int(sz + 0.5);
  float maxIdx = float(n - 1);
  vec3 pos = clamp(col, 0.0, 1.0) * maxIdx;
  ivec3 i0 = clamp(ivec3(floor(pos)), ivec3(0), ivec3(n - 1));
  ivec3 i1 = min(i0 + ivec3(1), ivec3(n - 1));
  vec3 f = pos - vec3(i0);
  vec3 c000 = texelFetch(u_lut3d, i0, 0).rgb;
  vec3 c111 = texelFetch(u_lut3d, i1, 0).rgb;
  vec3 ca, cb;
  float wa, wb, wc;
  if (f.r >= f.g) {
    if (f.g >= f.b) {
      ca = texelFetch(u_lut3d, ivec3(i1.r, i0.g, i0.b), 0).rgb;
      cb = texelFetch(u_lut3d, ivec3(i1.r, i1.g, i0.b), 0).rgb;
      wa = f.r - f.g; wb = f.g - f.b; wc = f.b;
    } else if (f.r >= f.b) {
      ca = texelFetch(u_lut3d, ivec3(i1.r, i0.g, i0.b), 0).rgb;
      cb = texelFetch(u_lut3d, ivec3(i1.r, i0.g, i1.b), 0).rgb;
      wa = f.r - f.b; wb = f.b - f.g; wc = f.g;
    } else {
      ca = texelFetch(u_lut3d, ivec3(i0.r, i0.g, i1.b), 0).rgb;
      cb = texelFetch(u_lut3d, ivec3(i1.r, i0.g, i1.b), 0).rgb;
      wa = f.b - f.r; wb = f.r - f.g; wc = f.g;
    }
  } else if (f.b > f.g) {
    ca = texelFetch(u_lut3d, ivec3(i0.r, i0.g, i1.b), 0).rgb;
    cb = texelFetch(u_lut3d, ivec3(i0.r, i1.g, i1.b), 0).rgb;
    wa = f.b - f.g; wb = f.g - f.r; wc = f.r;
  } else if (f.b > f.r) {
    ca = texelFetch(u_lut3d, ivec3(i0.r, i1.g, i0.b), 0).rgb;
    cb = texelFetch(u_lut3d, ivec3(i0.r, i1.g, i1.b), 0).rgb;
    wa = f.g - f.b; wb = f.b - f.r; wc = f.r;
  } else {
    ca = texelFetch(u_lut3d, ivec3(i0.r, i1.g, i0.b), 0).rgb;
    cb = texelFetch(u_lut3d, ivec3(i1.r, i1.g, i0.b), 0).rgb;
    wa = f.g - f.r; wb = f.r - f.b; wc = f.b;
  }
  float w0 = 1.0 - (wa + wb + wc);
  return c000 * w0 + ca * wa + cb * wb + c111 * wc;
}

vec3 gradeColor(vec3 col) {
  vec3 c = col;

  // 1 & 2. White Balance + Exposure (Linear CAT16 + AgX OR classic sRGB PV11)
  if (u_satBw.w > 0.5) {
    vec3 lin = srgbToLinear(c);
    lin = applyCat16Wb(lin, u_basic1.x, u_basic1.y);
    if (abs(u_basic1.z) > 1e-4) {
      lin *= exp2(u_basic1.z);
    }
    lin = agxHighlightShoulder(lin);
    c = linearToSrgb(lin);
  } else {
    float temp = u_basic1.x / 100.0;
    float tint = u_basic1.y / 100.0;
    c.r *= 1.0 + temp * 0.28 + tint * 0.08;
    c.g *= 1.0 - tint * 0.16;
    c.b *= 1.0 - temp * 0.28 + tint * 0.08;

    float expv = u_basic1.z;
    if (abs(expv) > 1e-4) {
      c *= exp2(expv);
      if (expv > 0.0) {
        vec3 over = max(c - 0.88, 0.0);
        c = min(c, 0.88) + over / (1.0 + over * 1.45);
      }
    }
  }
  c = clamp(c, 0.0, 1.0);

  // 3. Highlights / Shadows / Whites / Blacks
  float l = luma(c);
  float delta = (u_basic2.y / 100.0) * 0.34 * pow(1.0 - l, 2.4)
              + (u_basic2.x / 100.0) * 0.34 * pow(l, 2.2)
              + (u_basic2.w / 100.0) * 0.24 * pow(1.0 - l, 4.5)
              + (u_basic2.z / 100.0) * 0.24 * pow(l, 3.8);
  c = clamp(c + delta, 0.0, 1.0);

  // 4. Contrast
  float con = u_basic1.w / 100.0;
  if (abs(con) > 1e-4) {
    float f = con >= 0.0 ? (1.0 + con * 0.72) : (1.0 + con * 0.55);
    vec3 centered = (c - 0.5) * f + 0.5;
    vec3 sc = c - sin(6.2831853 * c) / 6.2831853;
    c = clamp(centered * 0.8 + (c + (sc - c) * con * 0.45) * 0.2, 0.0, 1.0);
  }

  // 5. Dehaze
  float dh = u_presence.z / 100.0;
  if (abs(dh) > 1e-4) {
    float mn = min(min(c.r, c.g), c.b);
    if (dh > 0.0) {
      float t = clamp(1.0 - dh * 0.52 * (mn / 0.92), 0.28, 1.0);
      c = clamp((c - 0.92 * (1.0 - t)) / t, 0.0, 1.0);
      float lc = luma(c);
      c = clamp(mix(vec3(lc), c, 1.0 + dh * 0.24), 0.0, 1.0);
    } else {
      float mist = -dh * 0.35;
      c = clamp(c * (1.0 - mist) + vec3(0.88, 0.90, 0.94) * mist, 0.0, 1.0);
    }
  }

  // 6. Camera Calibration
  float rh = u_cal1.y / 100.0 * 0.22;
  float gh = u_cal1.w / 100.0 * 0.22;
  float bh = u_cal2.y / 100.0 * 0.24;
  if (abs(rh) > 1e-4 || abs(gh) > 1e-4 || abs(bh) > 1e-4 ||
      abs(u_cal1.z) > 1e-4 || abs(u_cal2.x) > 1e-4 || abs(u_cal2.z) > 1e-4 || abs(u_cal1.x) > 1e-4) {
    vec3 cal = vec3(
      c.r + c.g * (-gh * 0.55) + c.b * (bh * 0.65),
      c.g + c.r * (rh * 0.72) + c.b * (-bh * 0.48),
      c.b + c.r * (-rh * 0.35) + c.g * (gh * 0.65)
    );
    float lc = luma(cal);
    vec3 cw = max(c - vec3(lc), 0.0);
    float tw = max(cw.r + cw.g + cw.b, 1e-5);
    float sm = (cw.r * (1.0 + u_cal1.z / 100.0 * 0.45)
              + cw.g * (1.0 + u_cal2.x / 100.0 * 0.45)
              + cw.b * (1.0 + u_cal2.z / 100.0 * 0.45)) / tw;
    cal = vec3(lc) + (cal - vec3(lc)) * sm;
    float shw = clamp(1.0 - lc * 2.0, 0.0, 1.0);
    float st = (u_cal1.x / 100.0) * 0.08 * shw;
    cal += vec3(st * 0.5, -st, st * 0.5);
    c = clamp(cal, 0.0, 1.0);
  }

  // 7. Tone Curve LUT (RGBA16F, exact texel-center coordinate matching Rust 256-entry LUT!)
  vec3 cm = vec3(
    texture(u_curveLut, vec2((c.r * 255.0 + 0.5) / 256.0, 0.5)).a,
    texture(u_curveLut, vec2((c.g * 255.0 + 0.5) / 256.0, 0.5)).a,
    texture(u_curveLut, vec2((c.b * 255.0 + 0.5) / 256.0, 0.5)).a
  );
  c = vec3(
    texture(u_curveLut, vec2((cm.r * 255.0 + 0.5) / 256.0, 0.5)).r,
    texture(u_curveLut, vec2((cm.g * 255.0 + 0.5) / 256.0, 0.5)).g,
    texture(u_curveLut, vec2((cm.b * 255.0 + 0.5) / 256.0, 0.5)).b
  );

  // 8. 8-Channel HSL
  vec3 hsl = rgb2hsl(c);
  if (hsl.y > 0.01) {
    const float CENTERS[8] = float[8](0.0, 30.0, 60.0, 120.0, 180.0, 235.0, 280.0, 325.0);
    const float WIDTHS[8]  = float[8](32.0, 30.0, 42.0, 58.0, 52.0, 50.0, 45.0, 40.0);
    float dh2 = 0.0, ds2 = 0.0, dl2 = 0.0, wsum = 0.0;
    for (int i = 0; i < 8; i++) {
      float dist = abs(hsl.x - CENTERS[i]);
      dist = min(dist, 360.0 - dist);
      float w = clamp(1.0 - dist / WIDTHS[i], 0.0, 1.0);
      float ws = w * w * (3.0 - 2.0 * w);
      dh2 += u_hslHue[i] * ws;
      ds2 += u_hslSat[i] * ws;
      dl2 += u_hslLum[i] * ws;
      wsum += ws;
    }
    if (wsum > 1.0) { dh2 /= wsum; ds2 /= wsum; dl2 /= wsum; }
    float cmask = clamp(hsl.y / 0.12, 0.0, 1.0);
    float nh = mod(hsl.x + (dh2 / 100.0) * 32.0 * cmask, 360.0);
    float ns = ds2 >= 0.0
      ? hsl.y + (1.0 - hsl.y) * sqrt(hsl.y) * (ds2 / 100.0) * 0.85
      : hsl.y * (1.0 + ds2 / 100.0);
    float nl = hsl.z + (dl2 / 100.0) * 0.28 * cmask * (1.0 - pow(abs(2.0 * hsl.z - 1.0), 2.0));
    c = hsl2rgb(vec3(nh, clamp(ns, 0.0, 1.0), clamp(nl, 0.0, 1.0)));
  }

  // 8b. Point Color (targeted 3D HSL swatches)
  if (u_pointCount > 0) {
    c = applyPointColors(c);
  }

  // 9. Vibrance & Saturation
  float vib = u_presence.w / 100.0;
  if (abs(vib) > 1e-4) {
    float mx = max(max(c.r, c.g), c.b);
    float mn = min(min(c.r, c.g), c.b);
    float sat = mx - mn;
    float lc = luma(c);
    float skinGuard = (c.r > c.g && c.g > c.b) ? (1.0 - clamp(c.r - c.b, 0.0, 0.6) * 0.65) : 1.0;
    float amt = vib * pow(1.0 - sat, 1.2) * skinGuard * 0.85;
    c = clamp(mix(vec3(lc), c, 1.0 + amt), 0.0, 1.0);
  }
  if (abs(u_satBw.x) > 1e-4) {
    float lc = luma(c);
    c = clamp(mix(vec3(lc), c, 1.0 + u_satBw.x / 100.0), 0.0, 1.0);
  }

  // 10. 3-Way + Global Color Grading
  float lg = luma(c);
  float pivot = clamp(0.5 - (u_cgMidtones.w / 100.0) * 0.25, 0.15, 0.85);
  float width = 0.18 + clamp(u_cgShadows.w / 100.0, 0.05, 1.0) * 0.42;
  float wsh = clamp((pivot - lg) / width + 0.5, 0.0, 1.0);
  float whi = clamp((lg - pivot) / width + 0.5, 0.0, 1.0);
  float wmid = pow(1.0 - clamp(abs(2.0 * (lg - pivot)), 0.0, 1.0), 1.3);
  float lumShift = (u_cgShadows.z / 100.0) * 0.16 * wsh
                 + (u_cgMidtones.z / 100.0) * 0.14 * wmid
                 + (u_cgHighlights.z / 100.0) * 0.16 * whi
                 + (u_cgGlobal.z / 100.0) * 0.18;
  c = clamp(c + wheelTint(u_cgShadows) * wsh + wheelTint(u_cgMidtones) * wmid + wheelTint(u_cgHighlights) * whi + wheelTint(u_cgGlobal) + lumShift, 0.0, 1.0);

  // 11. Matte Fade
  if (u_satBw.z > 1e-4) {
    float lift = (u_satBw.z / 100.0) * 0.14;
    c = lift + c * (1.0 - lift * 0.75);
  }

  // 12. Black & White 8-Channel Mixer
  if (u_satBw.y > 0.5) {
    vec3 bwhsl = rgb2hsl(c);
    float bl = luma(c);
    const float CENTERS[8] = float[8](0.0, 30.0, 60.0, 120.0, 180.0, 235.0, 280.0, 325.0);
    float bonus = 0.0;
    for (int i = 0; i < 8; i++) {
      float d = abs(bwhsl.x - CENTERS[i]);
      d = min(d, 360.0 - d);
      float w = max(1.0 - d / 55.0, 0.0);
      bonus += (u_bwMix[i] / 100.0) * w * bwhsl.y * 0.35;
    }
    c = vec3(clamp(bl + bonus, 0.0, 1.0));
  }

  // 13. 3D LUT Blending with 6-tetrahedra Tetrahedral interpolation (matches Rust Lut3D::sample!)
  if (u_hasLut > 0.5 && u_lutIntensity > 1e-4) {
    float sz = max(u_lutSize, 2.0);
    vec3 lutCol = sampleLutTetrahedral(c, sz);
    c = mix(c, lutCol, clamp(u_lutIntensity / 100.0, 0.0, 1.0));
  }

  return clamp(c, 0.0, 1.0);
}

vec3 sampleMappedSource(vec2 postUv) {
  vec2 suv = mapUvShared(clamp(postUv, 0.0, 1.0), u_effectCropRect, u_geom, u_rot90, u_flipH, u_flipV, u_rotAspect);
  return texture(u_image, clamp(suv, 0.0, 1.0)).rgb;
}

vec3 applyHealSpots(vec2 postUv, vec3 baseCol) {
  if (postUv.x < 0.0 || postUv.x > 1.0 || postUv.y < 0.0 || postUv.y > 1.0) {
    return baseCol;
  }
  vec3 col = baseCol;
  for (int i = 0; i < 64; i++) {
    if (i >= u_healCount) break;
    vec4 hp = u_healPos[i];
    vec4 hm = u_healMeta[i];
    float rad = clamp(hm.x, 0.004, 0.25);
    vec2 d = vec2((postUv.x - hp.x) * u_outAspect, postUv.y - hp.y);
    float dist = length(d) / rad;
    if (dist >= 1.0) continue;
    float f = clamp(hm.y / 100.0, 0.05, 1.0);
    float wRaw = clamp(1.0 - (dist - (1.0 - f)) / f, 0.0, 1.0);
    float w = wRaw * wRaw * (3.0 - 2.0 * wRaw) * clamp(hm.z / 100.0, 0.0, 1.0);
    if (w <= 1e-4) continue;

    vec2 donorUv = clamp(postUv + (hp.zw - hp.xy), 0.0, 1.0);
    vec3 donor = sampleMappedSource(donorUv);
    vec3 patched = donor;
    if (hm.w > 0.5) {
      float rx = (rad * 1.12) / max(u_outAspect, 1e-4);
      float ry = rad * 1.12;
      float drx = rx * 0.70710678;
      float dry = ry * 0.70710678;
      vec3 tRing = 0.125 * (
        sampleMappedSource(hp.xy + vec2(-rx, 0.0)) +
        sampleMappedSource(hp.xy + vec2( rx, 0.0)) +
        sampleMappedSource(hp.xy + vec2(0.0, -ry)) +
        sampleMappedSource(hp.xy + vec2(0.0,  ry)) +
        sampleMappedSource(hp.xy + vec2(-drx, -dry)) +
        sampleMappedSource(hp.xy + vec2( drx, -dry)) +
        sampleMappedSource(hp.xy + vec2(-drx,  dry)) +
        sampleMappedSource(hp.xy + vec2( drx,  dry))
      );
      vec3 dRing = 0.125 * (
        sampleMappedSource(hp.zw + vec2(-rx, 0.0)) +
        sampleMappedSource(hp.zw + vec2( rx, 0.0)) +
        sampleMappedSource(hp.zw + vec2(0.0, -ry)) +
        sampleMappedSource(hp.zw + vec2(0.0,  ry)) +
        sampleMappedSource(hp.zw + vec2(-drx, -dry)) +
        sampleMappedSource(hp.zw + vec2( drx, -dry)) +
        sampleMappedSource(hp.zw + vec2(-drx,  dry)) +
        sampleMappedSource(hp.zw + vec2( drx,  dry))
      );
      patched = clamp(donor + (tRing - dRing), 0.0, 1.0);
    }
    col = mix(col, patched, w);
  }
  return col;
}

void main() {
  vec2 uv = mapUvShared(v_uv, u_cropRect, u_geom, u_rot90, u_flipH, u_flipV, u_rotAspect);
  if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
    outColor = vec4(0.06, 0.07, 0.09, 0.0);
    return;
  }

  vec3 srcCol = texture(u_image, uv).rgb;
  vec2 effectUv = u_inCropMode > 0.5
    ? (v_uv - u_effectCropRect.xy) / max(u_effectCropRect.zw - u_effectCropRect.xy, vec2(1e-4))
    : v_uv;
  if (u_healCount > 0) {
    srcCol = applyHealSpots(effectUv, srcCol);
  }
  if (abs(u_cal2.w) > 1e-4) {
    vec2 vn = effectUv * 2.0 - 1.0;
    float r2 = clamp(dot(vn, vn) * 0.5, 0.0, 1.0);
    float lv = max(1.0 + (u_cal2.w / 100.0) * 0.55 * r2, 0.15);
    srcCol = clamp(srcCol * lv, 0.0, 1.0);
  }
  vec3 c = gradeColor(srcCol);
  outColor = vec4(c, 1.0);
}
`;

// STAGE 1b: Unlimited Local Mask Tone/Color Pass (batches of 8 masks ping-ponged sequentially!)
const MASK_TONE_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
in vec2 v_uv;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_rasterMask;
uniform sampler2D u_prevMask;
uniform float u_hasPrevMask;
uniform vec4 u_effectCropRect;
uniform float u_inCropMode;

uniform int u_maskCount;
uniform vec4 u_maskMeta[${MASK_BATCH_SIZE}];
uniform vec4 u_maskGeom[${MASK_BATCH_SIZE}];
uniform vec4 u_maskTone[${MASK_BATCH_SIZE}];
uniform vec4 u_maskColor[${MASK_BATCH_SIZE}];
uniform int u_combineOp[${MASK_BATCH_SIZE}];

${SHARED_GLSL}

float evalMaskAny(int idx, vec2 uv, vec3 col) {
  int kind = int(u_maskMeta[idx].x + 0.5);
  if (kind == 6) {
    float raw = texture(u_rasterMask, clamp(uv, 0.0, 1.0)).r;
    if (u_maskMeta[idx].y > 0.5) raw = 1.0 - raw;
    return raw * clamp(u_maskMeta[idx].z / 100.0, 0.0, 1.0);
  }
  return evalMaskWeightShared(idx, uv, col, u_maskMeta, u_maskGeom);
}

void main() {
  vec4 sample0 = texture(u_src, v_fboUv);
  if (sample0.a < 0.5) {
    outColor = sample0;
    return;
  }
  vec3 c = sample0.rgb;
  vec2 effectUv = u_inCropMode > 0.5
    ? (v_uv - u_effectCropRect.xy) / max(u_effectCropRect.zw - u_effectCropRect.xy, vec2(1e-4))
    : v_uv;

  float prevW = u_hasPrevMask > 0.5 ? texture(u_prevMask, v_fboUv).r : 0.0;
  for (int i = 0; i < ${MASK_BATCH_SIZE}; i++) {
    if (i >= u_maskCount) break;
    float rawW = evalMaskAny(i, effectUv, c);
    float mw = rawW;
    int op = u_combineOp[i];
    if (op == 1) mw = clamp(rawW * (1.0 - prevW), 0.0, 1.0);
    else if (op == 2) mw = clamp(rawW * prevW, 0.0, 1.0);
    prevW = mw;
    if (mw <= 1e-4) continue;
    vec3 mc = c;
    float mt = u_maskColor[i].x / 100.0;
    float mti = u_maskColor[i].y / 100.0;
    if (abs(mt) > 1e-6 || abs(mti) > 1e-6) {
      mc.r *= 1.0 + mt * 0.25 + mti * 0.06;
      mc.g *= 1.0 - mti * 0.14;
      mc.b *= 1.0 - mt * 0.25 + mti * 0.06;
    }
    if (abs(u_maskTone[i].x) > 1e-4) {
      mc *= exp2(u_maskTone[i].x);
    }
    mc = clamp(mc, 0.0, 1.0);
    if (abs(u_maskTone[i].z) > 1e-4 || abs(u_maskTone[i].w) > 1e-4) {
      float ml = luma(mc);
      float md = (u_maskTone[i].w / 100.0) * 0.32 * pow(1.0 - ml, 2.2)
               + (u_maskTone[i].z / 100.0) * 0.32 * pow(ml, 2.0);
      mc = clamp(mc + md, 0.0, 1.0);
    }
    if (abs(u_maskTone[i].y) > 1e-4) {
      mc = clamp((mc - 0.5) * (1.0 + (u_maskTone[i].y / 100.0) * 0.65) + 0.5, 0.0, 1.0);
    }
    float mdh = u_maskColor[i].w / 100.0;
    if (abs(mdh) > 1e-4) {
      float mmin = min(min(mc.r, mc.g), mc.b);
      float mt2 = clamp(1.0 - mdh * 0.45 * mmin, 0.35, 1.0);
      mc = clamp((mc - 0.9 * (1.0 - mt2)) / mt2, 0.0, 1.0);
    }
    if (abs(u_maskColor[i].z) > 1e-4) {
      float ms = 1.0 + u_maskColor[i].z / 100.0;
      mc = clamp(mix(vec3(luma(mc)), mc, ms), 0.0, 1.0);
    }
    c = mix(c, mc, mw);
  }

  outColor = vec4(clamp(c, 0.0, 1.0), sample0.a);
}
`;

// Unlimited Mask Detail Accumulator (Clarity when u_channelMode=0, Sharpness when u_channelMode=1)
const MASK_DETAIL_ACCUM_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
in vec2 v_uv;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_curColor;
uniform sampler2D u_prevAccum;
uniform sampler2D u_rasterMask;
uniform sampler2D u_prevMask;
uniform float u_hasPrev;
uniform float u_hasPrevMask;
uniform int u_channelMode; // 0 = clarity, 1 = sharpness, 2 = export final mask alpha
uniform vec4 u_effectCropRect;
uniform float u_inCropMode;

uniform int u_maskCount;
uniform vec4 u_maskMeta[${MASK_BATCH_SIZE}];
uniform vec4 u_maskGeom[${MASK_BATCH_SIZE}];
uniform vec4 u_maskDetail[${MASK_BATCH_SIZE}]; // (clarity, sharpness, 0, 0)
uniform int u_combineOp[${MASK_BATCH_SIZE}];

${SHARED_GLSL}

float evalMaskAnyAcc(int idx, vec2 uv, vec3 col) {
  int kind = int(u_maskMeta[idx].x + 0.5);
  if (kind == 6) {
    float raw = texture(u_rasterMask, clamp(uv, 0.0, 1.0)).r;
    if (u_maskMeta[idx].y > 0.5) raw = 1.0 - raw;
    return raw * clamp(u_maskMeta[idx].z / 100.0, 0.0, 1.0);
  }
  return evalMaskWeightShared(idx, uv, col, u_maskMeta, u_maskGeom);
}

void main() {
  vec3 c = texture(u_curColor, v_fboUv).rgb;
  float acc = u_hasPrev > 0.5 ? texture(u_prevAccum, v_fboUv).r : 0.0;
  float prevW = u_hasPrevMask > 0.5 ? texture(u_prevMask, v_fboUv).r : 0.0;
  vec2 effectUv = u_inCropMode > 0.5
    ? (v_uv - u_effectCropRect.xy) / max(u_effectCropRect.zw - u_effectCropRect.xy, vec2(1e-4))
    : v_uv;

  for (int i = 0; i < ${MASK_BATCH_SIZE}; i++) {
    if (i >= u_maskCount) break;
    float rawW = evalMaskAnyAcc(i, effectUv, c);
    float mw = rawW;
    int op = u_combineOp[i];
    if (op == 1) mw = clamp(rawW * (1.0 - prevW), 0.0, 1.0);
    else if (op == 2) mw = clamp(rawW * prevW, 0.0, 1.0);
    prevW = mw;
    if (u_channelMode == 2) continue;
    float amt = u_channelMode == 0 ? u_maskDetail[i].x : u_maskDetail[i].y;
    if (abs(amt) <= 1e-3) continue;
    float gain = u_channelMode == 0 ? 0.55 : 0.65;
    acc += (amt / 100.0) * gain * mw;
  }

  outColor = vec4(u_channelMode == 2 ? prevW : acc, prevW, 0.0, 1.0);
}
`;

// Separable 9-Tap True Gaussian Blur (Horizontal or Vertical) — exact mathematical match to Rust `separable_gaussian_blur`!
const BLUR_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform vec2 u_dir; // (stepX, 0) or (0, stepY)

void main() {
  const float W[5] = float[5](0.22702703, 0.19459459, 0.12162162, 0.05405405, 0.01621622);
  vec3 acc = texture(u_src, v_fboUv).rgb * W[0];
  for (int i = 1; i < 5; i++) {
    vec2 off = u_dir * float(i);
    acc += texture(u_src, clamp(v_fboUv + off, 0.0, 1.0)).rgb * W[i];
    acc += texture(u_src, clamp(v_fboUv - off, 0.0, 1.0)).rgb * W[i];
  }
  outColor = vec4(acc, 1.0);
}
`;

// STAGE 2: Chromatic Aberration Defringe + Color/Luminance Bilateral Denoise + Portrait Skin Smooth
const STAGE2_DETAIL_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_blur;
uniform vec4 u_stage2; // noiseLuma, noiseColor, skinSmooth, chromaticFix (all 0..1)

${SHARED_GLSL}

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  vec3 c = s.rgb;
  vec3 bp = texture(u_blur, v_fboUv).rgb;
  float lOrig = luma(c);
  float lBlur = luma(bp);
  float edge = abs(lOrig - lBlur);
  float edgePreserve = exp(-edge * edge / 0.008);

  if (u_stage2.w > 1e-4) {
    float edgeGate = clamp((edge - 0.025) / 0.06, 0.0, 1.0);
    float purple = max(min(c.r, c.b) - c.g, 0.0);
    float green = max(c.g - max(c.r, c.b), 0.0);
    float fringe = clamp((purple + green) * 4.0, 0.0, 1.0) * edgeGate * u_stage2.w;
    if (fringe > 1e-4) {
      vec3 targetCol = clamp(vec3(lOrig) + (bp - vec3(lBlur)) * 0.45, 0.0, 1.0);
      c = mix(c, targetCol, fringe * 0.92);
      lOrig = luma(c);
    }
  }

  if (u_stage2.y > 1e-4) {
    float w = u_stage2.y * 0.85;
    c = clamp(c + ((bp - vec3(lBlur)) - (c - vec3(lOrig))) * w, 0.0, 1.0);
  }

  if (u_stage2.x > 1e-4) {
    c = mix(c, bp, u_stage2.x * 0.72 * edgePreserve);
  }

  if (u_stage2.z > 1e-4) {
    vec3 shsl = rgb2hsl(c);
    bool isSkin = (shsl.x <= 46.0 || shsl.x >= 345.0)
      && shsl.y >= 0.12 && shsl.y <= 0.72
      && shsl.z >= 0.25 && shsl.z <= 0.90;
    if (isSkin) {
      c = mix(c, bp, u_stage2.z * 0.65 * edgePreserve);
    }
  }

  outColor = vec4(clamp(c, 0.0, 1.0), s.a);
}
`;

// STAGE 2b: Edge-Preserving Smart Deband / Deposterize (bit-exact uint hash match to Rust apply_deband_buf!)
const DEBAND_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform vec4 u_deband; // amount (0..100), width, height, 0

float debandHash(uint x, uint y, uint seed) {
  uint h = x * 374761393u + y * 668265263u + seed * 1442695041u;
  h = (h ^ (h >> 13u)) * 1274126177u;
  h ^= h >> 16u;
  return float(h) / 4294967295.0;
}

vec3 fetchTopDown(int x, int y, int w, int h) {
  int cx = clamp(x, 0, w - 1);
  int cy = clamp(y, 0, h - 1);
  return texelFetch(u_src, ivec2(cx, h - 1 - cy), 0).rgb;
}

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  int w = max(int(u_deband.y + 0.5), 1);
  int h = max(int(u_deband.z + 0.5), 1);
  int xi = clamp(int(floor(gl_FragCoord.x)), 0, w - 1);
  int yi = clamp(h - 1 - int(floor(gl_FragCoord.y)), 0, h - 1);
  uint ux = uint(xi);
  uint uy = uint(yi);

  float strength = clamp(u_deband.x / 100.0, 0.0, 1.0);
  float threshold = 0.012 + strength * 0.032;
  int radius = int(floor(4.0 + strength * 10.0 + 0.5));
  float r1 = debandHash(ux, uy, 17u);
  float r2 = debandHash(ux, uy, 53u);
  int dx = int(floor((r1 * 2.0 - 1.0) * float(radius) + 0.5));
  int dy = int(floor((r2 * 2.0 - 1.0) * float(radius) + 0.5));

  vec3 c = fetchTopDown(xi, yi, w, h);
  vec3 p1 = fetchTopDown(xi + dx, yi + dy, w, h);
  vec3 p2 = fetchTopDown(xi - dx, yi - dy, w, h);
  vec3 p3 = fetchTopDown(xi - dy, yi + dx, w, h);
  vec3 p4 = fetchTopDown(xi + dy, yi - dx, w, h);
  vec3 avg = 0.25 * (p1 + p2 + p3 + p4);
  vec3 diff = abs(c - avg);
  float maxDiff = max(max(diff.r, diff.g), diff.b);
  if (maxDiff < threshold) {
    float t = (1.0 - maxDiff / threshold) * strength;
    float dither = (debandHash(ux, uy, 97u) - debandHash(ux, uy, 131u)) * (0.003 * strength);
    c = clamp(c + (avg - c) * t + vec3(dither), 0.0, 1.0);
  }
  outColor = vec4(c, s.a);
}
`;

// STAGE 2c: Evoto-Class 2-Band Frequency Separation AI Portrait Studio (60fps GPU preview)
const PORTRAIT_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
in vec2 v_uv;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_lowBand;
uniform sampler2D u_midBand;
uniform vec4 u_portraitA; // smooth_k, tex_keep, blemish_k, dark_k
uniform vec4 u_portraitB; // even_k, shine_k, teeth_k, eye_k
uniform vec4 u_targetSkin; // r, g, b, faceCount
uniform vec4 u_faceBoxes[8]; // x, y, w, h

${SHARED_GLSL}

float skinLikelihood(vec3 rgb) {
  vec3 hsl = rgb2hsl(rgb);
  float hd = abs(hsl.x - 24.0);
  hd = min(hd, 360.0 - hd);
  float hw = clamp(1.0 - hd / 36.0, 0.0, 1.0);
  float sw = (hsl.y >= 0.08 && hsl.y <= 0.78) ? 1.0 : 0.0;
  float lw = (hsl.z >= 0.14 && hsl.z <= 0.92) ? 1.0 : 0.0;
  return hw * hw * sw * lw;
}

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  vec3 orig = s.rgb;
  vec3 lo = texture(u_lowBand, v_fboUv).rgb;
  vec3 mid = texture(u_midBand, v_fboUv).rgb;
  float sk = skinLikelihood(orig);
  int faceCount = int(u_targetSkin.w + 0.5);

  float faceW = faceCount == 0 ? 1.0 : 0.0;
  float eyeZone = 0.0;
  float underEyeZone = 0.0;
  float mouthZone = 0.0;

  for (int i = 0; i < 8; i++) {
    if (i >= faceCount) break;
    vec4 fb = u_faceBoxes[i];
    float fx = (v_uv.x - fb.x) / max(fb.z, 0.01);
    float fy = (v_uv.y - fb.y) / max(fb.w, 0.01);
    if (fx >= -0.18 && fx <= 1.18 && fy >= -0.18 && fy <= 1.25) {
      float dx = (fx - 0.5) / 0.62;
      float dy = (fy - 0.52) / 0.68;
      float d = length(vec2(dx, dy));
      faceW = max(faceW, max(1.0 - clamp((d - 0.65) / 0.45, 0.0, 1.0), 0.0));
      for (int e = 0; e < 2; e++) {
        float ecx = e == 0 ? 0.32 : 0.68;
        float ed = length(vec2((fx - ecx) / 0.14, (fy - 0.38) / 0.08));
        eyeZone = max(eyeZone, clamp(1.0 - ed, 0.0, 1.0));
        float ud = length(vec2((fx - ecx) / 0.16, (fy - 0.49) / 0.07));
        underEyeZone = max(underEyeZone, clamp(1.0 - ud, 0.0, 1.0));
      }
      float md = length(vec2((fx - 0.50) / 0.19, (fy - 0.76) / 0.09));
      mouthZone = max(mouthZone, clamp(1.0 - md, 0.0, 1.0));
    }
  }

  vec3 cur = orig;
  float smoothK = u_portraitA.x;
  float texKeep = u_portraitA.y;
  float blemishK = u_portraitA.z;
  float darkK = u_portraitA.w;
  float evenK = u_portraitB.x;
  float shineK = u_portraitB.y;
  float teethK = u_portraitB.z;
  float eyeK = u_portraitB.w;

  if (blemishK > 0.0 && sk * faceW > 0.15) {
    float dLuma = luma(lo) - luma(orig);
    float redness = (orig.r - orig.g) - (lo.r - lo.g);
    if (dLuma > 0.025 || redness > 0.035) {
      float bWt = clamp(dLuma * 10.0 + redness * 8.0, 0.0, 1.0) * blemishK * sk * faceW * (1.0 - eyeZone);
      cur = mix(cur, lo, bWt);
    }
  }

  if (smoothK > 0.0 && sk * faceW > 0.08) {
    vec3 hiFreq = cur - mid;
    float edgeMag = abs(cur.r - lo.r) + abs(cur.g - lo.g) + abs(cur.b - lo.b);
    float edgeProtect = clamp(1.0 - edgeMag * 3.8, 0.0, 1.0);
    float maskW = smoothK * sk * faceW * edgeProtect * (1.0 - eyeZone) * (1.0 - mouthZone * 0.7);
    vec3 smoothed = mix(cur, lo, maskW);
    cur = clamp(smoothed + hiFreq * (texKeep * maskW * 0.85), 0.0, 1.0);
  }

  if (darkK > 0.0 && underEyeZone > 0.05) {
    float wDc = darkK * underEyeZone * max(sk, 0.25);
    float lift = max(luma(lo) - luma(cur), 0.0) * 1.4 + 0.045;
    cur = clamp(cur + vec3(lift * wDc * 0.95, lift * wDc * 0.85, lift * wDc * 0.62), 0.0, 1.0);
  }

  if (evenK > 0.0 && sk * faceW > 0.12) {
    vec3 targetHsl = rgb2hsl(u_targetSkin.rgb);
    vec3 curHsl = rgb2hsl(cur);
    float dh = targetHsl.x - curHsl.x;
    if (dh > 180.0) dh -= 360.0;
    else if (dh < -180.0) dh += 360.0;
    float ew = evenK * sk * faceW * 0.45 * (1.0 - mouthZone);
    float h1 = mod(curHsl.x + dh * ew + 360.0, 360.0);
    float s1 = clamp(curHsl.y + (targetHsl.y - curHsl.y) * (ew * 0.6), 0.0, 1.0);
    cur = hsl2rgb(vec3(h1, s1, curHsl.z));
  }

  if (shineK > 0.0 && sk * faceW > 0.08) {
    float lum = luma(cur);
    if (lum > 0.72) {
      float sh = clamp((lum - 0.72) / 0.28, 0.0, 1.0) * shineK * sk * faceW;
      float atten = 1.0 - sh * 0.22;
      cur = clamp(cur * atten + u_targetSkin.rgb * vec3(sh * 0.14, sh * 0.14, sh * 0.12), 0.0, 1.0);
    }
  }

  if (teethK > 0.0 && (mouthZone > 0.08 || faceCount == 0)) {
    vec3 thsl = rgb2hsl(cur);
    if (thsl.z > 0.48 && thsl.y < 0.46 && thsl.x >= 18.0 && thsl.x <= 72.0) {
      float tw = teethK * (faceCount == 0 ? 0.4 : mouthZone);
      cur = hsl2rgb(vec3(thsl.x, thsl.y * (1.0 - 0.72 * tw), min(thsl.z + 0.09 * tw, 0.98)));
    }
  }

  if (eyeK > 0.0 && eyeZone > 0.08) {
    float ew = eyeK * eyeZone;
    cur = clamp(cur + (cur - mid) * (0.95 * ew), 0.0, 1.0);
    if (luma(cur) > 0.65) {
      cur = clamp(cur * (1.0 + 0.14 * ew), 0.0, 1.0);
    }
  }

  outColor = vec4(clamp(cur, 0.0, 1.0), s.a);
}
`;

// STAGE 3c: Optical AI Lens Blur (5/7/9-blade polygonal Bokeh + Cat's Eye + Specular Bloom)
const LENS_BLUR_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
in vec2 v_uv;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_depthMask;
uniform vec4 u_blurA; // maxRadPx, focalDist, blades, catsEye
uniform vec4 u_blurB; // specBloom, hasDepth, invW, invH

${SHARED_GLSL}

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  float depth;
  if (u_blurB.y > 0.5) {
    depth = 1.0 - texture(u_depthMask, clamp(v_uv, 0.0, 1.0)).r * 0.85;
  } else {
    vec2 dd = vec2((v_uv.x - 0.5) * 1.45, (v_uv.y - 0.48) * 1.45);
    depth = clamp(length(dd), 0.0, 1.0);
  }
  float coc = max(abs(depth - u_blurA.y) - 0.10, 0.0) / 0.72;
  float rad = min(clamp(coc, 0.0, 1.0) * u_blurA.x, u_blurA.x);
  if (rad < 0.65) {
    outColor = s;
    return;
  }

  vec2 rn = v_uv - vec2(0.5);
  float rCorner = min(length(rn), 0.75);
  float squeeze = 1.0 - u_blurA.w * rCorner * 0.75;
  float angleC = atan(rn.y, rn.x);
  float ca = cos(angleC);
  float sa = sin(angleC);
  float sector = 6.2831853 / max(u_blurA.z, 5.0);
  float halfSec = sector * 0.5;

  vec3 acc = vec3(0.0);
  float wSum = 0.0;
  for (int i = 0; i < 24; i++) {
    float rNorm = sqrt((float(i) + 0.5) / 24.0);
    float theta = float(i) * 2.3999632;
    float localA = mod(theta, sector) - halfSec;
    float polyScale = clamp(cos(halfSec) / max(cos(localA), 0.25), 0.72, 1.0);
    float rShaped = rNorm * (0.4 + 0.6 * polyScale);
    float tx = rShaped * cos(theta);
    float ty = rShaped * sin(theta);
    float projR = tx * ca + ty * sa;
    float projT = -tx * sa + ty * ca;
    float sr = projR * squeeze;
    vec2 offPx = vec2(sr * ca - projT * sa, sr * sa + projT * ca) * rad;
    vec2 suv = clamp(v_fboUv + vec2(offPx.x * u_blurB.z, -offPx.y * u_blurB.w), 0.0, 1.0);
    vec3 sp = texture(u_src, suv).rgb;
    float sl = luma(sp);
    float wt = 1.0 + (sl > 0.72 ? (sl - 0.72) * 14.0 * u_blurB.x : 0.0);
    acc += sp * wt;
    wSum += wt;
  }
  outColor = vec4(clamp(acc / max(wSum, 1e-5), 0.0, 1.0), s.a);
}
`;

// STAGE 3a: Global + Unlimited Local Mask Clarity
const STAGE3A_CLARITY_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_lowBlur;
uniform sampler2D u_maskAccum;
uniform float u_globalClarity; // (clarity / 100.0) * 0.62
uniform float u_hasMaskAccum;

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  vec3 c = s.rgb;
  float totalClarity = u_globalClarity + (u_hasMaskAccum > 0.5 ? texture(u_maskAccum, v_fboUv).r : 0.0);
  if (abs(totalClarity) > 1e-4) {
    vec3 low = texture(u_lowBlur, v_fboUv).rgb;
    float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
    float midMask = 1.0 - pow(2.0 * l - 1.0, 2.0);
    float gain = totalClarity * (0.35 + 0.65 * midMask);
    c = clamp(c + (c - low) * gain, 0.0, 1.0);
  }
  outColor = vec4(c, s.a);
}
`;

// STAGE 3b: Texture + Edge-Masked Unsharp Mask Sharpening + Unlimited Local Mask Sharpness
const STAGE3B_SHARPEN_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_fineBlur;
uniform sampler2D u_maskAccum;
uniform vec4 u_sharpParams; // texAmt, shAmt, maskThresh, hasMaskAccum

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  vec3 c = s.rgb;
  vec3 fine = texture(u_fineBlur, v_fboUv).rgb;
  float lDiff = abs(dot(c, vec3(0.2126, 0.7152, 0.0722)) - dot(fine, vec3(0.2126, 0.7152, 0.0722)));
  float edgeGate = lDiff > u_sharpParams.z ? 1.0 : 0.0;
  float total = u_sharpParams.x + u_sharpParams.y * edgeGate
    + (u_sharpParams.w > 0.5 ? texture(u_maskAccum, v_fboUv).r : 0.0);
  if (abs(total) > 1e-4) {
    c = clamp(c + (c - fine) * total, 0.0, 1.0);
  }
  outColor = vec4(c, s.a);
}
`;

// STAGE 4a Highlight Extractor: 35mm Optical Halation (exact Rust luma > 0.72 crimson/amber scatter)
const HALATION_THRESH_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;

void main() {
  vec3 c = texture(u_src, v_fboUv).rgb;
  float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
  float k = clamp((l - 0.72) / 0.28, 0.0, 1.0);
  outColor = vec4(c.r * k, c.g * k * 0.42, c.b * k * 0.12, 1.0);
}
`;

// STAGE 4a Composite: Screen-Blend Optical Halation
const STAGE4A_HALATION_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_bloom;
uniform float u_halScale; // (halation / 100.0) * 0.75

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  vec3 c = s.rgb;
  vec3 bloom = clamp(texture(u_bloom, v_fboUv).rgb * u_halScale, 0.0, 0.9);
  c = clamp(1.0 - (1.0 - c) * (1.0 - bloom), 0.0, 1.0);
  outColor = vec4(c, s.a);
}
`;

// STAGE 4b Composite: Orton Dream Glow
const STAGE4B_ORTON_FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_src;
uniform sampler2D u_bloom;
uniform float u_ortScale; // (orton_glow / 100.0) * 0.55

void main() {
  vec4 s = texture(u_src, v_fboUv);
  if (s.a < 0.5) {
    outColor = s;
    return;
  }
  vec3 c = s.rgb;
  vec3 bp = texture(u_bloom, v_fboUv).rgb;
  vec3 scr = 1.0 - (1.0 - c) * (1.0 - bp);
  c = clamp(c * (1.0 - u_ortScale * 0.35) + scr * u_ortScale * 0.55, 0.0, 1.0);
  outColor = vec4(c, s.a);
}
`;

// STAGE 5: Final Screen Output (Vignette w/ Roundness + Bit-Exact Resolution-Normalized Uint Film Grain + Compare + Clipping)
const FINAL_STAGE5_FRAG_SRC = `#version 300 es
precision highp float;
precision highp int;
in vec2 v_uv;
in vec2 v_fboUv;
out vec4 outColor;

uniform sampler2D u_image;
uniform sampler2D u_finalSrc;
uniform sampler2D u_overlayRaster;

uniform vec4 u_cropRect;
uniform vec4 u_effectCropRect;
uniform float u_inCropMode;
uniform vec4 u_geom;
uniform int u_rot90;
uniform int u_flipH;
uniform int u_flipV;
uniform float u_rotAspect;

uniform vec4 u_vignette; // amount, midpoint, roundness, feather
uniform vec4 u_grain;    // amount, size, roughness, resScale
uniform vec4 u_outMeta;  // outW, outH, showClipping, showMaskOverlay
uniform vec4 u_overlayMeta;
uniform vec4 u_overlayGeom;
uniform int u_compareMode; // 0=off, 1=before, 2=split-v, 3=split-h
uniform float u_splitPos;

// Phase 4 Stage 4.5: True Linear Film Lab + Modular Effect Stack + ICC Soft Proofing
uniform vec4 u_filmLabA; // enabled, cmy_cyan, cmy_magenta, cmy_yellow
uniform vec4 u_filmLabB; // print_density, film_compression, optical_bloom, rgb_silver_grain
uniform int u_fxCount;
uniform vec4 u_fxMeta[6]; // kindId, blendModeId, alpha, 0
uniform vec4 u_softProof; // mode (0=off,1=srgb,2=p3,3=adobe,4=cmyk), showGamutWarn, hdrEdr, 0

${SHARED_GLSL}

// Bit-exact 32-bit uint hash matching Rust \`grain_noise\` in crates/tphoto-engine/src/pipeline.rs!
float grainNoise(uint x, uint y, float size, float resScale) {
  float scale = max((0.35 + (size / 100.0) * 1.8) * resScale, 0.25);
  uint gx = uint(floor(float(x) / scale));
  uint gy = uint(floor(float(y) / scale));
  uint n = (gx * 374761393u) ^ (gy * 668265263u);
  n = (n ^ (n >> 13u)) * 1274126177u;
  float u = float((n ^ (n >> 16u)) & 65535u) / 65535.0;
  return (u - 0.5) * 2.0;
}

vec3 applyFilmLab(vec3 p, uint px, uint py) {
  if (u_filmLabA.x < 0.5) return p;
  vec3 lin = pow(clamp(p, 0.0, 1.0), vec3(2.2));

  float cGain = clamp(1.0 - (u_filmLabA.y / 100.0) * 0.45, 0.35, 1.85);
  float mGain = clamp(1.0 - (u_filmLabA.z / 100.0) * 0.45, 0.35, 1.85);
  float yGain = clamp(1.0 - (u_filmLabA.w / 100.0) * 0.45, 0.35, 1.85);
  lin *= vec3(cGain, mGain, yGain);

  if (abs(u_filmLabB.x) > 1e-4) {
    float densGain = exp2((u_filmLabB.x / 100.0) * 0.72);
    float dmaxGamma = 1.0 + (max(u_filmLabB.x, 0.0) / 100.0) * 0.28;
    lin = pow(max(lin * densGain, vec3(0.0)), vec3(dmaxGamma));
  }

  if (u_filmLabB.y > 1e-4) {
    float k = (u_filmLabB.y / 100.0) * 1.45;
    lin = (lin * (1.0 + k * 0.32)) / (1.0 + lin * k);
  }

  if (u_filmLabB.z > 1e-4) {
    float bl = u_filmLabB.z / 100.0;
    float lum = clamp(luma(lin), 0.0, 2.0);
    float hi = clamp((lum - 0.35) / 0.65, 0.0, 1.0);
    float glow = hi * hi * bl * 0.22;
    lin += vec3(glow * 1.08, glow * 0.96, glow * 0.84);
  }

  vec3 s = pow(clamp(lin, 0.0, 1.0), vec3(1.0 / 2.2));
  if (u_filmLabB.w > 1e-4) {
    float amt = (u_filmLabB.w / 100.0) * 0.095;
    float lum = luma(s);
    float midW = 0.35 + 0.65 * (1.0 - pow(2.0 * lum - 1.0, 2.0));
    float nr = grainNoise(px, py, 22.0, 1.0);
    float ng = grainNoise(px + 19u, py + 37u, 22.0, 1.0);
    float nb = grainNoise(px + 53u, py + 11u, 22.0, 1.0);
    s = clamp(s + vec3(nr, ng, nb) * amt * midW, 0.0, 1.0);
  }
  return s;
}

float blendChannel(float base, float over, int mode) {
  if (mode == 1) return base * over;
  if (mode == 2) return 1.0 - (1.0 - base) * (1.0 - over);
  if (mode == 3) return base < 0.5 ? (2.0 * base * over) : (1.0 - 2.0 * (1.0 - base) * (1.0 - over));
  if (mode == 4) return (1.0 - 2.0 * over) * base * base + 2.0 * over * base;
  return over;
}

vec3 applyEffectStack(vec3 p) {
  vec3 c = p;
  for (int i = 0; i < 6; i++) {
    if (i >= u_fxCount) break;
    int kind = int(u_fxMeta[i].x + 0.5);
    int mode = int(u_fxMeta[i].y + 0.5);
    float alpha = clamp(u_fxMeta[i].z, 0.0, 1.0);
    if (alpha <= 1e-4) continue;
    float lum = luma(c);
    vec3 eff;
    if (kind == 0) { // bleach_bypass
      eff = clamp(((c * 0.38 + vec3(lum) * 0.62) - 0.5) * 1.38 + 0.5, 0.0, 1.0);
    } else if (kind == 1) { // split_warmth
      float hi = pow(max(lum, 0.0), 1.2);
      float sh = pow(max(1.0 - lum, 0.0), 1.2);
      eff = clamp(vec3(c.r + hi * 0.14 - sh * 0.06, c.g + hi * 0.05 + sh * 0.01, c.b - hi * 0.10 + sh * 0.11), 0.0, 1.0);
    } else if (kind == 2) { // matte_lift
      eff = clamp(vec3(0.07 + c.r * 0.87, 0.065 + c.g * 0.87, 0.075 + c.b * 0.86), 0.0, 1.0);
    } else if (kind == 3) { // orton_dream
      eff = clamp(1.0 - (1.0 - c) * (1.0 - c * 0.65), 0.0, 1.0);
    } else if (kind == 4) { // film_halation
      float hi = clamp((lum - 0.62) / 0.38, 0.0, 1.0);
      eff = clamp(c + vec3(hi * 0.28, hi * 0.11, hi * 0.03), 0.0, 1.0);
    } else { // clarity_punch
      vec3 sc = c * c * (3.0 - 2.0 * c);
      vec3 s = clamp(c * 0.55 + sc * 0.45, 0.0, 1.0);
      float sl = luma(s);
      eff = clamp(vec3(sl) + (s - vec3(sl)) * 1.15, 0.0, 1.0);
    }
    vec3 bl = vec3(
      blendChannel(c.r, eff.r, mode),
      blendChannel(c.g, eff.g, mode),
      blendChannel(c.b, eff.b, mode)
    );
    c = clamp(mix(c, bl, alpha), 0.0, 1.0);
  }
  return c;
}

vec3 applySoftProof(vec3 c) {
  int mode = int(u_softProof.x + 0.5);
  bool warn = u_softProof.y > 0.5;
  if (u_softProof.z > 0.5 && mode == 0) {
    // HDR EDR subtle specular headroom lift for XDR displays
    float lum = luma(c);
    float hi = clamp((lum - 0.72) / 0.28, 0.0, 1.0);
    c = clamp(c + c * hi * hi * 0.14, 0.0, 1.0);
  }
  if (mode == 0) return c;

  float mx = max(max(c.r, c.g), c.b);
  float mn = min(min(c.r, c.g), c.b);
  float chroma = mx - mn;
  float lum = luma(c);
  bool oog = false;

  if (mode == 4) {
    // CMYK Coated Print Paper Simulation (paper white 0.94, D-max black 0.045, subtractive gamut roll-off)
    oog = (chroma > 0.58) || (c.b > 0.78 && c.r < 0.28) || (c.g > 0.80 && c.r < 0.25) || (lum < 0.04);
    vec3 muted = mix(vec3(lum), c, 0.82);
    muted = vec3(0.045) + muted * 0.895;
    muted *= vec3(1.00, 0.992, 0.968); // warm cotton paper white tint
    c = clamp(muted, 0.0, 1.0);
  } else if (mode == 1) {
    // sRGB Web gamut check
    oog = chroma > 0.78 && mx > 0.86;
    c = mix(vec3(lum), c, 0.96);
  } else if (mode == 3) {
    // AdobeRGB print workspace
    oog = chroma > 0.86 && c.r > 0.88 && c.b > 0.72;
  } else if (mode == 2) {
    // Display P3 wide gamut
    oog = chroma > 0.93 && mx > 0.95;
  }

  if (warn && oog) {
    c = mix(c, vec3(0.86, 0.18, 0.92), 0.55);
  }
  return c;
}

void main() {
  vec4 baseSample = texture(u_finalSrc, v_fboUv);
  if (baseSample.a < 0.5) {
    outColor = vec4(0.06, 0.07, 0.09, 1.0);
    return;
  }

  bool showOriginal = (u_compareMode == 1)
    || (u_compareMode == 2 && v_uv.x < u_splitPos)
    || (u_compareMode == 3 && v_uv.y < u_splitPos);
  if (showOriginal) {
    vec2 uv = mapUvShared(v_uv, u_cropRect, u_geom, u_rot90, u_flipH, u_flipV, u_rotAspect);
    outColor = vec4(texture(u_image, uv).rgb, 1.0);
    return;
  }

  vec3 c = baseSample.rgb;
  uint px = uint(max(0.0, floor(gl_FragCoord.x)));
  uint py = uint(max(0.0, u_outMeta.y - 1.0 - floor(gl_FragCoord.y)));

  // Stage 4.5a: True Linear Film Lab (CMY printer lights, print density, shoulder, RGB silver grain)
  if (u_filmLabA.x > 0.5) {
    c = applyFilmLab(c, px, py);
  }
  // Stage 4.5b: Modular Reorderable Effect Stack
  if (u_fxCount > 0) {
    c = applyEffectStack(c);
  }

  // Stage 5a: Post-Crop Vignette (with Superellipse Roundness matching Rust!)
  float va = u_vignette.x / 100.0;
  if (abs(va) > 1e-4) {
    vec2 vn = v_uv * 2.0 - 1.0;
    float vigRound = clamp(u_vignette.z / 100.0, -1.0, 1.0);
    float dist;
    if (abs(vigRound) <= 1e-4) {
      dist = length(vn) / 1.41421356;
    } else {
      float pExp = vigRound < 0.0 ? (2.0 + (-vigRound) * 4.0) : (2.0 - vigRound * 0.75);
      float lp = pow(pow(max(abs(vn.x), 1e-5), pExp) + pow(max(abs(vn.y), 1e-5), pExp), 1.0 / pExp);
      dist = lp / 1.41421356;
    }
    float start = clamp(u_vignette.y / 100.0, 0.05, 1.0) * 0.72;
    float feather = max(clamp(u_vignette.w / 100.0, 0.05, 1.0), 0.1);
    float t = clamp((dist - start) / feather, 0.0, 1.0);
    float falloff = t * t * (3.0 - 2.0 * t);
    if (va < 0.0) c *= (1.0 + va * 0.85 * falloff);
    else c += (1.0 - c) * (va * 0.65 * falloff);
  }

  // Stage 5b: Resolution-Normalized Film Grain (bit-exact uint hash matching Rust!)
  float grainAmt = u_grain.x / 100.0;
  if (grainAmt > 1e-4) {
    float grainSize = u_grain.y;
    float rough = clamp(u_grain.z / 100.0, 0.0, 1.0);
    float resScale = u_grain.w;
    float midW = 1.0 - pow(2.0 * luma(c) - 1.0, 2.0);
    float fineN = grainNoise(px, py, grainSize, resScale);
    float coarseN = grainNoise(px, py, grainSize * 2.35, resScale);
    float shapedN = (fineN * (1.0 - rough * 0.55) + coarseN * (rough * 0.75)) * (0.75 + rough * 0.50);
    float n = shapedN * grainAmt * 0.14 * (0.35 + 0.65 * midW);
    c += n;
  }

  c = clamp(c, 0.0, 1.0);

  // ICC Soft Proofing + Out-of-Gamut Warning + HDR EDR Headroom
  c = applySoftProof(c);

  // Highlight / Shadow Clipping Zebra Warning (Lightroom J key)
  if (u_outMeta.z > 0.5) {
    if (c.r >= 0.992 || c.g >= 0.992 || c.b >= 0.992) {
      c = vec3(1.0, 0.18, 0.24);
    } else if (c.r <= 0.008 && c.g <= 0.008 && c.b <= 0.008) {
      c = vec3(0.15, 0.48, 1.0);
    }
  }

  // Ruby Mask Overlay (Lightroom O key — works for AI Vision Raster, Brush & Analytic masks!)
  if (u_outMeta.w > 0.5) {
    vec2 ovUv = u_inCropMode > 0.5
      ? (v_uv - u_effectCropRect.xy) / max(u_effectCropRect.zw - u_effectCropRect.xy, vec2(1e-4))
      : v_uv;
    int ovKind = int(u_overlayMeta.x + 0.5);
    float ovW = 0.0;
    if (ovKind == 6) {
      ovW = texture(u_overlayRaster, clamp(ovUv, 0.0, 1.0)).r;
      if (u_overlayMeta.y > 0.5) ovW = 1.0 - ovW;
      ovW *= clamp(u_overlayMeta.z / 100.0, 0.0, 1.0);
    } else {
      vec4 mArr[${MASK_BATCH_SIZE}];
      vec4 gArr[${MASK_BATCH_SIZE}];
      mArr[0] = u_overlayMeta;
      gArr[0] = u_overlayGeom;
      ovW = evalMaskWeightShared(0, ovUv, c, mArr, gArr);
    }
    c = mix(c, vec3(0.95, 0.22, 0.36), clamp(ovW, 0.0, 1.0) * 0.48);
  }

  outColor = vec4(c, 1.0);
}
`;

/** Pure Fritsch-Carlson monotone Hermite spline LUT (shared by WebGL2 & ToneCurveEditor UI!). */
export function compileCurveChannel(points: CurvePoint[]): Float32Array {
  const lut = new Float32Array(256);
  if (!points || points.length < 2) {
    for (let i = 0; i < 256; i++) lut[i] = i / 255;
    return lut;
  }
  const pts = points
    .map((p) => [Math.max(0, Math.min(1, p.x / 255)), Math.max(0, Math.min(1, p.y / 255))] as const)
    .sort((a, b) => a[0] - b[0]);

  const dedup: Array<readonly [number, number]> = [];
  for (const pt of pts) {
    if (dedup.length === 0 || Math.abs(pt[0] - dedup[dedup.length - 1][0]) > 1e-4) {
      dedup.push(pt);
    }
  }
  if (dedup.length < 2) {
    for (let i = 0; i < 256; i++) lut[i] = i / 255;
    return lut;
  }

  const n = dedup.length;
  const dx = new Float32Array(n - 1);
  const d = new Float32Array(n - 1);
  for (let i = 0; i < n - 1; i++) {
    dx[i] = Math.max(1e-5, dedup[i + 1][0] - dedup[i][0]);
    d[i] = (dedup[i + 1][1] - dedup[i][1]) / dx[i];
  }
  const m = new Float32Array(n);
  m[0] = d[0];
  m[n - 1] = d[n - 2];
  for (let i = 1; i < n - 1; i++) {
    if (d[i - 1] * d[i] <= 0) m[i] = 0;
    else {
      const w1 = 2 * dx[i] + dx[i - 1];
      const w2 = dx[i] + 2 * dx[i - 1];
      m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
    }
  }
  for (let i = 0; i < 256; i++) {
    const x = i / 255;
    if (x <= dedup[0][0]) {
      lut[i] = dedup[0][1];
      continue;
    }
    if (x >= dedup[n - 1][0]) {
      lut[i] = dedup[n - 1][1];
      continue;
    }
    let seg = 0;
    for (let k = 0; k < n - 1; k++) {
      if (x >= dedup[k][0] && x <= dedup[k + 1][0]) {
        seg = k;
        break;
      }
    }
    const h = dx[seg];
    const t = Math.max(0, Math.min(1, (x - dedup[seg][0]) / h));
    const t2 = t * t;
    const t3 = t2 * t;
    const y =
      (2 * t3 - 3 * t2 + 1) * dedup[seg][1] +
      (t3 - 2 * t2 + t) * h * m[seg] +
      (-2 * t3 + 3 * t2) * dedup[seg + 1][1] +
      (t3 - t2) * h * m[seg + 1];
    lut[i] = Math.max(0, Math.min(1, y));
  }
  return lut;
}

/** Evaluate effective RGB curve including parametric Shadows/Darks/Lights/Highlights regions. */
export function compileEffectiveChannelLut(
  curve: ToneCurve,
  channel: "rgb" | "red" | "green" | "blue",
): Float32Array {
  const base = compileCurveChannel(curve[channel]);
  if (channel !== "rgb") return base;
  const sh = curve.shadows / 100;
  const dk = curve.darks / 100;
  const lt = curve.lights / 100;
  const hi = curve.highlights / 100;
  if (Math.abs(sh) <= 1e-4 && Math.abs(dk) <= 1e-4 && Math.abs(lt) <= 1e-4 && Math.abs(hi) <= 1e-4) {
    return base;
  }
  const out = new Float32Array(256);
  for (let i = 0; i < 256; i++) {
    const x = i / 255;
    const wSh = Math.exp(-Math.pow(x - 0.12, 2) / 0.025);
    const wDk = Math.exp(-Math.pow(x - 0.35, 2) / 0.035);
    const wLt = Math.exp(-Math.pow(x - 0.65, 2) / 0.035);
    const wHi = Math.exp(-Math.pow(x - 0.88, 2) / 0.025);
    out[i] = Math.max(0, Math.min(1, base[i] + (sh * wSh + dk * wDk + lt * wLt + hi * wHi) * 0.22));
  }
  return out;
}

function buildPackedCurveTextureFloat(curve: ToneCurve): Float32Array {
  const rgb = compileEffectiveChannelLut(curve, "rgb");
  const red = compileCurveChannel(curve.red);
  const green = compileCurveChannel(curve.green);
  const blue = compileCurveChannel(curve.blue);
  const data = new Float32Array(256 * 4);
  for (let i = 0; i < 256; i++) {
    data[i * 4] = red[i];
    data[i * 4 + 1] = green[i];
    data[i * 4 + 2] = blue[i];
    data[i * 4 + 3] = rgb[i];
  }
  return data;
}

/** Pure helper matching Rust `apply_geometry` output pixel dimensions (post-rotate90 & post-crop). */
export function computeCroppedDimensions(
  imgW: number,
  imgH: number,
  crop: CropTransform,
  ignoreCropRect = false,
): { width: number; height: number; rotW: number; rotH: number } {
  const r90 = ((crop.rotate_90 % 4) + 4) % 4;
  const rotW = r90 % 2 === 1 ? imgH : imgW;
  const rotH = r90 % 2 === 1 ? imgW : imgH;
  if (ignoreCropRect) {
    return { width: Math.max(1, rotW), height: Math.max(1, rotH), rotW, rotH };
  }
  const l = Math.max(0, Math.min(0.98, crop.left));
  const t = Math.max(0, Math.min(0.98, crop.top));
  const r = Math.max(l + 0.02, Math.min(1, crop.right));
  const b = Math.max(t + 0.02, Math.min(1, crop.bottom));
  return {
    width: Math.max(1, Math.round((r - l) * rotW)),
    height: Math.max(1, Math.round((b - t) * rotH)),
    rotW,
    rotH,
  };
}

/** CPU mirror of GLSL `mapUvShared` so WB Eyedropper samples the exact ungraded source pixel! */
export function mapViewportUvToSourceUv(
  uvx: number,
  uvy: number,
  crop: CropTransform,
  imgW: number,
  imgH: number,
  ignoreCropRect = false,
): { u: number; v: number } {
  const r90 = ((crop.rotate_90 % 4) + 4) % 4;
  const rotW = r90 % 2 === 1 ? imgH : imgW;
  const rotH = r90 % 2 === 1 ? imgW : imgH;
  const rotAspect = rotW / Math.max(1, rotH);

  const l = ignoreCropRect ? 0 : crop.left;
  const t = ignoreCropRect ? 0 : crop.top;
  const r = ignoreCropRect ? 1 : crop.right;
  const b = ignoreCropRect ? 1 : crop.bottom;

  const cx = l + (r - l) * uvx;
  const cy = t + (b - t) * uvy;
  let nx = cx * 2 - 1;
  let ny = cy * 2 - 1;

  const pv = (crop.perspective_v / 100) * 0.25;
  const ph = (crop.perspective_h / 100) * 0.25;
  nx /= Math.max(1 + ny * pv, 0.35);
  ny /= Math.max(1 + nx * ph, 0.35);

  const rad = (-crop.straighten * Math.PI) / 180;
  if (Math.abs(rad) > 1e-4) {
    const zoom = 1 + Math.sin(Math.abs(rad)) * 0.45;
    const cs = Math.cos(rad);
    const sn = Math.sin(rad);
    const px = (nx * rotAspect) / zoom;
    const py = ny / zoom;
    const rx = px * cs - py * sn;
    const ry = px * sn + py * cs;
    nx = rx / Math.max(rotAspect, 1e-4);
    ny = ry;
  }

  let mx = nx * 0.5 + 0.5;
  let my = ny * 0.5 + 0.5;
  if (crop.flip_horizontal) mx = 1 - mx;
  if (crop.flip_vertical) my = 1 - my;
  if (r90 === 1) {
    const ox = mx;
    mx = my;
    my = 1 - ox;
  } else if (r90 === 2) {
    mx = 1 - mx;
    my = 1 - my;
  } else if (r90 === 3) {
    const ox = mx;
    mx = 1 - my;
    my = ox;
  }
  return { u: mx, v: my };
}

export interface LiveHistogram {
  r: number[];
  g: number[];
  b: number[];
  luma: number[];
  shadowClip: boolean;
  highlightClip: boolean;
}

interface FboTarget {
  fbo: WebGLFramebuffer;
  tex: WebGLTexture;
  w: number;
  h: number;
  floatFormat: boolean;
}

/** Decode PackBits-style RLE + Base64 R8 alpha mask (exact mirror of Rust vision::decode_alpha_rle_b64). */
export function decodeAlphaRleB64(b64: string, expectedLen: number): Uint8Array | null {
  if (!b64 || !Number.isSafeInteger(expectedLen) || expectedLen <= 0 || expectedLen > 64 * 1024 * 1024) return null;
  try {
    const bin = atob(b64);
    const out = new Uint8Array(expectedLen);
    let i = 0;
    let o = 0;
    const n = bin.length;
    while (i < n && o < expectedLen) {
      const hdr = bin.charCodeAt(i++) & 0xff;
      if ((hdr & 0x80) !== 0) {
        const count = (hdr & 0x7f) + 1;
        if (i >= n) break;
        const val = bin.charCodeAt(i++) & 0xff;
        const take = Math.min(count, expectedLen - o);
        out.fill(val, o, o + take);
        o += take;
      } else {
        const count = hdr + 1;
        const take = Math.min(count, n - i, expectedLen - o);
        for (let k = 0; k < take; k++) {
          out[o++] = bin.charCodeAt(i++) & 0xff;
        }
        if (take < count) i += count - take;
      }
    }
    return out;
  } catch {
    return null;
  }
}

/** Rasterize vector freehand brush strokes into R8 alpha matte (exact mirror of Rust vision::rasterize_brush_strokes). */
export function rasterizeBrushStrokes(
  strokes: BrushStroke[],
  width: number,
  height: number,
  aspect: number,
): Uint8Array {
  const w = Math.max(1, width);
  const h = Math.max(1, height);
  const alpha = new Float32Array(w * h);
  const asp = Math.max(0.1, aspect);

  for (const stroke of strokes) {
    if (!stroke.points || stroke.points.length === 0) continue;
    const rad = Math.max(0.004, Math.min(0.35, stroke.radius));
    const feather = Math.max(0.02, Math.min(1.0, stroke.feather / 100));
    const flow = Math.max(0, Math.min(1, stroke.flow / 100));
    const inner = 1.0 - feather;

    let minX = 1, maxX = 0, minY = 1, maxY = 0;
    for (const pt of stroke.points) {
      if (pt[0] < minX) minX = pt[0];
      if (pt[0] > maxX) maxX = pt[0];
      if (pt[1] < minY) minY = pt[1];
      if (pt[1] > maxY) maxY = pt[1];
    }
    const padX = rad / asp + 0.01;
    const padY = rad + 0.01;
    const x0 = Math.max(0, Math.min(w - 1, Math.floor((minX - padX) * w)));
    const x1 = Math.max(0, Math.min(w - 1, Math.ceil((maxX + padX) * w)));
    const y0 = Math.max(0, Math.min(h - 1, Math.floor((minY - padY) * h)));
    const y1 = Math.max(0, Math.min(h - 1, Math.ceil((maxY + padY) * h)));

    const pts = stroke.points;
    for (let y = y0; y <= y1; y++) {
      const ny = (y + 0.5) / h;
      const row = y * w;
      for (let x = x0; x <= x1; x++) {
        const nx = (x + 0.5) / w;
        let minD = 1e9;
        if (pts.length === 1) {
          const dx = (nx - pts[0][0]) * asp;
          const dy = ny - pts[0][1];
          minD = Math.hypot(dx, dy);
        } else {
          for (let s = 0; s < pts.length - 1; s++) {
            const ax = pts[s][0], ay = pts[s][1];
            const bx = pts[s + 1][0], by = pts[s + 1][1];
            const pax = (nx - ax) * asp;
            const pay = ny - ay;
            const bax = (bx - ax) * asp;
            const bay = by - ay;
            const l2 = bax * bax + bay * bay;
            const t = l2 <= 1e-8 ? 0 : Math.max(0, Math.min(1, (pax * bax + pay * bay) / l2));
            const d = Math.hypot(pax - bax * t, pay - bay * t);
            if (d < minD) minD = d;
          }
        }
        const nd = minD / rad;
        if (nd >= 1.0) continue;
        const raw = Math.max(0, Math.min(1, 1.0 - (nd - inner) / feather));
        const ws = raw * raw * (3.0 - 2.0 * raw) * flow;
        const idx = row + x;
        if (stroke.erase) {
          alpha[idx] *= 1.0 - ws;
        } else if (ws > alpha[idx]) {
          alpha[idx] = ws;
        }
      }
    }
  }

  const out = new Uint8Array(w * h);
  for (let i = 0; i < out.length; i++) {
    out[i] = Math.round(Math.max(0, Math.min(1, alpha[i])) * 255);
  }
  return out;
}

function isPortraitIdentity(p?: PortraitParams): boolean {
  if (!p) return true;
  return (
    p.skin_smooth_low <= 0.5 &&
    p.blemish_remove <= 0.5 &&
    p.dark_circle_remove <= 0.5 &&
    p.skin_tone_even <= 0.5 &&
    p.shine_remove <= 0.5 &&
    p.teeth_whiten <= 0.5 &&
    p.eye_enhance <= 0.5
  );
}

function isRasterBackedMask(m: LocalMask): boolean {
  return m.shape.type === "raster_mask" || m.shape.type === "brush_strokes";
}

function splitMaskBatches(masks: LocalMask[]): LocalMask[][] {
  const batches: LocalMask[][] = [];
  let cur: LocalMask[] = [];
  for (const m of masks) {
    if (isRasterBackedMask(m)) {
      if (cur.length > 0) {
        batches.push(cur);
        cur = [];
      }
      batches.push([m]);
    } else {
      cur.push(m);
      if (cur.length >= MASK_BATCH_SIZE) {
        batches.push(cur);
        cur = [];
      }
    }
  }
  if (cur.length > 0) batches.push(cur);
  return batches;
}

function packMaskBatch(batch: LocalMask[]): {
  meta: Float32Array;
  geom: Float32Array;
  tone: Float32Array;
  color: Float32Array;
  detail: Float32Array;
  combineOp: Int32Array;
} {
  const n = MASK_BATCH_SIZE * 4;
  const meta = new Float32Array(n);
  const geom = new Float32Array(n);
  const tone = new Float32Array(n);
  const color = new Float32Array(n);
  const detail = new Float32Array(n);
  const combineOp = new Int32Array(MASK_BATCH_SIZE);

  batch.forEach((m, i) => {
    const o = i * 4;
    let kind = 0;
    let paramA = 50;
    if (m.shape.type === "linear_gradient") {
      kind = 0;
      geom[o] = m.shape.start_x;
      geom[o + 1] = m.shape.start_y;
      geom[o + 2] = m.shape.end_x;
      geom[o + 3] = m.shape.end_y;
    } else if (m.shape.type === "radial_gradient") {
      kind = 1;
      paramA = m.shape.feather;
      geom[o] = m.shape.center_x;
      geom[o + 1] = m.shape.center_y;
      geom[o + 2] = m.shape.radius_x;
      geom[o + 3] = m.shape.radius_y;
    } else if (m.shape.type === "luminance_range") {
      kind = 2;
      geom[o] = m.shape.min_luma;
      geom[o + 1] = m.shape.max_luma;
      geom[o + 2] = m.shape.smoothness;
    } else if (m.shape.type === "color_range") {
      kind = 3;
      geom[o] = m.shape.target_hue;
      geom[o + 1] = m.shape.hue_range;
      geom[o + 2] = m.shape.min_sat;
    } else if (m.shape.type === "sky_auto") {
      kind = 4;
      geom[o] = m.shape.horizon_y;
      geom[o + 1] = m.shape.feather;
    } else if (m.shape.type === "subject_radial") {
      kind = 5;
      geom[o] = m.shape.center_x;
      geom[o + 1] = m.shape.center_y;
      geom[o + 2] = m.shape.radius;
      geom[o + 3] = m.shape.feather;
    } else {
      kind = 6;
    }
    meta[o] = kind;
    meta[o + 1] = m.inverted ? 1 : 0;
    meta[o + 2] = m.opacity;
    meta[o + 3] = paramA;
    tone[o] = m.exposure;
    tone[o + 1] = m.contrast;
    tone[o + 2] = m.highlights;
    tone[o + 3] = m.shadows;
    color[o] = m.temp;
    color[o + 1] = m.tint;
    color[o + 2] = m.saturation;
    color[o + 3] = m.dehaze;
    detail[o] = m.clarity;
    detail[o + 1] = m.sharpness;
    combineOp[i] = m.combine_op === "subtract" ? 1 : m.combine_op === "intersect" ? 2 : 0;
  });

  return { meta, geom, tone, color, detail, combineOp };
}

export class WebGLPhotoEngine {
  private gl: WebGL2RenderingContext;
  private readonly programs: WebGLProgram[] = [];
  private readonly textures: WebGLTexture[] = [];
  private readonly framebuffers: WebGLFramebuffer[] = [];
  private supportsFloatFbo: boolean;

  private baseProg: WebGLProgram;
  private maskToneProg: WebGLProgram;
  private maskAccumProg: WebGLProgram;
  private blurProg: WebGLProgram;
  private stage2Prog: WebGLProgram;
  private debandProg: WebGLProgram;
  private portraitProg: WebGLProgram;
  private lensBlurProg: WebGLProgram;
  private stage3aProg: WebGLProgram;
  private stage3bProg: WebGLProgram;
  private halThreshProg: WebGLProgram;
  private stage4aProg: WebGLProgram;
  private stage4bProg: WebGLProgram;
  private finalProg: WebGLProgram;

  private imgTex: WebGLTexture;
  private curveTex: WebGLTexture;
  private lutTex: WebGLTexture;
  private rasterMaskTex: WebGLTexture;
  private depthMaskTex: WebGLTexture;
  private overlayRasterTex: WebGLTexture;
  private rasterCache = new Map<string, { w: number; h: number; data: Uint8Array }>();
  private lastDepthKey = "";
  private hasLut = false;
  private lutSize = 2;
  private loadedLutId: string | null = null;
  private imgWidth = 1;
  private imgHeight = 1;

  // High-precision RGBA16F (fallback RGBA8) sequential stage ping-pong FBOs
  private fboStateA: FboTarget;
  private fboStateB: FboTarget;
  private fboBlurA: FboTarget;
  private fboBlurB: FboTarget;
  private fboMaskA: FboTarget;
  private fboMaskB: FboTarget;
  // Tiny 128x128 RGBA8 FBO for instant <0.2ms histogram sampling (eliminates full-res readPixels stalls!)
  private fboHist: FboTarget;
  private histPixels = new Uint8Array(128 * 128 * 4);

  // Offscreen 2D canvas copy of the ungraded source photo for exact Lightroom WB Eyedropper sampling
  private srcSampleCanvas: HTMLCanvasElement;
  private srcSampleCtx: CanvasRenderingContext2D | null;
  private srcSampleW = 0;
  private srcSampleH = 0;

  private uniformCache = new Map<WebGLProgram, Record<string, WebGLUniformLocation | null>>();

  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", {
      preserveDrawingBuffer: true,
      antialias: false,
      alpha: false,
      powerPreference: "high-performance",
    });
    if (!gl) {
      throw new Error("WebGL2 unavailable");
    }
    this.gl = gl;
    // Request Wide Color Display P3 drawing buffer when supported by macOS WebKit/Chromium
    try {
      const glExt = gl as WebGL2RenderingContext & { drawingBufferColorSpace?: string };
      if ("drawingBufferColorSpace" in glExt) {
        glExt.drawingBufferColorSpace = "display-p3";
      }
    } catch {
      // fallback to sRGB silently
    }

    const extColorFloat = gl.getExtension("EXT_color_buffer_float");
    const extColorHalf = gl.getExtension("EXT_color_buffer_half_float");
    this.supportsFloatFbo = Boolean(extColorFloat || extColorHalf);

    try {
      this.baseProg = this.linkProgram(VERT_SRC, BASE_FRAG_SRC);
      this.maskToneProg = this.linkProgram(VERT_SRC, MASK_TONE_FRAG_SRC);
      this.maskAccumProg = this.linkProgram(VERT_SRC, MASK_DETAIL_ACCUM_FRAG_SRC);
      this.blurProg = this.linkProgram(VERT_SRC, BLUR_FRAG_SRC);
      this.stage2Prog = this.linkProgram(VERT_SRC, STAGE2_DETAIL_FRAG_SRC);
      this.debandProg = this.linkProgram(VERT_SRC, DEBAND_FRAG_SRC);
      this.portraitProg = this.linkProgram(VERT_SRC, PORTRAIT_FRAG_SRC);
      this.lensBlurProg = this.linkProgram(VERT_SRC, LENS_BLUR_FRAG_SRC);
      this.stage3aProg = this.linkProgram(VERT_SRC, STAGE3A_CLARITY_FRAG_SRC);
      this.stage3bProg = this.linkProgram(VERT_SRC, STAGE3B_SHARPEN_FRAG_SRC);
      this.halThreshProg = this.linkProgram(VERT_SRC, HALATION_THRESH_FRAG_SRC);
      this.stage4aProg = this.linkProgram(VERT_SRC, STAGE4A_HALATION_FRAG_SRC);
      this.stage4bProg = this.linkProgram(VERT_SRC, STAGE4B_ORTON_FRAG_SRC);
      this.finalProg = this.linkProgram(VERT_SRC, FINAL_STAGE5_FRAG_SRC);

      this.imgTex = this.createTex2D(gl.LINEAR);
      this.curveTex = this.createTex2D(gl.LINEAR);
      this.rasterMaskTex = this.createR8Tex();
      this.depthMaskTex = this.createR8Tex();
      this.overlayRasterTex = this.createR8Tex();

      const lutTex = gl.createTexture();
      if (!lutTex) throw new Error("Failed to create 3D LUT texture");
      this.textures.push(lutTex);
      this.lutTex = lutTex;
      gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
      gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_R, gl.CLAMP_TO_EDGE);
      const idData = new Float32Array([
        0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0,
        0, 0, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1,
      ]);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB16F, 2, 2, 2, 0, gl.RGB, gl.FLOAT, idData);

      this.fboStateA = this.createFbo(4, 4, this.supportsFloatFbo);
      this.fboStateB = this.createFbo(4, 4, this.supportsFloatFbo);
      this.fboBlurA = this.createFbo(4, 4, this.supportsFloatFbo);
      this.fboBlurB = this.createFbo(4, 4, this.supportsFloatFbo);
      this.fboMaskA = this.createFbo(4, 4, this.supportsFloatFbo);
      this.fboMaskB = this.createFbo(4, 4, this.supportsFloatFbo);
      this.fboHist = this.createFbo(128, 128, false);

      this.srcSampleCanvas = document.createElement("canvas");
      this.srcSampleCtx = this.srcSampleCanvas.getContext("2d", { willReadFrequently: true });
    } catch (err) {
      this.dispose();
      throw err;
    }
  }

  private compileShader(type: number, src: string): WebGLShader {
    const gl = this.gl;
    const sh = gl.createShader(type);
    if (!sh) throw new Error("Shader alloc failed");
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      const log = gl.getShaderInfoLog(sh);
      gl.deleteShader(sh);
      throw new Error(log ?? "Shader compile error");
    }
    return sh;
  }

  private linkProgram(vertSrc: string, fragSrc: string): WebGLProgram {
    const gl = this.gl;
    const vs = this.compileShader(gl.VERTEX_SHADER, vertSrc);
    let fs: WebGLShader | null = null;
    try {
      fs = this.compileShader(gl.FRAGMENT_SHADER, fragSrc);
      const prog = gl.createProgram();
      if (!prog) throw new Error("Failed to create WebGL program");
      this.programs.push(prog);
      gl.attachShader(prog, vs);
      gl.attachShader(prog, fs);
      gl.linkProgram(prog);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        throw new Error(gl.getProgramInfoLog(prog) ?? "Shader link failed");
      }
      return prog;
    } finally {
      gl.deleteShader(vs);
      gl.deleteShader(fs);
    }
  }

  private createTex2D(filter: number): WebGLTexture {
    const gl = this.gl;
    const tex = gl.createTexture();
    if (!tex) throw new Error("Texture alloc failed");
    this.textures.push(tex);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return tex;
  }

  private createR8Tex(): WebGLTexture {
    const gl = this.gl;
    const tex = this.createTex2D(gl.LINEAR);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 1, 1, 0, gl.RED, gl.UNSIGNED_BYTE, new Uint8Array([0]));
    return tex;
  }

  private cacheMask(key: string, entry: { w: number; h: number; data: Uint8Array }): void {
    let bytes = key.length * 2 + entry.data.byteLength;
    for (const [id, mask] of this.rasterCache) bytes += id.length * 2 + mask.data.byteLength;
    if (bytes > 32 * 1024 * 1024 || this.rasterCache.size >= 32) this.rasterCache.clear();
    if (entry.data.byteLength + key.length * 2 <= 32 * 1024 * 1024) this.rasterCache.set(key, entry);
  }

  private resolveMaskRaster(mask: LocalMask, aspect: number): { w: number; h: number; data: Uint8Array } | null {
    if (mask.shape.type === "raster_mask") {
      const { width, height, alpha_rle_b64 } = mask.shape;
      if (width <= 0 || height <= 0 || !alpha_rle_b64) return null;
      const key = `r:${width}x${height}:${alpha_rle_b64}`;
      const hit = this.rasterCache.get(key);
      if (hit) return hit;
      const decoded = decodeAlphaRleB64(alpha_rle_b64, width * height);
      if (!decoded) return null;
      const entry = { w: width, h: height, data: decoded };
      this.cacheMask(key, entry);
      return entry;
    }
    if (mask.shape.type === "brush_strokes") {
      const strokes = mask.shape.strokes;
      const key = `b:${aspect.toFixed(3)}:${JSON.stringify(strokes)}`;
      const hit = this.rasterCache.get(key);
      if (hit) return hit;
      const data = rasterizeBrushStrokes(strokes, 256, 256, aspect);
      const entry = { w: 256, h: 256, data };
      this.cacheMask(key, entry);
      return entry;
    }
    return null;
  }

  private uploadMaskToTex(tex: WebGLTexture, mask: LocalMask, aspect: number): void {
    const resolved = this.resolveMaskRaster(mask, aspect);
    if (!resolved) return;
    const gl = this.gl;
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, resolved.w, resolved.h, 0, gl.RED, gl.UNSIGNED_BYTE, resolved.data);
  }

  private allocFboStorage(tex: WebGLTexture, w: number, h: number, useFloat: boolean): void {
    const gl = this.gl;
    gl.bindTexture(gl.TEXTURE_2D, tex);
    if (useFloat) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null);
    } else {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    }
  }

  private createFbo(w: number, h: number, preferFloat: boolean): FboTarget {
    const gl = this.gl;
    const tex = this.createTex2D(gl.LINEAR);
    let floatFormat = preferFloat;
    this.allocFboStorage(tex, w, h, floatFormat);
    const fbo = gl.createFramebuffer();
    if (!fbo) throw new Error("FBO alloc failed");
    this.framebuffers.push(fbo);
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    if (floatFormat && gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
      floatFormat = false;
      this.supportsFloatFbo = false;
      this.allocFboStorage(tex, w, h, false);
    }
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
      throw new Error("Framebuffer incomplete");
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return { fbo, tex, w, h, floatFormat };
  }

  private resizeFboIfNeeded(target: FboTarget, w: number, h: number): void {
    const nw = Math.max(2, Math.round(w));
    const nh = Math.max(2, Math.round(h));
    if (target.w === nw && target.h === nh) return;
    this.allocFboStorage(target.tex, nw, nh, target.floatFormat);
    target.w = nw;
    target.h = nh;
  }

  private unbindTexUnits(): void {
    const gl = this.gl;
    for (let unit = 0; unit <= 5; unit++) {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, null);
    }
  }

  private loc(prog: WebGLProgram, name: string): WebGLUniformLocation | null {
    let map = this.uniformCache.get(prog);
    if (!map) {
      map = {};
      this.uniformCache.set(prog, map);
    }
    if (!(name in map)) {
      map[name] = this.gl.getUniformLocation(prog, name);
    }
    return map[name];
  }

  public setImage(img: HTMLImageElement): void {
    const gl = this.gl;
    this.rasterCache.clear();
    this.imgWidth = img.naturalWidth || img.width || 1;
    this.imgHeight = img.naturalHeight || img.height || 1;
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);

    // Prepare compact ungraded source buffer for accurate WB Eyedropper sampling
    const maxSample = 800;
    const scale = Math.min(1, maxSample / Math.max(this.imgWidth, this.imgHeight));
    this.srcSampleW = Math.max(1, Math.round(this.imgWidth * scale));
    this.srcSampleH = Math.max(1, Math.round(this.imgHeight * scale));
    this.srcSampleCanvas.width = this.srcSampleW;
    this.srcSampleCanvas.height = this.srcSampleH;
    this.srcSampleCtx?.drawImage(img, 0, 0, this.srcSampleW, this.srcSampleH);
  }

  /** Sample a 5x5 average ungraded RGB patch from the source image at viewport UV (0..1). */
  public sampleSourcePatchRgb(
    vx: number,
    vy: number,
    crop: CropTransform,
    ignoreCropRect = false,
  ): { r: number; g: number; b: number } | null {
    if (!this.srcSampleCtx || this.srcSampleW < 1 || this.srcSampleH < 1) return null;
    const { u, v } = mapViewportUvToSourceUv(vx, vy, crop, this.imgWidth, this.imgHeight, ignoreCropRect);
    if (u < 0 || u > 1 || v < 0 || v > 1) return null;
    const cx = Math.floor(u * (this.srcSampleW - 1));
    const cy = Math.floor(v * (this.srcSampleH - 1));
    const x0 = Math.max(0, cx - 2);
    const y0 = Math.max(0, cy - 2);
    const pw = Math.min(5, this.srcSampleW - x0);
    const ph = Math.min(5, this.srcSampleH - y0);
    const data = this.srcSampleCtx.getImageData(x0, y0, pw, ph).data;
    let r = 0;
    let g = 0;
    let b = 0;
    const n = pw * ph;
    for (let i = 0; i < data.length; i += 4) {
      r += data[i];
      g += data[i + 1];
      b += data[i + 2];
    }
    return { r: r / (n * 255), g: g / (n * 255), b: b / (n * 255) };
  }

  public setLut3D(payload: LutTexturePayload | null): void {
    const gl = this.gl;
    if (!payload) {
      this.hasLut = false;
      this.loadedLutId = null;
      return;
    }
    if (this.loadedLutId === payload.id) {
      this.hasLut = true;
      return;
    }
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    const expectedLen = payload.size * payload.size * payload.size * 3;
    if (payload.rgb_f32 && payload.rgb_f32.length === expectedLen) {
      const floats = new Float32Array(payload.rgb_f32);
      gl.texImage3D(
        gl.TEXTURE_3D,
        0,
        gl.RGB16F,
        payload.size,
        payload.size,
        payload.size,
        0,
        gl.RGB,
        gl.FLOAT,
        floats,
      );
    } else {
      const bytes = new Uint8Array(payload.rgb_u8);
      gl.texImage3D(
        gl.TEXTURE_3D,
        0,
        gl.RGB8,
        payload.size,
        payload.size,
        payload.size,
        0,
        gl.RGB,
        gl.UNSIGNED_BYTE,
        bytes,
      );
    }
    this.hasLut = true;
    this.lutSize = payload.size;
    this.loadedLutId = payload.id;
  }

  private runSeparableBlur(
    srcTex: WebGLTexture,
    ping: FboTarget,
    pong: FboTarget,
    radiusPx: number,
    passes: number,
  ): void {
    const gl = this.gl;
    gl.useProgram(this.blurProg);
    gl.viewport(0, 0, ping.w, ping.h);

    let currentSrc = srcTex;
    const stepScale = Math.max(0.5, radiusPx / 4.0);
    for (let p = 0; p < passes; p++) {
      // Horizontal: currentSrc -> ping
      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, ping.fbo);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, currentSrc);
      gl.uniform1i(this.loc(this.blurProg, "u_src"), 0);
      gl.uniform2f(this.loc(this.blurProg, "u_dir"), stepScale / ping.w, 0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

      // Vertical: ping -> pong
      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, pong.fbo);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, ping.tex);
      gl.uniform2f(this.loc(this.blurProg, "u_dir"), 0, stepScale / pong.h);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

      currentSrc = pong.tex;
    }
  }

  private accumulateMaskDetail(
    curColorTex: WebGLTexture,
    masks: LocalMask[],
    channelMode: 0 | 1,
    effL: number,
    effT: number,
    effR: number,
    effB: number,
    cropMode: boolean,
    outW: number,
    outH: number,
    aspect: number,
  ): WebGLTexture {
    const gl = this.gl;
    this.resizeFboIfNeeded(this.fboMaskA, outW, outH);
    this.resizeFboIfNeeded(this.fboMaskB, outW, outH);

    let readTarget = this.fboMaskB;
    let writeTarget = this.fboMaskA;
    let hasPrev = false;

    const batches = splitMaskBatches(masks);
    gl.useProgram(this.maskAccumProg);
    gl.viewport(0, 0, outW, outH);
    gl.uniform1i(this.loc(this.maskAccumProg, "u_channelMode"), channelMode);
    gl.uniform4f(this.loc(this.maskAccumProg, "u_effectCropRect"), effL, effT, effR, effB);
    gl.uniform1f(this.loc(this.maskAccumProg, "u_inCropMode"), cropMode ? 1.0 : 0.0);

    for (const batch of batches) {
      const packed = packMaskBatch(batch);
      if (batch.length === 1 && isRasterBackedMask(batch[0])) {
        this.uploadMaskToTex(this.rasterMaskTex, batch[0], aspect);
      }

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, writeTarget.fbo);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, curColorTex);
      gl.uniform1i(this.loc(this.maskAccumProg, "u_curColor"), 0);

      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, hasPrev ? readTarget.tex : curColorTex);
      gl.uniform1i(this.loc(this.maskAccumProg, "u_prevAccum"), 1);
      gl.uniform1f(this.loc(this.maskAccumProg, "u_hasPrev"), hasPrev ? 1.0 : 0.0);

      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, this.rasterMaskTex);
      gl.uniform1i(this.loc(this.maskAccumProg, "u_rasterMask"), 2);

      gl.activeTexture(gl.TEXTURE3);
      gl.bindTexture(gl.TEXTURE_2D, hasPrev ? readTarget.tex : this.rasterMaskTex);
      gl.uniform1i(this.loc(this.maskAccumProg, "u_prevMask"), 3);
      gl.uniform1f(this.loc(this.maskAccumProg, "u_hasPrevMask"), hasPrev ? 1.0 : 0.0);

      gl.uniform1i(this.loc(this.maskAccumProg, "u_maskCount"), batch.length);
      gl.uniform4fv(this.loc(this.maskAccumProg, "u_maskMeta"), packed.meta);
      gl.uniform4fv(this.loc(this.maskAccumProg, "u_maskGeom"), packed.geom);
      gl.uniform4fv(this.loc(this.maskAccumProg, "u_maskDetail"), packed.detail);
      gl.uniform1iv(this.loc(this.maskAccumProg, "u_combineOp"), packed.combineOp);

      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

      const tmp = readTarget;
      readTarget = writeTarget;
      writeTarget = tmp;
      hasPrev = true;
    }

    return readTarget.tex;
  }

  public setWideGamut(enabled: boolean): void {
    try {
      const glExt = this.gl as WebGL2RenderingContext & { drawingBufferColorSpace?: string };
      if ("drawingBufferColorSpace" in glExt) {
        glExt.drawingBufferColorSpace = enabled ? "display-p3" : "srgb";
      }
    } catch {
      // ignore unsupported browser color space
    }
  }

  /**
   * Smart Auto-Donor Search for Spot Healing (Lightroom/Photoshop content-aware donor selection).
   * Scans 36 candidate patches around (vx, vy) on the live 128x128 post-crop GPU frame buffer,
   * scoring perimeter-ring color match + interior smoothness so Heal automatically samples clean
   * matching background/skin instead of blindly jumping to x + 0.08.
   */
  public findBestHealDonor(vx: number, vy: number, radius: number): [number, number] {
    const hw = this.fboHist.w;
    const hh = this.fboHist.h;
    const px = this.histPixels;
    if (!px || px.length < hw * hh * 4 || hw < 16 || hh < 16) {
      const dx = vx > 0.84 ? -Math.max(radius * 2.4, 0.06) : Math.max(radius * 2.4, 0.06);
      return [Math.max(0.03, Math.min(0.97, vx + dx)), vy];
    }

    const sampleRgb = (nx: number, ny: number): [number, number, number] => {
      const ix = Math.max(0, Math.min(hw - 1, Math.round(nx * (hw - 1))));
      // WebGL readPixels row 0 is bottom -> flip Y to top-down normalized coordinates
      const iy = Math.max(0, Math.min(hh - 1, hh - 1 - Math.round(ny * (hh - 1))));
      const o = (iy * hw + ix) * 4;
      return [px[o] / 255, px[o + 1] / 255, px[o + 2] / 255];
    };

    const canvas = this.gl.canvas as HTMLCanvasElement;
    const aspect = Math.max(0.25, canvas.width / Math.max(1, canvas.height));
    const r = Math.max(0.012, Math.min(0.18, radius));
    const ringR = Math.max(r * 1.18, 0.02);

    // Measure 8-tap target perimeter color around (vx, vy)
    let tr = 0;
    let tg = 0;
    let tb = 0;
    const targetRing: Array<[number, number, number]> = [];
    for (let k = 0; k < 8; k++) {
      const a = (k * Math.PI) / 4;
      const sx = vx + (Math.cos(a) * ringR) / aspect;
      const sy = vy + Math.sin(a) * ringR;
      const c = sampleRgb(sx, sy);
      targetRing.push(c);
      tr += c[0];
      tg += c[1];
      tb += c[2];
    }
    tr /= 8;
    tg /= 8;
    tb /= 8;

    let bestX = vx > 0.82 ? vx - Math.max(r * 2.4, 0.06) : vx + Math.max(r * 2.4, 0.06);
    let bestY = vy;
    let bestScore = Number.POSITIVE_INFINITY;

    const ringMults = [2.15, 3.2, 4.6];
    for (let mi = 0; mi < ringMults.length; mi++) {
      const dist = Math.max(r * ringMults[mi], 0.032 + mi * 0.022);
      for (let k = 0; k < 12; k++) {
        const angle = (k * Math.PI * 2) / 12 + mi * 0.26;
        const cx = vx + (Math.cos(angle) * dist) / aspect;
        const cy = vy + Math.sin(angle) * dist;
        if (cx < 0.03 || cx > 0.97 || cy < 0.03 || cy > 0.97) continue;

        // Candidate interior center + 8-tap perimeter
        const center = sampleRgb(cx, cy);
        let cr = 0;
        let cg = 0;
        let cb = 0;
        let ringMatchErr = 0;
        let interiorVar = 0;
        for (let t = 0; t < 8; t++) {
          const a = (t * Math.PI) / 4;
          const p = sampleRgb(
            cx + (Math.cos(a) * ringR * 0.85) / aspect,
            cy + Math.sin(a) * ringR * 0.85,
          );
          cr += p[0];
          cg += p[1];
          cb += p[2];
          const dr = p[0] - targetRing[t][0];
          const dg = p[1] - targetRing[t][1];
          const db = p[2] - targetRing[t][2];
          ringMatchErr += dr * dr + dg * dg + db * db;
          const vr = p[0] - center[0];
          const vg = p[1] - center[1];
          const vb = p[2] - center[2];
          interiorVar += vr * vr + vg * vg + vb * vb;
        }
        cr /= 8;
        cg /= 8;
        cb /= 8;

        const meanDiff = (cr - tr) ** 2 + (cg - tg) ** 2 + (cb - tb) ** 2;
        const centerToRingDiff =
          (center[0] - tr) ** 2 + (center[1] - tg) ** 2 + (center[2] - tb) ** 2;
        // Prefer patches whose interior AND perimeter cleanly match the target boundary & are uniform
        const score =
          meanDiff * 4.2 +
          centerToRingDiff * 3.4 +
          (ringMatchErr / 8) * 1.4 +
          (interiorVar / 8) * 1.8 +
          mi * 0.004;

        if (score < bestScore) {
          bestScore = score;
          bestX = cx;
          bestY = cy;
        }
      }
    }

    return [
      Math.max(0.02, Math.min(0.98, bestX)),
      Math.max(0.02, Math.min(0.98, bestY)),
    ];
  }

  public getLastScopeFrame(): ScopeFrame | null {
    if (!this.histPixels || this.histPixels.length === 0) return null;
    return {
      width: this.fboHist.w,
      height: this.fboHist.h,
      pixels: new Uint8Array(this.histPixels),
    };
  }

  public render(
    params: DevelopParams,
    compareMode: CompareMode,
    splitPos: number,
    showClipping: boolean,
    cropMode = false,
    overlayMask: LocalMask | null = null,
    softProofMode: SoftProofMode = "off",
    showGamutWarning = false,
    hdrEdr = false,
  ): void {
    const gl = this.gl;
    const canvas = gl.canvas as HTMLCanvasElement;

    // Dynamically match canvas pixel buffer to exact rotated + cropped output dimensions (ZERO distortion!)
    const dims = computeCroppedDimensions(this.imgWidth, this.imgHeight, params.crop, cropMode);
    if (canvas.width !== dims.width || canvas.height !== dims.height) {
      canvas.width = dims.width;
      canvas.height = dims.height;
    }
    const outW = canvas.width;
    const outH = canvas.height;
    const minDim = Math.min(outW, outH);
    const rotAspect = dims.rotW / Math.max(1, dims.rotH);

    // Resize working state FBOs only when dimensions change
    this.resizeFboIfNeeded(this.fboStateA, outW, outH);
    this.resizeFboIfNeeded(this.fboStateB, outW, outH);

    // ALL active masks (unlimited — analytic + Apple Vision ANE raster + freehand brush!)
    const activeMasks = params.masks.filter((m) => m.enabled);
    const hasMaskClarity = activeMasks.some((m) => Math.abs(m.clarity) > 1e-3);
    const hasMaskSharpness = activeMasks.some((m) => Math.abs(m.sharpness) > 1e-3);

    const needStage2 =
      params.detail.noise_luminance > 1e-3 ||
      params.detail.noise_color > 1e-3 ||
      params.detail.skin_smooth > 1e-3 ||
      params.effects.chromatic_fix > 1e-3;
    const needDeband = (params.detail.deband ?? 0) > 0.5;
    const needPortrait = !isPortraitIdentity(params.portrait);
    const needLensBlur = Boolean(params.lens_blur?.enabled && params.lens_blur.blur_amount > 0.5);
    const needClarity = Math.abs(params.clarity) > 1e-3 || hasMaskClarity;
    const needTexture = Math.abs(params.texture) > 1e-3;
    const needSharpen = params.detail.sharpen_amount > 1e-3 || hasMaskSharpness;
    const needStage3b = needTexture || needSharpen;
    const needHalation = params.effects.halation > 1e-3;
    const needOrton = params.effects.orton_glow > 1e-3;

    if (needStage2 || needPortrait || needClarity || needStage3b || needHalation || needOrton) {
      this.resizeFboIfNeeded(this.fboBlurA, outW, outH);
      this.resizeFboIfNeeded(this.fboBlurB, outW, outH);
    }

    // Upload high-precision RGBA16F 256x1 Tone Curve LUT texture
    const curveFloats = buildPackedCurveTextureFloat(params.tone_curve);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, 256, 1, 0, gl.RGBA, gl.FLOAT, curveFloats);

    const cropL = cropMode ? 0 : params.crop.left;
    const cropT = cropMode ? 0 : params.crop.top;
    const cropR = cropMode ? 1 : params.crop.right;
    const cropB = cropMode ? 1 : params.crop.bottom;
    const effL = Math.max(0, Math.min(0.98, params.crop.left));
    const effT = Math.max(0, Math.min(0.98, params.crop.top));
    const effR = Math.max(effL + 0.02, Math.min(1, params.crop.right));
    const effB = Math.max(effT + 0.02, Math.min(1, params.crop.bottom));
    const croppedDims = computeCroppedDimensions(this.imgWidth, this.imgHeight, params.crop, false);
    const healAspect = croppedDims.width / Math.max(1, croppedDims.height);
    const straightenRad = (params.crop.straighten * Math.PI) / 180;

    let cur = this.fboStateA;
    let next = this.fboStateB;
    const swap = () => {
      const t = cur;
      cur = next;
      next = t;
    };

    // ─── STAGE 1a: Base Global Color Grade + Spot Healing -> cur ───
    this.unbindTexUnits();
    gl.bindFramebuffer(gl.FRAMEBUFFER, cur.fbo);
    gl.viewport(0, 0, outW, outH);
    gl.useProgram(this.baseProg);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    gl.uniform1i(this.loc(this.baseProg, "u_image"), 0);

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.uniform1i(this.loc(this.baseProg, "u_curveLut"), 1);

    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.uniform1i(this.loc(this.baseProg, "u_lut3d"), 2);

    gl.uniform1f(this.loc(this.baseProg, "u_hasLut"), params.lut_id && this.hasLut ? 1.0 : 0.0);
    gl.uniform1f(this.loc(this.baseProg, "u_lutSize"), this.lutSize);
    gl.uniform1f(this.loc(this.baseProg, "u_lutIntensity"), params.lut_intensity);

    gl.uniform4f(this.loc(this.baseProg, "u_cropRect"), cropL, cropT, cropR, cropB);
    gl.uniform4f(this.loc(this.baseProg, "u_effectCropRect"), effL, effT, effR, effB);
    gl.uniform1f(this.loc(this.baseProg, "u_inCropMode"), cropMode ? 1.0 : 0.0);
    const lensDist = params.effects.lens_distortion ?? 0;
    gl.uniform4f(
      this.loc(this.baseProg, "u_geom"),
      straightenRad,
      params.crop.perspective_v,
      params.crop.perspective_h,
      lensDist,
    );
    gl.uniform1i(this.loc(this.baseProg, "u_rot90"), params.crop.rotate_90);
    gl.uniform1i(this.loc(this.baseProg, "u_flipH"), params.crop.flip_horizontal ? 1 : 0);
    gl.uniform1i(this.loc(this.baseProg, "u_flipV"), params.crop.flip_vertical ? 1 : 0);
    gl.uniform1f(this.loc(this.baseProg, "u_rotAspect"), rotAspect);

    gl.uniform4f(
      this.loc(this.baseProg, "u_basic1"),
      params.temperature,
      params.tint,
      params.exposure,
      params.contrast,
    );
    gl.uniform4f(
      this.loc(this.baseProg, "u_basic2"),
      params.highlights,
      params.shadows,
      params.whites,
      params.blacks,
    );
    gl.uniform4f(
      this.loc(this.baseProg, "u_presence"),
      params.texture,
      params.clarity,
      params.dehaze,
      params.vibrance,
    );
    gl.uniform4f(
      this.loc(this.baseProg, "u_satBw"),
      params.saturation,
      params.black_and_white ? 1.0 : 0.0,
      params.effects.fade,
      params.linear_color_science ? 1.0 : 0.0,
    );

    const hslArr = (h: DevelopParams["hsl"]["hue"]) =>
      new Float32Array([h.red, h.orange, h.yellow, h.green, h.aqua, h.blue, h.purple, h.magenta]);
    gl.uniform1fv(this.loc(this.baseProg, "u_hslHue"), hslArr(params.hsl.hue));
    gl.uniform1fv(this.loc(this.baseProg, "u_hslSat"), hslArr(params.hsl.saturation));
    gl.uniform1fv(this.loc(this.baseProg, "u_hslLum"), hslArr(params.hsl.luminance));
    gl.uniform1fv(this.loc(this.baseProg, "u_bwMix"), hslArr(params.bw_mix));

    const cg = params.color_grading;
    gl.uniform4f(this.loc(this.baseProg, "u_cgShadows"), cg.shadows.hue, cg.shadows.saturation, cg.shadows.luminance, cg.blending);
    gl.uniform4f(this.loc(this.baseProg, "u_cgMidtones"), cg.midtones.hue, cg.midtones.saturation, cg.midtones.luminance, cg.balance);
    gl.uniform4f(this.loc(this.baseProg, "u_cgHighlights"), cg.highlights.hue, cg.highlights.saturation, cg.highlights.luminance, 0);
    gl.uniform4f(this.loc(this.baseProg, "u_cgGlobal"), cg.global.hue, cg.global.saturation, cg.global.luminance, 0);

    const cal = params.calibration;
    gl.uniform4f(this.loc(this.baseProg, "u_cal1"), cal.shadow_tint, cal.red_hue, cal.red_saturation, cal.green_hue);
    gl.uniform4f(
      this.loc(this.baseProg, "u_cal2"),
      cal.green_saturation,
      cal.blue_hue,
      cal.blue_saturation,
      params.effects.lens_vignette ?? 0,
    );

    const activePoints = (params.point_colors ?? []).filter((sw) => sw.enabled).slice(0, 8);
    const pointSrc = new Float32Array(32);
    const pointShift = new Float32Array(32);
    const pointRange = new Float32Array(32);
    activePoints.forEach((sw, i) => {
      const o = i * 4;
      pointSrc[o] = sw.src_hue;
      pointSrc[o + 1] = sw.src_sat;
      pointSrc[o + 2] = sw.src_lum;
      pointSrc[o + 3] = sw.range;
      pointShift[o] = sw.hue_shift;
      pointShift[o + 1] = sw.sat_shift;
      pointShift[o + 2] = sw.lum_shift;
      pointShift[o + 3] = 0;
      pointRange[o] = sw.hue_range;
      pointRange[o + 1] = sw.sat_range;
      pointRange[o + 2] = sw.lum_range;
      pointRange[o + 3] = 0;
    });
    gl.uniform1i(this.loc(this.baseProg, "u_pointCount"), activePoints.length);
    gl.uniform4fv(this.loc(this.baseProg, "u_pointSrc"), pointSrc);
    gl.uniform4fv(this.loc(this.baseProg, "u_pointShift"), pointShift);
    gl.uniform4fv(this.loc(this.baseProg, "u_pointRange"), pointRange);

    const activeHeals = (params.heal_spots ?? []).slice(0, 64);
    const healPos = new Float32Array(256);
    const healMeta = new Float32Array(256);
    activeHeals.forEach((h, i) => {
      const o = i * 4;
      healPos[o] = h.x;
      healPos[o + 1] = h.y;
      healPos[o + 2] = h.source_x;
      healPos[o + 3] = h.source_y;
      healMeta[o] = h.radius;
      healMeta[o + 1] = h.feather;
      healMeta[o + 2] = h.opacity;
      healMeta[o + 3] = h.heal_mode ? 1.0 : 0.0;
    });
    gl.uniform1i(this.loc(this.baseProg, "u_healCount"), activeHeals.length);
    gl.uniform1f(this.loc(this.baseProg, "u_outAspect"), healAspect);
    gl.uniform4fv(this.loc(this.baseProg, "u_healPos"), healPos);
    gl.uniform4fv(this.loc(this.baseProg, "u_healMeta"), healMeta);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    // ─── STAGE 1b: Unlimited Local Mask Tone/Color (Analytic + AI Vision Raster + Brush + Add/Sub/Int) ───
    if (activeMasks.length > 0) {
      const batches = splitMaskBatches(activeMasks);
      const anyCombine = activeMasks.some((m) => m.combine_op === "subtract" || m.combine_op === "intersect");
      if (anyCombine && batches.length > 1) {
        this.resizeFboIfNeeded(this.fboMaskA, outW, outH);
        this.resizeFboIfNeeded(this.fboMaskB, outW, outH);
      }
      let prevMaskFbo = this.fboMaskA;
      let prevMaskWrite = this.fboMaskB;
      let hasPrevMask = false;

      for (let bIdx = 0; bIdx < batches.length; bIdx++) {
        const batch = batches[bIdx];
        const packed = packMaskBatch(batch);
        if (batch.length === 1 && isRasterBackedMask(batch[0])) {
          this.uploadMaskToTex(this.rasterMaskTex, batch[0], healAspect);
        }

        // If the NEXT batch starts with subtract/intersect, capture this batch's trailing mask weight first
        const needExportPrev =
          anyCombine &&
          bIdx + 1 < batches.length &&
          (batches[bIdx + 1][0].combine_op === "subtract" || batches[bIdx + 1][0].combine_op === "intersect");
        if (needExportPrev) {
          this.unbindTexUnits();
          gl.bindFramebuffer(gl.FRAMEBUFFER, prevMaskWrite.fbo);
          gl.viewport(0, 0, outW, outH);
          gl.useProgram(this.maskAccumProg);
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, cur.tex);
          gl.uniform1i(this.loc(this.maskAccumProg, "u_curColor"), 0);
          gl.activeTexture(gl.TEXTURE1);
          gl.bindTexture(gl.TEXTURE_2D, cur.tex);
          gl.uniform1i(this.loc(this.maskAccumProg, "u_prevAccum"), 1);
          gl.uniform1f(this.loc(this.maskAccumProg, "u_hasPrev"), 0.0);
          gl.activeTexture(gl.TEXTURE2);
          gl.bindTexture(gl.TEXTURE_2D, this.rasterMaskTex);
          gl.uniform1i(this.loc(this.maskAccumProg, "u_rasterMask"), 2);
          gl.activeTexture(gl.TEXTURE3);
          gl.bindTexture(gl.TEXTURE_2D, hasPrevMask ? prevMaskFbo.tex : this.rasterMaskTex);
          gl.uniform1i(this.loc(this.maskAccumProg, "u_prevMask"), 3);
          gl.uniform1f(this.loc(this.maskAccumProg, "u_hasPrevMask"), hasPrevMask ? 1.0 : 0.0);
          gl.uniform1i(this.loc(this.maskAccumProg, "u_channelMode"), 2);
          gl.uniform4f(this.loc(this.maskAccumProg, "u_effectCropRect"), effL, effT, effR, effB);
          gl.uniform1f(this.loc(this.maskAccumProg, "u_inCropMode"), cropMode ? 1.0 : 0.0);
          gl.uniform1i(this.loc(this.maskAccumProg, "u_maskCount"), batch.length);
          gl.uniform4fv(this.loc(this.maskAccumProg, "u_maskMeta"), packed.meta);
          gl.uniform4fv(this.loc(this.maskAccumProg, "u_maskGeom"), packed.geom);
          gl.uniform4fv(this.loc(this.maskAccumProg, "u_maskDetail"), packed.detail);
          gl.uniform1iv(this.loc(this.maskAccumProg, "u_combineOp"), packed.combineOp);
          gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        }

        this.unbindTexUnits();
        gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
        gl.viewport(0, 0, outW, outH);
        gl.useProgram(this.maskToneProg);
        gl.uniform4f(this.loc(this.maskToneProg, "u_effectCropRect"), effL, effT, effR, effB);
        gl.uniform1f(this.loc(this.maskToneProg, "u_inCropMode"), cropMode ? 1.0 : 0.0);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, cur.tex);
        gl.uniform1i(this.loc(this.maskToneProg, "u_src"), 0);
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, this.rasterMaskTex);
        gl.uniform1i(this.loc(this.maskToneProg, "u_rasterMask"), 1);
        gl.activeTexture(gl.TEXTURE2);
        gl.bindTexture(gl.TEXTURE_2D, hasPrevMask ? prevMaskFbo.tex : this.rasterMaskTex);
        gl.uniform1i(this.loc(this.maskToneProg, "u_prevMask"), 2);
        gl.uniform1f(this.loc(this.maskToneProg, "u_hasPrevMask"), hasPrevMask ? 1.0 : 0.0);
        gl.uniform1i(this.loc(this.maskToneProg, "u_maskCount"), batch.length);
        gl.uniform4fv(this.loc(this.maskToneProg, "u_maskMeta"), packed.meta);
        gl.uniform4fv(this.loc(this.maskToneProg, "u_maskGeom"), packed.geom);
        gl.uniform4fv(this.loc(this.maskToneProg, "u_maskTone"), packed.tone);
        gl.uniform4fv(this.loc(this.maskToneProg, "u_maskColor"), packed.color);
        gl.uniform1iv(this.loc(this.maskToneProg, "u_combineOp"), packed.combineOp);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        swap();

        if (needExportPrev) {
          const t = prevMaskFbo;
          prevMaskFbo = prevMaskWrite;
          prevMaskWrite = t;
          hasPrevMask = true;
        }
      }
    }

    // ─── STAGE 2: Edge-Preserving Denoise, Portrait Skin Smooth & Chromatic Defringe ───
    if (needStage2) {
      const smoothR = Math.max(1.0, Math.min(12.0, minDim * 0.004));
      this.runSeparableBlur(cur.tex, this.fboBlurA, this.fboBlurB, smoothR, 1);

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.stage2Prog);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.stage2Prog, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBlurB.tex);
      gl.uniform1i(this.loc(this.stage2Prog, "u_blur"), 1);
      gl.uniform4f(
        this.loc(this.stage2Prog, "u_stage2"),
        Math.max(0, Math.min(1, params.detail.noise_luminance / 100.0)),
        Math.max(0, Math.min(1, params.detail.noise_color / 100.0)),
        Math.max(0, Math.min(1, params.detail.skin_smooth / 100.0)),
        Math.max(0, Math.min(1, params.effects.chromatic_fix / 100.0)),
      );
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 2b: Edge-Preserving Smart Deband / Deposterize (bit-exact Rust match!) ───
    if (needDeband) {
      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.debandProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.debandProg, "u_src"), 0);
      gl.uniform4f(this.loc(this.debandProg, "u_deband"), params.detail.deband ?? 0, outW, outH, 0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 2c: Evoto-Class 2-Band Frequency Separation AI Portrait Studio ───
    if (needPortrait && params.portrait) {
      const p = params.portrait;
      const lowRad = Math.max(2, Math.min(16, Math.round(minDim * 0.012)));
      const fineRad = Math.max(1, Math.floor(lowRad / 3));
      this.runSeparableBlur(cur.tex, this.fboBlurA, this.fboBlurB, lowRad, 1);

      let midTex = this.fboBlurB.tex;
      if (p.blemish_remove > 0.5 || p.eye_enhance > 0.5 || p.skin_smooth_low > 0.5) {
        this.resizeFboIfNeeded(this.fboMaskA, outW, outH);
        this.resizeFboIfNeeded(this.fboMaskB, outW, outH);
        this.runSeparableBlur(cur.tex, this.fboMaskA, this.fboMaskB, fineRad, 1);
        midTex = this.fboMaskB.tex;
      }

      const faces = (p.face_boxes ?? []).slice(0, 8);
      const faceArr = new Float32Array(32);
      faces.forEach((fb, i) => {
        faceArr[i * 4] = fb[0];
        faceArr[i * 4 + 1] = fb[1];
        faceArr[i * 4 + 2] = fb[2];
        faceArr[i * 4 + 3] = fb[3];
      });

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.portraitProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.portraitProg, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBlurB.tex);
      gl.uniform1i(this.loc(this.portraitProg, "u_lowBand"), 1);
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, midTex);
      gl.uniform1i(this.loc(this.portraitProg, "u_midBand"), 2);
      gl.uniform4f(
        this.loc(this.portraitProg, "u_portraitA"),
        Math.max(0, Math.min(1, p.skin_smooth_low / 100)),
        Math.max(0, Math.min(1, p.skin_texture_keep / 100)),
        Math.max(0, Math.min(1, p.blemish_remove / 100)),
        Math.max(0, Math.min(1, p.dark_circle_remove / 100)),
      );
      gl.uniform4f(
        this.loc(this.portraitProg, "u_portraitB"),
        Math.max(0, Math.min(1, p.skin_tone_even / 100)),
        Math.max(0, Math.min(1, p.shine_remove / 100)),
        Math.max(0, Math.min(1, p.teeth_whiten / 100)),
        Math.max(0, Math.min(1, p.eye_enhance / 100)),
      );
      gl.uniform4f(this.loc(this.portraitProg, "u_targetSkin"), 0.76, 0.58, 0.48, faces.length);
      gl.uniform4fv(this.loc(this.portraitProg, "u_faceBoxes"), faceArr);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 3a: Global + Unlimited Local Mask Clarity ───
    if (needClarity) {
      const clarityR = Math.max(2.5, Math.min(48.0, minDim * 0.014));
      this.runSeparableBlur(cur.tex, this.fboBlurA, this.fboBlurB, clarityR, 2);

      let maskClarityTex = cur.tex;
      if (hasMaskClarity) {
        maskClarityTex = this.accumulateMaskDetail(
          cur.tex,
          activeMasks,
          0,
          effL,
          effT,
          effR,
          effB,
          cropMode,
          outW,
          outH,
          healAspect,
        );
      }

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.stage3aProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.stage3aProg, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBlurB.tex);
      gl.uniform1i(this.loc(this.stage3aProg, "u_lowBlur"), 1);
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, maskClarityTex);
      gl.uniform1i(this.loc(this.stage3aProg, "u_maskAccum"), 2);
      gl.uniform1f(this.loc(this.stage3aProg, "u_globalClarity"), (params.clarity / 100.0) * 0.62);
      gl.uniform1f(this.loc(this.stage3aProg, "u_hasMaskAccum"), hasMaskClarity ? 1.0 : 0.0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 3b: Texture + Edge-Masked Unsharp Mask + Unlimited Local Mask Sharpness ───
    if (needStage3b) {
      const shRad = Math.max(0.5, Math.min(3.0, params.detail.sharpen_radius));
      const scaleRad = Math.max(0.75, Math.min(4.0, minDim / 900.0));
      const fineR = Math.max(0.8, Math.min(14.0, shRad * 1.6 * scaleRad));
      this.runSeparableBlur(cur.tex, this.fboBlurA, this.fboBlurB, fineR, 1);

      let maskSharpTex = cur.tex;
      if (hasMaskSharpness) {
        maskSharpTex = this.accumulateMaskDetail(
          cur.tex,
          activeMasks,
          1,
          effL,
          effT,
          effR,
          effB,
          cropMode,
          outW,
          outH,
          healAspect,
        );
      }

      const texAmt = (params.texture / 100.0) * 0.45;
      const detailFactor = 0.65 + Math.max(0, Math.min(1, params.detail.sharpen_detail / 100.0)) * 0.70;
      const shAmt = (params.detail.sharpen_amount / 100.0) * detailFactor;
      const maskThresh = (params.detail.sharpen_masking / 100.0) * 0.08;

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.stage3bProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.stage3bProg, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBlurB.tex);
      gl.uniform1i(this.loc(this.stage3bProg, "u_fineBlur"), 1);
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, maskSharpTex);
      gl.uniform1i(this.loc(this.stage3bProg, "u_maskAccum"), 2);
      gl.uniform4f(
        this.loc(this.stage3bProg, "u_sharpParams"),
        texAmt,
        shAmt,
        maskThresh,
        hasMaskSharpness ? 1.0 : 0.0,
      );
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 3c: Optical AI Lens Blur (5/7/9-blade Bokeh + Cat's Eye + Specular Bloom) ───
    if (needLensBlur && params.lens_blur) {
      const lb = params.lens_blur;
      let hasDepth = false;
      if (lb.depth_mask_rle_b64 && lb.depth_mask_w > 0 && lb.depth_mask_h > 0) {
        hasDepth = true;
        const dKey = `${lb.depth_mask_w}x${lb.depth_mask_h}:${lb.depth_mask_rle_b64}`;
        if (dKey !== this.lastDepthKey) {
          const decoded = decodeAlphaRleB64(lb.depth_mask_rle_b64, lb.depth_mask_w * lb.depth_mask_h);
          if (decoded) {
            gl.bindTexture(gl.TEXTURE_2D, this.depthMaskTex);
            gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
            gl.texImage2D(
              gl.TEXTURE_2D,
              0,
              gl.R8,
              lb.depth_mask_w,
              lb.depth_mask_h,
              0,
              gl.RED,
              gl.UNSIGNED_BYTE,
              decoded,
            );
            this.lastDepthKey = dKey;
          } else {
            hasDepth = false;
          }
        }
      }

      const maxRad = Math.max(1.5, Math.min(18.0, (lb.blur_amount / 100.0) * (minDim * 0.022)));
      const blades = lb.blade_count === 5 ? 5 : lb.blade_count === 7 ? 7 : 9;

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.lensBlurProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.lensBlurProg, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.depthMaskTex);
      gl.uniform1i(this.loc(this.lensBlurProg, "u_depthMask"), 1);
      gl.uniform4f(
        this.loc(this.lensBlurProg, "u_blurA"),
        maxRad,
        Math.max(0, Math.min(1, lb.focal_distance)),
        blades,
        Math.max(0, Math.min(1, lb.cats_eye / 100.0)),
      );
      gl.uniform4f(
        this.loc(this.lensBlurProg, "u_blurB"),
        Math.max(0, Math.min(1, lb.specular_bloom / 100.0)),
        hasDepth ? 1.0 : 0.0,
        1.0 / Math.max(1, outW),
        1.0 / Math.max(1, outH),
      );
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 4a: 35mm Optical Halation ───
    const glowR = Math.max(3.0, Math.min(56.0, minDim * 0.016));
    if (needHalation) {
      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboBlurB.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.halThreshProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.halThreshProg, "u_src"), 0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

      this.runSeparableBlur(this.fboBlurB.tex, this.fboBlurA, this.fboBlurB, glowR, 2);

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.stage4aProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.stage4aProg, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBlurB.tex);
      gl.uniform1i(this.loc(this.stage4aProg, "u_bloom"), 1);
      gl.uniform1f(this.loc(this.stage4aProg, "u_halScale"), (params.effects.halation / 100.0) * 0.75);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 4b: Orton Dream Glow ───
    if (needOrton) {
      this.runSeparableBlur(cur.tex, this.fboBlurA, this.fboBlurB, glowR, 2);

      this.unbindTexUnits();
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(this.stage4bProg);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, cur.tex);
      gl.uniform1i(this.loc(this.stage4bProg, "u_src"), 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBlurB.tex);
      gl.uniform1i(this.loc(this.stage4bProg, "u_bloom"), 1);
      gl.uniform1f(this.loc(this.stage4bProg, "u_ortScale"), (params.effects.orton_glow / 100.0) * 0.55);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      swap();
    }

    // ─── STAGE 5: Final Composite to Screen Canvas ───
    this.unbindTexUnits();
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, outW, outH);
    gl.useProgram(this.finalProg);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    gl.uniform1i(this.loc(this.finalProg, "u_image"), 0);

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, cur.tex);
    gl.uniform1i(this.loc(this.finalProg, "u_finalSrc"), 1);

    if (overlayMask && isRasterBackedMask(overlayMask)) {
      this.uploadMaskToTex(this.overlayRasterTex, overlayMask, healAspect);
    }
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.overlayRasterTex);
    gl.uniform1i(this.loc(this.finalProg, "u_overlayRaster"), 2);

    gl.uniform4f(this.loc(this.finalProg, "u_cropRect"), cropL, cropT, cropR, cropB);
    gl.uniform4f(this.loc(this.finalProg, "u_effectCropRect"), effL, effT, effR, effB);
    gl.uniform1f(this.loc(this.finalProg, "u_inCropMode"), cropMode ? 1.0 : 0.0);
    gl.uniform4f(
      this.loc(this.finalProg, "u_geom"),
      straightenRad,
      params.crop.perspective_v,
      params.crop.perspective_h,
      lensDist,
    );
    gl.uniform1i(this.loc(this.finalProg, "u_rot90"), params.crop.rotate_90);
    gl.uniform1i(this.loc(this.finalProg, "u_flipH"), params.crop.flip_horizontal ? 1 : 0);
    gl.uniform1i(this.loc(this.finalProg, "u_flipV"), params.crop.flip_vertical ? 1 : 0);
    gl.uniform1f(this.loc(this.finalProg, "u_rotAspect"), rotAspect);

    gl.uniform4f(
      this.loc(this.finalProg, "u_vignette"),
      cropMode ? 0 : params.effects.vignette_amount,
      params.effects.vignette_midpoint,
      params.effects.vignette_roundness,
      params.effects.vignette_feather,
    );
    const grainResScale = Math.max(0.25, Math.min(8.0, minDim / 1200.0));
    gl.uniform4f(
      this.loc(this.finalProg, "u_grain"),
      params.effects.grain_amount,
      params.effects.grain_size,
      params.effects.grain_roughness,
      grainResScale,
    );
    gl.uniform4f(
      this.loc(this.finalProg, "u_outMeta"),
      outW,
      outH,
      showClipping ? 1.0 : 0.0,
      overlayMask ? 1.0 : 0.0,
    );
    if (overlayMask) {
      const ovPack = packMaskBatch([overlayMask]);
      gl.uniform4f(
        this.loc(this.finalProg, "u_overlayMeta"),
        ovPack.meta[0],
        ovPack.meta[1],
        ovPack.meta[2],
        ovPack.meta[3],
      );
      gl.uniform4f(
        this.loc(this.finalProg, "u_overlayGeom"),
        ovPack.geom[0],
        ovPack.geom[1],
        ovPack.geom[2],
        ovPack.geom[3],
      );
    } else {
      gl.uniform4f(this.loc(this.finalProg, "u_overlayMeta"), 0, 0, 0, 0);
      gl.uniform4f(this.loc(this.finalProg, "u_overlayGeom"), 0, 0, 0, 0);
    }

    const cmpNum =
      compareMode === "before" ? 1 : compareMode === "split-v" ? 2 : compareMode === "split-h" ? 3 : 0;
    gl.uniform1i(this.loc(this.finalProg, "u_compareMode"), cmpNum);
    gl.uniform1f(this.loc(this.finalProg, "u_splitPos"), splitPos);

    // Stage 4.5a: True Linear Film Lab uniforms
    const fl = params.film_lab;
    gl.uniform4f(
      this.loc(this.finalProg, "u_filmLabA"),
      fl?.enabled ? 1.0 : 0.0,
      fl?.cmy_cyan ?? 0,
      fl?.cmy_magenta ?? 0,
      fl?.cmy_yellow ?? 0,
    );
    gl.uniform4f(
      this.loc(this.finalProg, "u_filmLabB"),
      fl?.print_density ?? 0,
      fl?.film_compression ?? 0,
      fl?.optical_bloom ?? 0,
      fl?.rgb_silver_grain ?? 0,
    );

    // Stage 4.5b: Modular Effect Stack uniforms (up to 6 active layers)
    const activeFx = (params.effect_stack ?? [])
      .filter((l) => l.enabled && l.opacity > 0.1 && l.intensity > 0.1)
      .slice(0, 6);
    const fxMeta = new Float32Array(24);
    const fxKindId = (k: string): number => {
      switch (k) {
        case "bleach_bypass": return 0;
        case "split_warmth": return 1;
        case "matte_lift": return 2;
        case "orton_dream": return 3;
        case "film_halation": return 4;
        default: return 5;
      }
    };
    const fxBlendId = (m: EffectBlendMode): number => {
      switch (m) {
        case "multiply": return 1;
        case "screen": return 2;
        case "overlay": return 3;
        case "soft_light": return 4;
        default: return 0;
      }
    };
    activeFx.forEach((l, i) => {
      const o = i * 4;
      fxMeta[o] = fxKindId(l.kind);
      fxMeta[o + 1] = fxBlendId(l.blend_mode);
      fxMeta[o + 2] = Math.max(0, Math.min(1, (l.opacity / 100) * (l.intensity / 100)));
      fxMeta[o + 3] = 0;
    });
    gl.uniform1i(this.loc(this.finalProg, "u_fxCount"), activeFx.length);
    gl.uniform4fv(this.loc(this.finalProg, "u_fxMeta"), fxMeta);

    const proofId =
      softProofMode === "srgb"
        ? 1
        : softProofMode === "display_p3"
          ? 2
          : softProofMode === "adobe_rgb"
            ? 3
            : softProofMode === "cmyk_print"
              ? 4
              : 0;
    gl.uniform4f(
      this.loc(this.finalProg, "u_softProof"),
      proofId,
      showGamutWarning ? 1.0 : 0.0,
      hdrEdr ? 1.0 : 0.0,
      0,
    );

    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /** Fast GPU downsampled 128x128 blit histogram (<0.2ms, zero full-res readPixels stall!). */
  public sampleHistogram(): LiveHistogram {
    const gl = this.gl;
    const canvas = gl.canvas as HTMLCanvasElement;
    const w = canvas.width;
    const h = canvas.height;
    const r = new Array<number>(64).fill(0);
    const g = new Array<number>(64).fill(0);
    const b = new Array<number>(64).fill(0);
    const luma = new Array<number>(64).fill(0);
    if (w < 4 || h < 4) return { r, g, b, luma, shadowClip: false, highlightClip: false };

    const hw = this.fboHist.w;
    const hh = this.fboHist.h;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, null);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.fboHist.fbo);
    gl.blitFramebuffer(0, 0, w, h, 0, 0, hw, hh, gl.COLOR_BUFFER_BIT, gl.LINEAR);

    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboHist.fbo);
    gl.readPixels(0, 0, hw, hh, gl.RGBA, gl.UNSIGNED_BYTE, this.histPixels);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);

    let shadowCnt = 0;
    let hiCnt = 0;
    const total = hw * hh;
    for (let i = 0; i < total; i++) {
      const o = i * 4;
      const rv = this.histPixels[o];
      const gv = this.histPixels[o + 1];
      const bv = this.histPixels[o + 2];
      const lv = Math.round(0.2126 * rv + 0.7152 * gv + 0.0722 * bv);
      r[rv >> 2]++;
      g[gv >> 2]++;
      b[bv >> 2]++;
      luma[lv >> 2]++;
      if (lv <= 3) shadowCnt++;
      if (lv >= 252) hiCnt++;
    }
    const maxVal = Math.max(1, ...r, ...g, ...b, ...luma);
    return {
      r: r.map((v) => v / maxVal),
      g: g.map((v) => v / maxVal),
      b: b.map((v) => v / maxVal),
      luma: luma.map((v) => v / maxVal),
      shadowClip: total > 0 && shadowCnt / total > 0.012,
      highlightClip: total > 0 && hiCnt / total > 0.012,
    };
  }

  public dispose(): void {
    const gl = this.gl;
    if (!gl.isContextLost()) {
      gl.useProgram(null);
      this.framebuffers.forEach((fbo) => gl.deleteFramebuffer(fbo));
      this.textures.forEach((tex) => gl.deleteTexture(tex));
      this.programs.forEach((prog) => gl.deleteProgram(prog));
    }
    this.framebuffers.length = this.textures.length = this.programs.length = 0;
    this.uniformCache.clear();
    this.rasterCache.clear();
    if (this.srcSampleCanvas) this.srcSampleCanvas.width = this.srcSampleCanvas.height = 0;
  }
}

// A restored context invalidates every GL object, including cached uniform locations.
export function bindPhotoEngine(
  canvas: HTMLCanvasElement,
  update: (engine: WebGLPhotoEngine | null, error: string | null) => void,
): () => void {
  let engine: WebGLPhotoEngine | null = null;
  const lost = (event: Event) => {
    event.preventDefault();
    engine?.dispose();
    engine = null;
    update(null, "Đang khôi phục GPU…");
  };
  const initialize = () => {
    engine?.dispose();
    try {
      engine = new WebGLPhotoEngine(canvas);
      update(engine, null);
    } catch (err) {
      engine?.dispose();
      engine = null;
      update(null, err instanceof Error ? err.message : "WebGL2 init failed");
    }
  };
  canvas.addEventListener("webglcontextlost", lost);
  canvas.addEventListener("webglcontextrestored", initialize);
  initialize();
  return () => {
    canvas.removeEventListener("webglcontextlost", lost);
    canvas.removeEventListener("webglcontextrestored", initialize);
    engine?.dispose();
    engine = null;
  };
}
