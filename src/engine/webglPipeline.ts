// language: TypeScript, file: src/engine/webglPipeline.ts, target: WebGL2 Metal GPU Real-Time Develop Engine
import type { CompareMode, CurvePoint, DevelopParams, LutTexturePayload, ToneCurve } from "../types/photo";

const VERT_SRC = `#version 300 es
precision highp float;
const vec2 POS[4] = vec2[4](
  vec2(-1.0, -1.0),
  vec2( 1.0, -1.0),
  vec2(-1.0,  1.0),
  vec2( 1.0,  1.0)
);
out vec2 v_uv;
void main() {
  vec2 p = POS[gl_VertexID];
  v_uv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
  gl_Position = vec4(p, 0.0, 1.0);
}
`;

const FRAG_SRC = `#version 300 es
precision highp float;

in vec2 v_uv;
out vec4 outColor;

uniform sampler2D u_image;
uniform sampler2D u_curveLut; // 256x1 RGBA: R=redCurve, G=greenCurve, B=blueCurve, A=masterRgbCurve
uniform sampler3D u_lut3d;
uniform float u_hasLut;
uniform float u_lutIntensity;

uniform vec2 u_texel;
uniform vec4 u_cropRect;      // left, top, right, bottom
uniform vec4 u_geom;          // straightenRad, perspectiveV, perspectiveH, flags(flipH/flipV/rot90)
uniform int u_rot90;
uniform int u_flipH;
uniform int u_flipV;

uniform vec4 u_basic1;        // temperature, tint, exposure, contrast
uniform vec4 u_basic2;        // highlights, shadows, whites, blacks
uniform vec4 u_presence;      // texture, clarity, dehaze, vibrance
uniform vec4 u_satBw;         // saturation, bwFlag, fade, sharpenAmount
uniform vec4 u_detail;        // noiseLuma, noiseColor, skinSmooth, sharpenMask
uniform vec4 u_effects;       // vignetteAmt, vignetteMid, vignetteFeather, grainAmt
uniform vec4 u_optics;        // grainSize, halation, ortonGlow, showClipping

uniform float u_hslHue[8];
uniform float u_hslSat[8];
uniform float u_hslLum[8];
uniform float u_bwMix[8];

uniform vec4 u_cgShadows;     // hue, sat, lum, blending
uniform vec4 u_cgMidtones;    // hue, sat, lum, balance
uniform vec4 u_cgHighlights;  // hue, sat, lum, 0
uniform vec4 u_cgGlobal;      // hue, sat, lum, 0

uniform vec4 u_cal1;          // shadowTint, redHue, redSat, greenHue
uniform vec4 u_cal2;          // greenSat, blueHue, blueSat, 0

// Up to 6 simultaneous real-time GPU Local Adjustment Masks
uniform int u_maskCount;
uniform vec4 u_maskMeta[6];   // type(0=lin,1=rad,2=luma,3=color,4=sky,5=subj), inverted, opacity, paramA
uniform vec4 u_maskGeom[6];   // sx/cx/minL/hue, sy/cy/maxL/range, ex/rx/sm/minSat, ey/ry/feather/0
uniform vec4 u_maskTone[6];   // exposure, contrast, highlights, shadows
uniform vec4 u_maskColor[6];  // temp, tint, saturation, dehaze

uniform int u_compareMode;    // 0=off, 1=before, 2=split-v, 3=split-h
uniform float u_splitPos;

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

vec3 wheelTint(vec4 w) {
  if (w.y <= 1e-4) return vec3(0.0);
  vec3 tintRgb = hsl2rgb(vec3(w.x, 1.0, 0.5));
  return (tintRgb - 0.5) * (w.y / 100.0) * 0.32;
}

float hashNoise(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z) * 2.0 - 1.0;
}

vec2 mapUv(vec2 uv) {
  // Crop rect
  vec2 c = mix(u_cropRect.xy, u_cropRect.zw, uv);
  // Center coordinates for perspective + straighten
  vec2 n = c * 2.0 - 1.0;
  float pv = u_geom.y / 100.0 * 0.25;
  float ph = u_geom.z / 100.0 * 0.25;
  n.x /= max(1.0 + n.y * pv, 0.35);
  n.y /= max(1.0 + n.x * ph, 0.35);

  float rad = -u_geom.x;
  if (abs(rad) > 1e-4) {
    float zoom = 1.0 + sin(abs(rad)) * 0.45;
    float cs = cos(rad);
    float sn = sin(rad);
    n = vec2(n.x * cs - n.y * sn, n.x * sn + n.y * cs) / zoom;
  }

  vec2 mapped = n * 0.5 + 0.5;
  if (u_flipH == 1) mapped.x = 1.0 - mapped.x;
  if (u_flipV == 1) mapped.y = 1.0 - mapped.y;
  int r90 = ((u_rot90 % 4) + 4) % 4;
  if (r90 == 1) mapped = vec2(mapped.y, 1.0 - mapped.x);
  else if (r90 == 2) mapped = vec2(1.0 - mapped.x, 1.0 - mapped.y);
  else if (r90 == 3) mapped = vec2(1.0 - mapped.y, mapped.x);
  return mapped;
}

vec3 gradeColor(vec3 col) {
  vec3 c = col;

  // 1. White balance
  float temp = u_basic1.x / 100.0;
  float tint = u_basic1.y / 100.0;
  c.r *= 1.0 + temp * 0.28 + tint * 0.08;
  c.g *= 1.0 - tint * 0.16;
  c.b *= 1.0 - temp * 0.28 + tint * 0.08;

  // 2. Exposure + filmic shoulder
  float expv = u_basic1.z;
  if (abs(expv) > 1e-4) {
    c *= exp2(expv);
    if (expv > 0.0) {
      vec3 over = max(c - 0.88, 0.0);
      c = min(c, 0.88) + over / (1.0 + over * 1.45);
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

  // 7. Tone Curve LUT (Master RGB -> Individual R, G, B)
  vec3 cm = vec3(
    texture(u_curveLut, vec2(c.r, 0.5)).a,
    texture(u_curveLut, vec2(c.g, 0.5)).a,
    texture(u_curveLut, vec2(c.b, 0.5)).a
  );
  c = vec3(
    texture(u_curveLut, vec2(cm.r, 0.5)).r,
    texture(u_curveLut, vec2(cm.g, 0.5)).g,
    texture(u_curveLut, vec2(cm.b, 0.5)).b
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

  // 13. 3D LUT Blending
  if (u_hasLut > 0.5 && u_lutIntensity > 1e-4) {
    vec3 lutCol = texture(u_lut3d, clamp(c, 0.0, 1.0)).rgb;
    c = mix(c, lutCol, clamp(u_lutIntensity / 100.0, 0.0, 1.0));
  }

  return clamp(c, 0.0, 1.0);
}

float evalMaskWeight(int idx, vec2 uv, vec3 col) {
  int kind = int(u_maskMeta[idx].x + 0.5);
  vec4 g = u_maskGeom[idx];
  float raw = 0.0;
  if (kind == 0) {
    vec2 v = g.zw - g.xy;
    float l2 = max(dot(v, v), 1e-5);
    float t = clamp(1.0 - dot(uv - g.xy, v) / l2, 0.0, 1.0);
    raw = t * t * (3.0 - 2.0 * t);
  } else if (kind == 1) {
    vec2 d = (uv - g.xy) / max(g.zw, vec2(0.01));
    float dist = length(d);
    float f = clamp(u_maskMeta[idx].w / 100.0, 0.02, 1.0);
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
  if (u_maskMeta[idx].y > 0.5) raw = 1.0 - raw;
  return raw * clamp(u_maskMeta[idx].z / 100.0, 0.0, 1.0);
}

void main() {
  vec2 uv = mapUv(v_uv);
  if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
    outColor = vec4(0.06, 0.07, 0.09, 1.0);
    return;
  }

  vec3 orig = texture(u_image, uv).rgb;

  // Before / Split Comparison
  bool showOriginal = (u_compareMode == 1)
    || (u_compareMode == 2 && v_uv.x < u_splitPos)
    || (u_compareMode == 3 && v_uv.y < u_splitPos);
  if (showOriginal) {
    outColor = vec4(orig, 1.0);
    return;
  }

  // Multi-tap neighborhood for Clarity / Texture / Sharpen / Denoise / Skin Smooth / Halation / Orton
  vec3 c = gradeColor(orig);

  bool needSpatial = abs(u_presence.x) > 0.5 || abs(u_presence.y) > 0.5
    || u_satBw.w > 0.5 || u_detail.x > 0.5 || u_detail.y > 0.5 || u_detail.z > 0.5
    || u_optics.y > 0.5 || u_optics.z > 0.5;

  if (needSpatial) {
    vec2 px = u_texel;
    vec3 n1 = gradeColor(texture(u_image, uv + vec2(px.x, 0.0)).rgb);
    vec3 n2 = gradeColor(texture(u_image, uv - vec2(px.x, 0.0)).rgb);
    vec3 n3 = gradeColor(texture(u_image, uv + vec2(0.0, px.y)).rgb);
    vec3 n4 = gradeColor(texture(u_image, uv - vec2(0.0, px.y)).rgb);
    vec3 fineBlur = (n1 + n2 + n3 + n4 + c) * 0.2;

    // Edge-preserving bilateral denoise & portrait skin smooth
    float lOrig = luma(c);
    float lBlur = luma(fineBlur);
    float edge = abs(lOrig - lBlur);
    float edgeW = exp(-edge * edge / 0.008);

    if (u_detail.y > 0.5) {
      float nc = (u_detail.y / 100.0) * 0.85;
      c = clamp(c + ((fineBlur - lBlur) - (c - lOrig)) * nc, 0.0, 1.0);
    }
    if (u_detail.x > 0.5) {
      c = mix(c, fineBlur, (u_detail.x / 100.0) * 0.7 * edgeW);
    }
    if (u_detail.z > 0.5) {
      vec3 shsl = rgb2hsl(c);
      bool isSkin = (shsl.x <= 46.0 || shsl.x >= 345.0) && shsl.y >= 0.12 && shsl.y <= 0.72 && shsl.z >= 0.25 && shsl.z <= 0.90;
      if (isSkin) {
        vec3 s1 = gradeColor(texture(u_image, uv + vec2(px.x * 2.5, px.y * 2.5)).rgb);
        vec3 s2 = gradeColor(texture(u_image, uv + vec2(-px.x * 2.5, px.y * 2.5)).rgb);
        vec3 s3 = gradeColor(texture(u_image, uv + vec2(px.x * 2.5, -px.y * 2.5)).rgb);
        vec3 s4 = gradeColor(texture(u_image, uv + vec2(-px.x * 2.5, -px.y * 2.5)).rgb);
        vec3 skinBlur = (fineBlur + s1 + s2 + s3 + s4) * 0.2;
        c = mix(c, skinBlur, (u_detail.z / 100.0) * 0.68 * edgeW);
      }
    }

    // Wide-radius samples for Clarity, Halation, Orton
    vec2 wp = px * 5.0;
    vec3 w1 = gradeColor(texture(u_image, uv + vec2(wp.x, wp.y)).rgb);
    vec3 w2 = gradeColor(texture(u_image, uv + vec2(-wp.x, wp.y)).rgb);
    vec3 w3 = gradeColor(texture(u_image, uv + vec2(wp.x, -wp.y)).rgb);
    vec3 w4 = gradeColor(texture(u_image, uv + vec2(-wp.x, -wp.y)).rgb);
    vec3 wideBlur = (w1 + w2 + w3 + w4 + fineBlur) * 0.2;

    if (abs(u_presence.y) > 0.5) {
      float midM = 1.0 - pow(2.0 * luma(c) - 1.0, 2.0);
      float amt = (u_presence.y / 100.0) * 0.58 * (0.35 + 0.65 * midM);
      c = clamp(c + (c - wideBlur) * amt, 0.0, 1.0);
    }

    // Texture + Edge-masked Unsharp Mask Sharpening
    float maskThresh = (u_detail.w / 100.0) * 0.08;
    float edgeGate = edge > maskThresh ? 1.0 : 0.0;
    float shTotal = (u_presence.x / 100.0) * 0.45 + (u_satBw.w / 100.0) * 0.85 * edgeGate;
    if (abs(shTotal) > 1e-4) {
      c = clamp(c + (c - fineBlur) * shTotal, 0.0, 1.0);
    }

    // 35mm Optical Halation
    if (u_optics.y > 0.5) {
      vec3 hSum = vec3(0.0);
      vec2 hp = px * 8.0;
      for (int i = 0; i < 4; i++) {
        vec2 off = i == 0 ? vec2(hp.x, 0.0) : (i == 1 ? vec2(-hp.x, 0.0) : (i == 2 ? vec2(0.0, hp.y) : vec2(0.0, -hp.y)));
        vec3 sp = gradeColor(texture(u_image, uv + off).rgb);
        float k = clamp((luma(sp) - 0.72) / 0.28, 0.0, 1.0);
        hSum += vec3(sp.r * k, sp.g * k * 0.42, sp.b * k * 0.12);
      }
      vec3 bloom = (hSum * 0.25) * (u_optics.y / 100.0) * 0.85;
      c = clamp(1.0 - (1.0 - c) * (1.0 - clamp(bloom, 0.0, 0.9)), 0.0, 1.0);
    }

    // Orton Dream Glow
    if (u_optics.z > 0.5) {
      float s = (u_optics.z / 100.0) * 0.55;
      vec3 scr = 1.0 - (1.0 - c) * (1.0 - wideBlur);
      c = clamp(c * (1.0 - s * 0.35) + scr * s * 0.55, 0.0, 1.0);
    }
  }

  // Local Adjustment Masks
  for (int i = 0; i < 6; i++) {
    if (i >= u_maskCount) break;
    float mw = evalMaskWeight(i, v_uv, c);
    if (mw <= 1e-4) continue;
    vec3 mc = c;
    float mt = u_maskColor[i].x / 100.0;
    float mti = u_maskColor[i].y / 100.0;
    mc.r *= 1.0 + mt * 0.25 + mti * 0.06;
    mc.g *= 1.0 - mti * 0.14;
    mc.b *= 1.0 - mt * 0.25 + mti * 0.06;
    mc = clamp(mc * exp2(u_maskTone[i].x), 0.0, 1.0);
    float ml = luma(mc);
    float md = (u_maskTone[i].w / 100.0) * 0.32 * pow(1.0 - ml, 2.2)
             + (u_maskTone[i].z / 100.0) * 0.32 * pow(ml, 2.0);
    mc = clamp(mc + md, 0.0, 1.0);
    mc = clamp((mc - 0.5) * (1.0 + (u_maskTone[i].y / 100.0) * 0.65) + 0.5, 0.0, 1.0);
    float mdh = u_maskColor[i].w / 100.0;
    if (abs(mdh) > 1e-4) {
      float mmin = min(min(mc.r, mc.g), mc.b);
      float mt2 = clamp(1.0 - mdh * 0.45 * mmin, 0.35, 1.0);
      mc = clamp((mc - 0.9 * (1.0 - mt2)) / mt2, 0.0, 1.0);
    }
    float ms = 1.0 + u_maskColor[i].z / 100.0;
    mc = clamp(mix(vec3(luma(mc)), mc, ms), 0.0, 1.0);
    c = mix(c, mc, mw);
  }

  // Post-Crop Vignette
  if (abs(u_effects.x) > 0.5) {
    vec2 vn = v_uv * 2.0 - 1.0;
    float dist = length(vn) / 1.4142135;
    float start = clamp(u_effects.y / 100.0, 0.05, 1.0) * 0.72;
    float feather = clamp(u_effects.z / 100.0, 0.1, 1.0);
    float t = clamp((dist - start) / feather, 0.0, 1.0);
    float falloff = t * t * (3.0 - 2.0 * t);
    float va = u_effects.x / 100.0;
    if (va < 0.0) c *= (1.0 + va * 0.85 * falloff);
    else c += (1.0 - c) * (va * 0.65 * falloff);
  }

  // Photographic Film Grain
  if (u_effects.w > 0.5) {
    float scale = max(0.35 + (u_optics.x / 100.0) * 1.8, 0.25);
    float midW = 1.0 - pow(2.0 * luma(c) - 1.0, 2.0);
    float n = hashNoise(floor(gl_FragCoord.xy / scale)) * (u_effects.w / 100.0) * 0.13 * (0.35 + 0.65 * midW);
    c = clamp(c + n, 0.0, 1.0);
  }

  // Highlight / Shadow Clipping Zebra Warning (Lightroom J key)
  if (u_optics.w > 0.5) {
    if (c.r >= 0.992 || c.g >= 0.992 || c.b >= 0.992) {
      c = vec3(1.0, 0.18, 0.24);
    } else if (c.r <= 0.008 && c.g <= 0.008 && c.b <= 0.008) {
      c = vec3(0.15, 0.48, 1.0);
    }
  }

  outColor = vec4(c, 1.0);
}
`;

function compileCurveChannel(points: CurvePoint[]): Float32Array {
  const lut = new Float32Array(256);
  if (!points || points.length < 2) {
    for (let i = 0; i < 256; i++) lut[i] = i / 255;
    return lut;
  }
  const pts = points
    .map((p) => [Math.max(0, Math.min(1, p.x / 255)), Math.max(0, Math.min(1, p.y / 255))] as const)
    .sort((a, b) => a[0] - b[0]);

  const n = pts.length;
  const dx = new Float32Array(n - 1);
  const d = new Float32Array(n - 1);
  for (let i = 0; i < n - 1; i++) {
    dx[i] = Math.max(1e-5, pts[i + 1][0] - pts[i][0]);
    d[i] = (pts[i + 1][1] - pts[i][1]) / dx[i];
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
    if (x <= pts[0][0]) {
      lut[i] = pts[0][1];
      continue;
    }
    if (x >= pts[n - 1][0]) {
      lut[i] = pts[n - 1][1];
      continue;
    }
    let seg = 0;
    for (let k = 0; k < n - 1; k++) {
      if (x >= pts[k][0] && x <= pts[k + 1][0]) {
        seg = k;
        break;
      }
    }
    const h = dx[seg];
    const t = Math.max(0, Math.min(1, (x - pts[seg][0]) / h));
    const t2 = t * t;
    const t3 = t2 * t;
    const y =
      (2 * t3 - 3 * t2 + 1) * pts[seg][1] +
      (t3 - 2 * t2 + t) * h * m[seg] +
      (-2 * t3 + 3 * t2) * pts[seg + 1][1] +
      (t3 - t2) * h * m[seg + 1];
    lut[i] = Math.max(0, Math.min(1, y));
  }
  return lut;
}

function buildPackedCurveTextureData(curve: ToneCurve): Uint8Array {
  const rgb = compileCurveChannel(curve.rgb);
  const red = compileCurveChannel(curve.red);
  const green = compileCurveChannel(curve.green);
  const blue = compileCurveChannel(curve.blue);

  const sh = curve.shadows / 100;
  const dk = curve.darks / 100;
  const lt = curve.lights / 100;
  const hi = curve.highlights / 100;

  const data = new Uint8Array(256 * 4);
  for (let i = 0; i < 256; i++) {
    const x = i / 255;
    let m = rgb[i];
    if (Math.abs(sh) > 1e-4 || Math.abs(dk) > 1e-4 || Math.abs(lt) > 1e-4 || Math.abs(hi) > 1e-4) {
      const wSh = Math.exp(-Math.pow(x - 0.12, 2) / 0.025);
      const wDk = Math.exp(-Math.pow(x - 0.35, 2) / 0.035);
      const wLt = Math.exp(-Math.pow(x - 0.65, 2) / 0.035);
      const wHi = Math.exp(-Math.pow(x - 0.88, 2) / 0.025);
      m = Math.max(0, Math.min(1, m + (sh * wSh + dk * wDk + lt * wLt + hi * wHi) * 0.22));
    }
    data[i * 4] = Math.round(red[i] * 255);
    data[i * 4 + 1] = Math.round(green[i] * 255);
    data[i * 4 + 2] = Math.round(blue[i] * 255);
    data[i * 4 + 3] = Math.round(m * 255);
  }
  return data;
}

export interface LiveHistogram {
  r: number[];
  g: number[];
  b: number[];
  luma: number[];
  shadowClip: boolean;
  highlightClip: boolean;
}

export class WebGLPhotoEngine {
  private gl: WebGL2RenderingContext;
  private program: WebGLProgram;
  private imgTex: WebGLTexture;
  private curveTex: WebGLTexture;
  private lutTex: WebGLTexture;
  private hasLut = false;
  private loadedLutId: string | null = null;
  private imgWidth = 1;
  private imgHeight = 1;
  private uniforms: Record<string, WebGLUniformLocation | null> = {};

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

    const vs = this.compileShader(gl.VERTEX_SHADER, VERT_SRC);
    const fs = this.compileShader(gl.FRAGMENT_SHADER, FRAG_SRC);
    const prog = gl.createProgram();
    if (!prog) throw new Error("Failed to create WebGL program");
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(prog) ?? "Shader link failed");
    }
    this.program = prog;

    this.imgTex = this.createTex2D(gl.LINEAR);
    this.curveTex = this.createTex2D(gl.LINEAR);

    const lutTex = gl.createTexture();
    if (!lutTex) throw new Error("Failed to create 3D LUT texture");
    this.lutTex = lutTex;
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_WRAP_R, gl.CLAMP_TO_EDGE);
    // Init tiny 2x2x2 identity 3D LUT so sampler3D is always complete
    const idData = new Uint8Array([
      0, 0, 0, 255, 0, 0, 0, 255, 0, 255, 255, 0,
      0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255,
    ]);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB8, 2, 2, 2, 0, gl.RGB, gl.UNSIGNED_BYTE, idData);
  }

  private compileShader(type: number, src: string): WebGLShader {
    const gl = this.gl;
    const sh = gl.createShader(type);
    if (!sh) throw new Error("Shader alloc failed");
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) ?? "Shader compile error");
    }
    return sh;
  }

  private createTex2D(filter: number): WebGLTexture {
    const gl = this.gl;
    const tex = gl.createTexture();
    if (!tex) throw new Error("Texture alloc failed");
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return tex;
  }

  private loc(name: string): WebGLUniformLocation | null {
    if (!(name in this.uniforms)) {
      this.uniforms[name] = this.gl.getUniformLocation(this.program, name);
    }
    return this.uniforms[name];
  }

  public setImage(img: HTMLImageElement): void {
    const gl = this.gl;
    this.imgWidth = img.naturalWidth || img.width || 1;
    this.imgHeight = img.naturalHeight || img.height || 1;
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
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
    const bytes = new Uint8Array(payload.rgb_u8);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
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
    this.hasLut = true;
    this.loadedLutId = payload.id;
  }

  public getCurrentLutId(): string | null {
    return this.loadedLutId;
  }

  public render(
    params: DevelopParams,
    compareMode: CompareMode,
    splitPos: number,
    showClipping: boolean,
  ): void {
    const gl = this.gl;
    const canvas = gl.canvas as HTMLCanvasElement;

    // Upload 256x1 Tone Curve LUT texture
    const curveBytes = buildPackedCurveTextureData(params.tone_curve);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 256, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, curveBytes);

    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.useProgram(this.program);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    gl.uniform1i(this.loc("u_image"), 0);

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.uniform1i(this.loc("u_curveLut"), 1);

    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.uniform1i(this.loc("u_lut3d"), 2);

    gl.uniform1f(this.loc("u_hasLut"), params.lut_id && this.hasLut ? 1.0 : 0.0);
    gl.uniform1f(this.loc("u_lutIntensity"), params.lut_intensity);

    gl.uniform2f(this.loc("u_texel"), 1.0 / this.imgWidth, 1.0 / this.imgHeight);
    gl.uniform4f(
      this.loc("u_cropRect"),
      params.crop.left,
      params.crop.top,
      params.crop.right,
      params.crop.bottom,
    );
    gl.uniform4f(
      this.loc("u_geom"),
      (params.crop.straighten * Math.PI) / 180,
      params.crop.perspective_v,
      params.crop.perspective_h,
      0,
    );
    gl.uniform1i(this.loc("u_rot90"), params.crop.rotate_90);
    gl.uniform1i(this.loc("u_flipH"), params.crop.flip_horizontal ? 1 : 0);
    gl.uniform1i(this.loc("u_flipV"), params.crop.flip_vertical ? 1 : 0);

    gl.uniform4f(this.loc("u_basic1"), params.temperature, params.tint, params.exposure, params.contrast);
    gl.uniform4f(this.loc("u_basic2"), params.highlights, params.shadows, params.whites, params.blacks);
    gl.uniform4f(this.loc("u_presence"), params.texture, params.clarity, params.dehaze, params.vibrance);
    gl.uniform4f(
      this.loc("u_satBw"),
      params.saturation,
      params.black_and_white ? 1.0 : 0.0,
      params.effects.fade,
      params.detail.sharpen_amount,
    );
    gl.uniform4f(
      this.loc("u_detail"),
      params.detail.noise_luminance,
      params.detail.noise_color,
      params.detail.skin_smooth,
      params.detail.sharpen_masking,
    );
    gl.uniform4f(
      this.loc("u_effects"),
      params.effects.vignette_amount,
      params.effects.vignette_midpoint,
      params.effects.vignette_feather,
      params.effects.grain_amount,
    );
    gl.uniform4f(
      this.loc("u_optics"),
      params.effects.grain_size,
      params.effects.halation,
      params.effects.orton_glow,
      showClipping ? 1.0 : 0.0,
    );

    const hslArr = (h: DevelopParams["hsl"]["hue"]) =>
      new Float32Array([h.red, h.orange, h.yellow, h.green, h.aqua, h.blue, h.purple, h.magenta]);
    gl.uniform1fv(this.loc("u_hslHue"), hslArr(params.hsl.hue));
    gl.uniform1fv(this.loc("u_hslSat"), hslArr(params.hsl.saturation));
    gl.uniform1fv(this.loc("u_hslLum"), hslArr(params.hsl.luminance));
    gl.uniform1fv(this.loc("u_bwMix"), hslArr(params.bw_mix));

    const cg = params.color_grading;
    gl.uniform4f(this.loc("u_cgShadows"), cg.shadows.hue, cg.shadows.saturation, cg.shadows.luminance, cg.blending);
    gl.uniform4f(this.loc("u_cgMidtones"), cg.midtones.hue, cg.midtones.saturation, cg.midtones.luminance, cg.balance);
    gl.uniform4f(this.loc("u_cgHighlights"), cg.highlights.hue, cg.highlights.saturation, cg.highlights.luminance, 0);
    gl.uniform4f(this.loc("u_cgGlobal"), cg.global.hue, cg.global.saturation, cg.global.luminance, 0);

    const cal = params.calibration;
    gl.uniform4f(this.loc("u_cal1"), cal.shadow_tint, cal.red_hue, cal.red_saturation, cal.green_hue);
    gl.uniform4f(this.loc("u_cal2"), cal.green_saturation, cal.blue_hue, cal.blue_saturation, 0);

    // Local Masks (up to 6 active masks)
    const activeMasks = params.masks.filter((m) => m.enabled).slice(0, 6);
    gl.uniform1i(this.loc("u_maskCount"), activeMasks.length);
    const meta = new Float32Array(24);
    const geom = new Float32Array(24);
    const tone = new Float32Array(24);
    const color = new Float32Array(24);
    activeMasks.forEach((m, i) => {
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
    });
    gl.uniform4fv(this.loc("u_maskMeta"), meta);
    gl.uniform4fv(this.loc("u_maskGeom"), geom);
    gl.uniform4fv(this.loc("u_maskTone"), tone);
    gl.uniform4fv(this.loc("u_maskColor"), color);

    const cmpNum = compareMode === "before" ? 1 : compareMode === "split-v" ? 2 : compareMode === "split-h" ? 3 : 0;
    gl.uniform1i(this.loc("u_compareMode"), cmpNum);
    gl.uniform1f(this.loc("u_splitPos"), splitPos);

    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /** Fast GPU readback histogram sampled cleanly into 64 smooth studio bins. */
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

    const pixels = new Uint8Array(w * h * 4);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);

    const stride = Math.max(1, Math.floor((w * h) / 14000));
    let shadowCnt = 0;
    let hiCnt = 0;
    let total = 0;
    for (let i = 0; i < w * h; i += stride) {
      const o = i * 4;
      const rv = pixels[o];
      const gv = pixels[o + 1];
      const bv = pixels[o + 2];
      const lv = Math.round(0.2126 * rv + 0.7152 * gv + 0.0722 * bv);
      r[rv >> 2]++;
      g[gv >> 2]++;
      b[bv >> 2]++;
      luma[lv >> 2]++;
      if (lv <= 3) shadowCnt++;
      if (lv >= 252) hiCnt++;
      total++;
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
    gl.deleteTexture(this.imgTex);
    gl.deleteTexture(this.curveTex);
    gl.deleteTexture(this.lutTex);
    gl.deleteProgram(this.program);
  }
}
