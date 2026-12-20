// language: Objective-C, file: crates/tphoto-engine/native/macos_bridge.m, target: macOS aarch64 (macOS 13+)
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreImage/CoreImage.h>
#import <CoreImage/CIFilterBuiltins.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <Vision/Vision.h>
#import <CoreText/CoreText.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

// RGBAf is the widest layout used by the bridge. Bound all narrower layouts too.
static BOOL tphoto_valid_extent(size_t w, size_t h) {
    return w && h && w <= PTRDIFF_MAX / (4 * sizeof(float)) / h;
}

static CIContext *tphoto_shared_ci_context(void) {
    static CIContext *ctx = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        NSDictionary *opts = @{
            kCIContextWorkingFormat: @(kCIFormatRGBAf),
            kCIContextUseSoftwareRenderer: @NO,
            kCIContextCacheIntermediates: @NO,
        };
        ctx = [CIContext contextWithOptions:opts];
    });
    return ctx;
}

static BOOL tphoto_is_raw_extension(NSString *ext) {
    static NSSet *rawExts = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        rawExts = [NSSet setWithArray:@[
            @"dng", @"cr2", @"cr3", @"nef", @"nrw", @"arw", @"srf", @"sr2",
            @"raf", @"orf", @"rw2", @"pef", @"srw", @"3fr", @"fff", @"iiq", @"rwl"
        ]];
    });
    return [rawExts containsObject:[ext lowercaseString]];
}

static CGColorSpaceRef CF_RETURNS_RETAINED tphoto_create_colorspace(int32_t cs_id, BOOL linear) {
    if (linear) {
        switch (cs_id) {
            case 1: return CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearDisplayP3);
            case 3: return CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearSRGB);
            default: return CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearSRGB);
        }
    }
    switch (cs_id) {
        case 1: return CGColorSpaceCreateWithName(kCGColorSpaceDisplayP3);
        case 2: return CGColorSpaceCreateWithName(kCGColorSpaceAdobeRGB1998);
        case 3: return CGColorSpaceCreateWithName(kCGColorSpaceROMMRGB);
        default: return CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    }
}

void tphoto_free_buf(void *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}

/// Fast header-only dimension probe via CGImageSource (<0.5ms, supports RAW/HEIC/AVIF/EXIF rotation).
int32_t tphoto_probe_dimensions(const char *path, uint32_t *out_w, uint32_t *out_h) {
    if (!path || !out_w || !out_h) return -1;
    @autoreleasepool {
        NSString *nsPath = [NSString stringWithUTF8String:path];
        if (!nsPath) return -1;
        NSURL *url = [NSURL fileURLWithPath:nsPath];
        CGImageSourceRef src = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!src) return -2;
        CFDictionaryRef props = CGImageSourceCopyPropertiesAtIndex(src, 0, NULL);
        CFRelease(src);
        if (!props) return -3;

        NSNumber *wNum = (__bridge NSNumber *)CFDictionaryGetValue(props, kCGImagePropertyPixelWidth);
        NSNumber *hNum = (__bridge NSNumber *)CFDictionaryGetValue(props, kCGImagePropertyPixelHeight);
        NSNumber *oriNum = (__bridge NSNumber *)CFDictionaryGetValue(props, kCGImagePropertyOrientation);
        uint64_t w = wNum.unsignedLongLongValue;
        uint64_t h = hNum.unsignedLongLongValue;
        int ori = oriNum ? [oriNum intValue] : 1;
        CFRelease(props);

        if (w > UINT32_MAX || h > UINT32_MAX || !tphoto_valid_extent(w,h)) return -4;
        if (ori >= 5 && ori <= 8) {
            uint32_t tmp = w;
            w = h;
            h = tmp;
        }
        *out_w = w;
        *out_h = h;
        return 0;
    }
}

/// Decode RAW (via CIRAWFilter) or HEIC/AVIF/TIFF/PNG/JPEG into tight 32-bit float RGB buffer.
/// linear_space: 0 = sRGB gamma (0..1), 1 = Extended Linear sRGB (scene-referred, may exceed 1.0).
int32_t tphoto_decode_image_f32(
    const char *path,
    uint32_t max_edge,
    int32_t linear_space,
    uint32_t *out_w,
    uint32_t *out_h,
    float **out_rgb
) {
    if (!path || !out_w || !out_h || !out_rgb) return -1;
    *out_w = 0;
    *out_h = 0;
    *out_rgb = NULL;

    @autoreleasepool {
        NSString *nsPath = [NSString stringWithUTF8String:path];
        if (!nsPath) return -1;
        NSURL *url = [NSURL fileURLWithPath:nsPath];
        NSString *ext = [url pathExtension];

        CIImage *ciImage = nil;
        if (tphoto_is_raw_extension(ext)) {
            if (@available(macOS 12.0, *)) {
                CIRAWFilter *rawFilter = [CIRAWFilter filterWithImageURL:url];
                if (rawFilter != nil) {
                    // Disable Apple auto-boost & noise reduction when linear_space=1 so T-Photo owns scene tone & denoise
                    if (linear_space != 0) {
                        rawFilter.boostAmount = 0.0f;
                        rawFilter.shadowBias = 0.0f;
                        rawFilter.extendedDynamicRangeAmount = 1.0f;
                    }
                    rawFilter.luminanceNoiseReductionAmount = 0.0f;
                    rawFilter.colorNoiseReductionAmount = 0.0f;
                    rawFilter.sharpnessAmount = 0.0f;
                    rawFilter.detailAmount = 0.0f;
                    ciImage = rawFilter.outputImage;
                }
            }
        }

        if (ciImage == nil) {
            NSDictionary *opts = @{
                kCIImageApplyOrientationProperty: @YES,
            };
            ciImage = [CIImage imageWithContentsOfURL:url options:opts];
        }
        if (ciImage == nil) {
            return -2;
        }

        CGRect extent = ciImage.extent;
        if (CGRectIsEmpty(extent) || CGRectIsInfinite(extent)) {
            return -3;
        }

        // Normalize origin to (0,0)
        if (extent.origin.x != 0.0 || extent.origin.y != 0.0) {
            ciImage = [ciImage imageByApplyingTransform:CGAffineTransformMakeTranslation(-extent.origin.x, -extent.origin.y)];
            extent = ciImage.extent;
        }

        double srcW = extent.size.width;
        double srcH = extent.size.height;
        if (max_edge > 0 && fmax(srcW, srcH) > (double)max_edge) {
            double scale = (double)max_edge / fmax(srcW, srcH);
            CIFilter *scaleFilter = [CIFilter filterWithName:@"CILanczosScaleTransform"];
            [scaleFilter setValue:ciImage forKey:kCIInputImageKey];
            [scaleFilter setValue:@(scale) forKey:kCIInputScaleKey];
            [scaleFilter setValue:@(1.0) forKey:kCIInputAspectRatioKey];
            CIImage *scaled = scaleFilter.outputImage;
            if (scaled != nil && !CGRectIsEmpty(scaled.extent)) {
                ciImage = scaled;
                extent = ciImage.extent;
            }
        }

        if (!isfinite(extent.size.width) || !isfinite(extent.size.height) ||
            extent.size.width < 0.5 || extent.size.height < 0.5 ||
            extent.size.width > UINT32_MAX || extent.size.height > UINT32_MAX) return -4;
        uint32_t w = (uint32_t)llround(extent.size.width);
        uint32_t h = (uint32_t)llround(extent.size.height);
        if (!tphoto_valid_extent(w,h)) return -4;

        size_t rgbaCount = (size_t)w * (size_t)h * 4;
        float *rgba = (float *)malloc(rgbaCount * sizeof(float));
        if (!rgba) return -5;

        CGColorSpaceRef cs = tphoto_create_colorspace(0, linear_space != 0);
        CIContext *ctx = tphoto_shared_ci_context();
        if (!ctx || !cs) { if (cs) CGColorSpaceRelease(cs); free(rgba); return -5; }
        [ctx render:ciImage
           toBitmap:rgba
           rowBytes:(size_t)w * 4 * sizeof(float)
             bounds:CGRectMake(0, 0, (CGFloat)w, (CGFloat)h)
             format:kCIFormatRGBAf
         colorSpace:cs];
        CGColorSpaceRelease(cs);

        size_t rgbCount = (size_t)w * (size_t)h * 3;
        float *rgb = (float *)malloc(rgbCount * sizeof(float));
        if (!rgb) {
            free(rgba);
            return -5;
        }

        size_t pixels = (size_t)w * (size_t)h;
        for (size_t i = 0; i < pixels; i++) {
            float r = rgba[i * 4 + 0];
            float g = rgba[i * 4 + 1];
            float b = rgba[i * 4 + 2];
            if (!isfinite(r)) r = 0.0f;
            if (!isfinite(g)) g = 0.0f;
            if (!isfinite(b)) b = 0.0f;
            if (linear_space == 0) {
                r = fminf(fmaxf(r, 0.0f), 1.0f);
                g = fminf(fmaxf(g, 0.0f), 1.0f);
                b = fminf(fmaxf(b, 0.0f), 1.0f);
            } else {
                r = fmaxf(r, 0.0f);
                g = fmaxf(g, 0.0f);
                b = fmaxf(b, 0.0f);
            }
            rgb[i * 3 + 0] = r;
            rgb[i * 3 + 1] = g;
            rgb[i * 3 + 2] = b;
        }
        free(rgba);

        *out_w = w;
        *out_h = h;
        *out_rgb = rgb;
        return 0;
    }
}

static CGImageRef CF_RETURNS_RETAINED tphoto_overlay_watermark(CGImageRef baseImg, NSString *text) {
    if (!baseImg || text.length == 0) {
        return baseImg ? CGImageRetain(baseImg) : NULL;
    }
    size_t w = CGImageGetWidth(baseImg);
    size_t h = CGImageGetHeight(baseImg);
    CGColorSpaceRef cs = CGImageGetColorSpace(baseImg);
    if (!cs) cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    else CGColorSpaceRetain(cs);
    if (!cs) return CGImageRetain(baseImg);

    size_t bpc = CGImageGetBitsPerComponent(baseImg);
    CGBitmapInfo bmpInfo = (bpc == 16)
        ? (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder16Host)
        : (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
    size_t bytesPerPixel = (bpc == 16) ? 8 : 4;
    CGContextRef ctx = CGBitmapContextCreate(NULL, w, h, bpc == 16 ? 16 : 8, w * bytesPerPixel, cs, bmpInfo);
    CGColorSpaceRelease(cs);
    if (!ctx) return CGImageRetain(baseImg);

    CGContextDrawImage(ctx, CGRectMake(0, 0, (CGFloat)w, (CGFloat)h), baseImg);

    CGFloat fontSize = fmax(16.0, round(fmin((double)w, (double)h) * 0.026));
    CTFontRef font = CTFontCreateWithName(CFSTR("HelveticaNeue-Medium"), fontSize, NULL);
    CGColorRef shadowColor = CGColorCreateGenericRGB(0.0, 0.0, 0.0, 0.55);
    CGColorRef textColor = CGColorCreateGenericRGB(1.0, 1.0, 1.0, 0.72);

    if (!font || !shadowColor || !textColor) {
        if (font) CFRelease(font);
        if (shadowColor) CGColorRelease(shadowColor);
        if (textColor) CGColorRelease(textColor);
        CGContextRelease(ctx);
        return CGImageRetain(baseImg);
    }
    NSDictionary *attrs = @{
        (__bridge NSString *)kCTFontAttributeName: (__bridge id)font,
        (__bridge NSString *)kCTForegroundColorAttributeName: (__bridge id)textColor,
    };
    NSAttributedString *attrStr = [[NSAttributedString alloc] initWithString:text attributes:attrs];
    CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)attrStr);
    if (!line) {
        CFRelease(font);
        CGColorRelease(shadowColor);
        CGColorRelease(textColor);
        CGContextRelease(ctx);
        return CGImageRetain(baseImg);
    }
    CGRect bounds = CTLineGetBoundsWithOptions(line, 0);

    CGFloat padX = fmax(18.0, (CGFloat)w * 0.025);
    CGFloat padY = fmax(18.0, (CGFloat)h * 0.025);
    CGFloat x = fmax(padX, (CGFloat)w - bounds.size.width - padX);
    CGFloat y = padY;

    CGContextSaveGState(ctx);
    CGContextSetShadowWithColor(ctx, CGSizeMake(0.0, -1.5), 4.0, shadowColor);
    CGContextSetTextPosition(ctx, x, y);
    CTLineDraw(line, ctx);
    CGContextRestoreGState(ctx);

    CFRelease(line);
    CFRelease(font);
    CGColorRelease(shadowColor);
    CGColorRelease(textColor);

    CGImageRef outImg = CGBitmapContextCreateImage(ctx);
    CGContextRelease(ctx);
    return outImg ? outImg : CGImageRetain(baseImg);
}

/// Export RGB f32 image (0..1+) via macOS ImageIO / CoreImage with ICC embedding, 16-bit, HEIC/AVIF, HDR Gain Map, EXIF preservation & watermark.
/// format: 0=jpeg, 1=png8, 2=png16, 3=tiff8, 4=tiff16, 5=heic, 6=avif, 7=hdr_gainmap_jpeg
/// color_space: 0=sRGB, 1=DisplayP3, 2=AdobeRGB, 3=ProPhotoRGB
int32_t tphoto_export_image_ex(
    const float *rgb_f32,
    uint32_t width,
    uint32_t height,
    const char *out_path,
    const char *src_path_for_metadata,
    int32_t format,
    int32_t color_space,
    float quality,
    int32_t strip_metadata,
    const char *watermark_text
) {
    if (!rgb_f32 || !tphoto_valid_extent(width, height) || !out_path) return -1;

    @autoreleasepool {
        NSString *nsOutPath = [NSString stringWithUTF8String:out_path];
        if (!nsOutPath) return -1;
        NSURL *outURL = [NSURL fileURLWithPath:nsOutPath];

        // Copy EXIF/IPTC/GPS metadata dictionary from source when requested
        NSMutableDictionary *metaProps = [NSMutableDictionary dictionary];
        if (strip_metadata == 0 && src_path_for_metadata != NULL && src_path_for_metadata[0] != '\0') {
            NSString *nsSrc = [NSString stringWithUTF8String:src_path_for_metadata];
            if (nsSrc) {
                NSURL *srcURL = [NSURL fileURLWithPath:nsSrc];
                CGImageSourceRef src = CGImageSourceCreateWithURL((__bridge CFURLRef)srcURL, NULL);
                if (src) {
                    CFDictionaryRef rawProps = CGImageSourceCopyPropertiesAtIndex(src, 0, NULL);
                    CFRelease(src);
                    if (rawProps) {
                        NSDictionary *dict = (__bridge NSDictionary *)rawProps;
                        for (NSString *key in @[
                            (__bridge NSString *)kCGImagePropertyExifDictionary,
                            (__bridge NSString *)kCGImagePropertyIPTCDictionary,
                            (__bridge NSString *)kCGImagePropertyGPSDictionary,
                            (__bridge NSString *)kCGImagePropertyTIFFDictionary,
                        ]) {
                            id val = dict[key];
                            if (val) {
                                if ([key isEqualToString:(__bridge NSString *)kCGImagePropertyTIFFDictionary] && [val isKindOfClass:[NSDictionary class]]) {
                                    NSMutableDictionary *tiff = [val mutableCopy];
                                    tiff[(__bridge NSString *)kCGImagePropertyTIFFOrientation] = @1;
                                    metaProps[key] = tiff;
                                } else {
                                    metaProps[key] = val;
                                }
                            }
                        }
                        CFRelease(rawProps);
                    }
                }
            }
        }
        metaProps[(__bridge NSString *)kCGImagePropertyOrientation] = @1;
        metaProps[(__bridge NSString *)kCGImageDestinationLossyCompressionQuality] = @(fminf(fmaxf(quality, 0.05f), 1.0f));

        BOOL is16Bit = (format == 2 || format == 4 || format == 7);
        CGColorSpaceRef srgbCS = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGColorSpaceRef dstCS = tphoto_create_colorspace(color_space, NO);
        if (!srgbCS || !dstCS) {
            if (srgbCS) CGColorSpaceRelease(srgbCS);
            if (dstCS) CGColorSpaceRelease(dstCS);
            return -5;
        }

        size_t pixels = (size_t)width * (size_t)height;
        CGImageRef baseImg = NULL;

        if (is16Bit) {
            uint16_t *buf16 = (uint16_t *)malloc(pixels * 4 * sizeof(uint16_t));
            if (!buf16) {
                CGColorSpaceRelease(srgbCS);
                CGColorSpaceRelease(dstCS);
                return -5;
            }
            for (size_t i = 0; i < pixels; i++) {
                float r = fminf(fmaxf(rgb_f32[i * 3 + 0], 0.0f), 1.0f);
                float g = fminf(fmaxf(rgb_f32[i * 3 + 1], 0.0f), 1.0f);
                float b = fminf(fmaxf(rgb_f32[i * 3 + 2], 0.0f), 1.0f);
                buf16[i * 4 + 0] = (uint16_t)llroundf(r * 65535.0f);
                buf16[i * 4 + 1] = (uint16_t)llroundf(g * 65535.0f);
                buf16[i * 4 + 2] = (uint16_t)llroundf(b * 65535.0f);
                buf16[i * 4 + 3] = 65535;
            }
            CGContextRef bmp = CGBitmapContextCreate(
                buf16, width, height, 16, (size_t)width * 8, srgbCS,
                (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder16Host)
            );
            if (bmp) {
                baseImg = CGBitmapContextCreateImage(bmp);
                CGContextRelease(bmp);
            }
            free(buf16);
        } else {
            uint8_t *buf8 = (uint8_t *)malloc(pixels * 4);
            if (!buf8) {
                CGColorSpaceRelease(srgbCS);
                CGColorSpaceRelease(dstCS);
                return -5;
            }
            for (size_t i = 0; i < pixels; i++) {
                float r = fminf(fmaxf(rgb_f32[i * 3 + 0], 0.0f), 1.0f);
                float g = fminf(fmaxf(rgb_f32[i * 3 + 1], 0.0f), 1.0f);
                float b = fminf(fmaxf(rgb_f32[i * 3 + 2], 0.0f), 1.0f);
                buf8[i * 4 + 0] = (uint8_t)llroundf(r * 255.0f);
                buf8[i * 4 + 1] = (uint8_t)llroundf(g * 255.0f);
                buf8[i * 4 + 2] = (uint8_t)llroundf(b * 255.0f);
                buf8[i * 4 + 3] = 255;
            }
            CGContextRef bmp = CGBitmapContextCreate(
                buf8, width, height, 8, (size_t)width * 4, srgbCS,
                (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big)
            );
            if (bmp) {
                baseImg = CGBitmapContextCreateImage(bmp);
                CGContextRelease(bmp);
            }
            free(buf8);
        }
        CGColorSpaceRelease(srgbCS);

        if (!baseImg) {
            CGColorSpaceRelease(dstCS);
            return -6;
        }

        // Convert color space accurately via CoreGraphics when target != sRGB
        CGImageRef convertedImg = NULL;
        if (color_space != 0) {
            size_t bpc = is16Bit ? 16 : 8;
            size_t bpp = is16Bit ? 8 : 4;
            CGBitmapInfo bi = is16Bit
                ? (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder16Host)
                : (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
            CGContextRef dstCtx = CGBitmapContextCreate(NULL, width, height, bpc, (size_t)width * bpp, dstCS, bi);
            if (dstCtx) {
                CGContextDrawImage(dstCtx, CGRectMake(0, 0, (CGFloat)width, (CGFloat)height), baseImg);
                convertedImg = CGBitmapContextCreateImage(dstCtx);
                CGContextRelease(dstCtx);
            }
        }
        CGColorSpaceRelease(dstCS);

        CGImageRef workImg = convertedImg ? convertedImg : CGImageRetain(baseImg);
        CGImageRelease(baseImg);

        // Apply optional watermark text
        if (watermark_text != NULL && watermark_text[0] != '\0') {
            NSString *wm = [NSString stringWithUTF8String:watermark_text];
            if (wm.length > 0) {
                CGImageRef wImg = tphoto_overlay_watermark(workImg, wm);
                CGImageRelease(workImg);
                workImg = wImg;
            }
        }

        // Develop produces display-referred pixels. Preserve the graded SDR base and
        // derive a one-stop highlight expansion in Core Image's linear working space.
        if (format == 7) {
            if (@available(macOS 15.0, *)) {
                CIImage *base = [CIImage imageWithCGImage:workImg];
                CGImageRelease(workImg);
                if (!base) return -6;
                base = [base imageBySettingProperties:metaProps];
                CIVector *curve = [CIVector vectorWithX:0 Y:1 Z:0 W:1];
                CIImage *hdr = [base imageByApplyingFilter:@"CIColorPolynomial" withInputParameters:@{
                    @"inputRedCoefficients":curve, @"inputGreenCoefficients":curve, @"inputBlueCoefficients":curve
                }];
                CIContext *ctx = tphoto_shared_ci_context();
                if (!ctx || !base || !hdr) return -6;
                CGColorSpaceRef outputCS = tphoto_create_colorspace(color_space, NO);
                if (!outputCS) return -5;
                NSDictionary *opts = @{
                    kCIImageRepresentationHDRImage:hdr,
                    (__bridge NSString *)kCGImageDestinationLossyCompressionQuality:@(fminf(fmaxf(quality, 0.1f), 1.0f))
                };
                BOOL ok = [ctx writeJPEGRepresentationOfImage:base toURL:outURL colorSpace:outputCS options:opts error:NULL];
                CGColorSpaceRelease(outputCS);
                if (!ok) return -6;
                // Never report success if ImageIO silently dropped the gain map.
                CGImageSourceRef check = CGImageSourceCreateWithURL((__bridge CFURLRef)outURL,NULL);
                if (!check) return -7;
                CFDictionaryRef gain = CGImageSourceCopyAuxiliaryDataInfoAtIndex(check,0,kCGImageAuxiliaryDataTypeISOGainMap);
                CFRelease(check);
                if (!gain) return -8;
                CFRelease(gain);
                return 0;
            }
            CGImageRelease(workImg);
            return -9;
        }

        CFStringRef uti;
        switch (format) {
            case 0: uti = (__bridge CFStringRef)UTTypeJPEG.identifier; break;
            case 1:
            case 2: uti = (__bridge CFStringRef)UTTypePNG.identifier; break;
            case 3:
            case 4: uti = (__bridge CFStringRef)UTTypeTIFF.identifier; break;
            case 5: uti = (__bridge CFStringRef)UTTypeHEIC.identifier; break;
            case 6: uti = CFSTR("public.avif"); break;
            default: uti = (__bridge CFStringRef)UTTypeJPEG.identifier; break;
        }

        CGImageDestinationRef dest = CGImageDestinationCreateWithURL((__bridge CFURLRef)outURL, uti, 1, NULL);
        if (!dest) {
            CGImageRelease(workImg);
            return -7;
        }

        CGImageDestinationAddImage(dest, workImg, (__bridge CFDictionaryRef)metaProps);
        BOOL finalized = CGImageDestinationFinalize(dest);
        CFRelease(dest);
        CGImageRelease(workImg);
        return finalized ? 0 : -8;
    }
}

// ============================================================================
// APPLE VISION ZERO-DOWNLOAD NATIVE AI FFI (Phase 2)
// ============================================================================

static CGImageRef CF_RETURNS_RETAINED tphoto_cgimage_from_rgb8(const uint8_t *rgb8, uint32_t w, uint32_t h) {
    if (!rgb8 || !tphoto_valid_extent(w,h)) return NULL;
    size_t pixels = (size_t)w * (size_t)h;
    uint8_t *rgba = (uint8_t *)malloc(pixels * 4);
    if (!rgba) return NULL;
    for (size_t i = 0; i < pixels; i++) {
        rgba[i * 4 + 0] = rgb8[i * 3 + 0];
        rgba[i * 4 + 1] = rgb8[i * 3 + 1];
        rgba[i * 4 + 2] = rgb8[i * 3 + 2];
        rgba[i * 4 + 3] = 255;
    }
    CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if (!cs) { free(rgba); return NULL; }
    CGContextRef ctx = CGBitmapContextCreate(
        rgba, w, h, 8, (size_t)w * 4, cs,
        (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big)
    );
    CGColorSpaceRelease(cs);
    CGImageRef img = ctx ? CGBitmapContextCreateImage(ctx) : NULL;
    if (ctx) CGContextRelease(ctx);
    free(rgba);
    return img;
}

static int32_t tphoto_pixelbuffer_to_u8_mask(CVPixelBufferRef pb, uint32_t target_w, uint32_t target_h, uint8_t **out_mask) {
    if (!pb || !out_mask || !tphoto_valid_extent(target_w,target_h)) return -1;
    CIImage *maskCI = [CIImage imageWithCVPixelBuffer:pb];
    if (!maskCI) return -2;

    CGRect ext = maskCI.extent;
    if (ext.size.width <= 0 || ext.size.height <= 0) return -3;
    CGFloat sx = (CGFloat)target_w / ext.size.width;
    CGFloat sy = (CGFloat)target_h / ext.size.height;
    maskCI = [maskCI imageByApplyingTransform:CGAffineTransformMakeScale(sx, sy)];

    size_t pixels = (size_t)target_w * (size_t)target_h;
    uint8_t *rgba = (uint8_t *)malloc(pixels * 4);
    if (!rgba) return -5;

    CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CIContext *ctx = tphoto_shared_ci_context();
    if (!ctx || !cs || !maskCI) { if (cs) CGColorSpaceRelease(cs); free(rgba); return -5; }
    [ctx render:maskCI
       toBitmap:rgba
       rowBytes:(size_t)target_w * 4
         bounds:CGRectMake(0, 0, (CGFloat)target_w, (CGFloat)target_h)
         format:kCIFormatRGBA8
     colorSpace:cs];
    CGColorSpaceRelease(cs);

    uint8_t *out = (uint8_t *)malloc(pixels);
    if (!out) {
        free(rgba);
        return -5;
    }
    for (size_t i = 0; i < pixels; i++) {
        out[i] = rgba[i * 4 + 0];
    }
    free(rgba);
    *out_mask = out;
    return 0;
}

/// Generate Subject or Person alpha mask (`u8` width*height) using Apple Vision Neural Engine.
/// mode: 0 = Subject (ForegroundInstanceMask macOS 14+ with PersonSegmentation fallback), 1 = PersonSegmentation
int32_t tphoto_vision_segment_mask(
    const uint8_t *rgb8,
    uint32_t width,
    uint32_t height,
    int32_t mode,
    uint8_t **out_mask
) {
    if (!rgb8 || width == 0 || height == 0 || !out_mask) return -1;
    *out_mask = NULL;

    @autoreleasepool {
        CGImageRef img = tphoto_cgimage_from_rgb8(rgb8, width, height);
        if (!img) return -2;
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:img options:@{}];
        CGImageRelease(img);

        NSError *err = nil;
        if (mode == 0) {
            if (@available(macOS 14.0, *)) {
                VNGenerateForegroundInstanceMaskRequest *req = [[VNGenerateForegroundInstanceMaskRequest alloc] init];
                if ([handler performRequests:@[req] error:&err] && req.results.count > 0) {
                    VNInstanceMaskObservation *obs = req.results.firstObject;
                    NSIndexSet *allInstances = obs.allInstances;
                    if (allInstances.count > 0) {
                        CVPixelBufferRef pb = [obs generateScaledMaskForImageForInstances:allInstances
                                                                      fromRequestHandler:handler
                                                                                   error:&err];
                        if (pb) {
                            int32_t rc = tphoto_pixelbuffer_to_u8_mask(pb, width, height, out_mask);
                            CVPixelBufferRelease(pb);
                            if (rc == 0) return 0;
                        }
                    }
                }
            }
        }

        // Person segmentation (macOS 12+)
        VNGeneratePersonSegmentationRequest *preq = [[VNGeneratePersonSegmentationRequest alloc] init];
        preq.qualityLevel = VNGeneratePersonSegmentationRequestQualityLevelAccurate;
        preq.outputPixelFormat = kCVPixelFormatType_OneComponent8;
        if ([handler performRequests:@[preq] error:&err] && preq.results.count > 0) {
            VNPixelBufferObservation *obs = preq.results.firstObject;
            if (obs && obs.pixelBuffer) {
                return tphoto_pixelbuffer_to_u8_mask(obs.pixelBuffer, width, height, out_mask);
            }
        }
        return -4;
    }
}

/// Detect horizon angle (degrees) via VNDetectHorizonRequest.
int32_t tphoto_vision_detect_horizon(
    const uint8_t *rgb8,
    uint32_t width,
    uint32_t height,
    float *out_angle_deg,
    float *out_confidence
) {
    if (!rgb8 || width == 0 || height == 0 || !out_angle_deg || !out_confidence) return -1;
    *out_angle_deg = 0.0f;
    *out_confidence = 0.0f;

    @autoreleasepool {
        CGImageRef img = tphoto_cgimage_from_rgb8(rgb8, width, height);
        if (!img) return -2;
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:img options:@{}];
        CGImageRelease(img);

        VNDetectHorizonRequest *req = [[VNDetectHorizonRequest alloc] init];
        NSError *err = nil;
        if (![handler performRequests:@[req] error:&err] || req.results.count == 0) {
            return -3;
        }
        VNHorizonObservation *obs = req.results.firstObject;
        *out_angle_deg = (float)(obs.angle * 180.0 / M_PI);
        *out_confidence = obs.confidence;
        return 0;
    }
}

/// Detect attention-based saliency bounding rect in top-left normalized coords [0..1].
int32_t tphoto_vision_saliency_rect(
    const uint8_t *rgb8,
    uint32_t width,
    uint32_t height,
    float *out_x,
    float *out_y,
    float *out_w,
    float *out_h
) {
    if (!rgb8 || width == 0 || height == 0 || !out_x || !out_y || !out_w || !out_h) return -1;
    @autoreleasepool {
        CGImageRef img = tphoto_cgimage_from_rgb8(rgb8, width, height);
        if (!img) return -2;
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:img options:@{}];
        CGImageRelease(img);

        VNGenerateAttentionBasedSaliencyImageRequest *req = [[VNGenerateAttentionBasedSaliencyImageRequest alloc] init];
        NSError *err = nil;
        if (![handler performRequests:@[req] error:&err] || req.results.count == 0) {
            return -3;
        }
        VNSaliencyImageObservation *obs = req.results.firstObject;
        if (obs.salientObjects.count == 0) return -4;
        CGRect uni = CGRectNull;
        for (VNRectangleObservation *rect in obs.salientObjects) {
            uni = CGRectIsNull(uni) ? rect.boundingBox : CGRectUnion(uni, rect.boundingBox);
        }
        // Vision uses bottom-left origin; convert to top-left origin [0..1]
        *out_x = (float)uni.origin.x;
        *out_y = (float)(1.0 - (uni.origin.y + uni.size.height));
        *out_w = (float)uni.size.width;
        *out_h = (float)uni.size.height;
        return 0;
    }
}

static NSArray *tphoto_landmark_points_to_array(VNFaceLandmarkRegion2D *region, CGRect bbox) {
    if (!region || region.pointCount == 0) return @[];
    NSMutableArray *pts = [NSMutableArray arrayWithCapacity:region.pointCount];
    const CGPoint *raw = region.normalizedPoints;
    for (NSUInteger i = 0; i < region.pointCount; i++) {
        // Vision face landmarks are normalized inside face boundingBox (bottom-left origin) -> image top-left [0..1]
        double ix = bbox.origin.x + raw[i].x * bbox.size.width;
        double iy = 1.0 - (bbox.origin.y + raw[i].y * bbox.size.height);
        [pts addObject:@[@(ix), @(iy)]];
    }
    return pts;
}

/// Detect faces + landmarks (eyes, lips, eyebrows, face contour, nose, capture quality) returning UTF-8 JSON string.
int32_t tphoto_vision_detect_faces_json(
    const uint8_t *rgb8,
    uint32_t width,
    uint32_t height,
    char **out_json
) {
    if (!rgb8 || width == 0 || height == 0 || !out_json) return -1;
    *out_json = NULL;

    @autoreleasepool {
        CGImageRef img = tphoto_cgimage_from_rgb8(rgb8, width, height);
        if (!img) return -2;
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:img options:@{}];
        CGImageRelease(img);

        VNDetectFaceLandmarksRequest *lmReq = [[VNDetectFaceLandmarksRequest alloc] init];
        VNDetectFaceCaptureQualityRequest *qualReq = [[VNDetectFaceCaptureQualityRequest alloc] init];
        NSError *err = nil;
        [handler performRequests:@[lmReq, qualReq] error:&err];

        NSMutableArray *facesOut = [NSMutableArray array];
        NSArray<VNFaceObservation *> *results = lmReq.results ?: @[];
        NSArray<VNFaceObservation *> *qualResults = qualReq.results ?: @[];

        for (NSUInteger i = 0; i < results.count; i++) {
            VNFaceObservation *f = results[i];
            CGRect bb = f.boundingBox;
            double x = bb.origin.x;
            double y = 1.0 - (bb.origin.y + bb.size.height);
            double w = bb.size.width;
            double h = bb.size.height;

            float quality = (i < qualResults.count && qualResults[i].faceCaptureQuality != nil)
                ? [qualResults[i].faceCaptureQuality floatValue]
                : 0.7f;

            VNFaceLandmarks2D *lm = f.landmarks;
            NSArray *leftEye = lm ? tphoto_landmark_points_to_array(lm.leftEye, bb) : @[];
            NSArray *rightEye = lm ? tphoto_landmark_points_to_array(lm.rightEye, bb) : @[];
            NSArray *outerLips = lm ? tphoto_landmark_points_to_array(lm.outerLips, bb) : @[];
            NSArray *innerLips = lm ? tphoto_landmark_points_to_array(lm.innerLips, bb) : @[];
            NSArray *contour = lm ? tphoto_landmark_points_to_array(lm.faceContour, bb) : @[];
            NSArray *leftPupil = lm ? tphoto_landmark_points_to_array(lm.leftPupil, bb) : @[];
            NSArray *rightPupil = lm ? tphoto_landmark_points_to_array(lm.rightPupil, bb) : @[];
            NSArray *leftBrow = lm ? tphoto_landmark_points_to_array(lm.leftEyebrow, bb) : @[];
            NSArray *rightBrow = lm ? tphoto_landmark_points_to_array(lm.rightEyebrow, bb) : @[];

            [facesOut addObject:@{
                @"x": @(x),
                @"y": @(y),
                @"w": @(w),
                @"h": @(h),
                @"quality": @(quality),
                @"yaw": f.yaw ?: @(0.0),
                @"roll": f.roll ?: @(0.0),
                @"left_eye": leftEye,
                @"right_eye": rightEye,
                @"left_pupil": leftPupil,
                @"right_pupil": rightPupil,
                @"left_eyebrow": leftBrow,
                @"right_eyebrow": rightBrow,
                @"outer_lips": outerLips,
                @"inner_lips": innerLips,
                @"face_contour": contour,
            }];
        }

        NSData *jsonData = [NSJSONSerialization dataWithJSONObject:facesOut options:0 error:&err];
        if (!jsonData) return -4;
        char *cstr = (char *)malloc(jsonData.length + 1);
        if (!cstr) return -5;
        memcpy(cstr, jsonData.bytes, jsonData.length);
        cstr[jsonData.length] = '\0';
        *out_json = cstr;
        return 0;
    }
}

/// Render crisp UTF-8 text (full Vietnamese diacritics via macOS CoreText) with optional rounded pill background
/// into a straight premultiplied RGBA8 bitmap buffer allocated via malloc (caller frees via tphoto_free_buf).
int32_t tphoto_render_text_rgba(
    const char *text_utf8,
    float font_size,
    int32_t bold,
    float text_r,
    float text_g,
    float text_b,
    float text_a,
    float bg_r,
    float bg_g,
    float bg_b,
    float bg_a,
    float pad_x,
    float pad_y,
    float corner_radius,
    uint32_t *out_w,
    uint32_t *out_h,
    uint8_t **out_rgba
) {
    if (!text_utf8 || !out_w || !out_h || !out_rgba) return -1;
    *out_w = 0;
    *out_h = 0;
    *out_rgba = NULL;

    @autoreleasepool {
        NSString *nsText = [NSString stringWithUTF8String:text_utf8];
        if (!nsText || nsText.length == 0) return -2;

        CGFloat fSize = fmax(10.0, fmin(400.0, (CGFloat)font_size));
        CFStringRef fontName = bold ? CFSTR("HelveticaNeue-Bold") : CFSTR("HelveticaNeue-Medium");
        CTFontRef font = CTFontCreateWithName(fontName, fSize, NULL);
        if (!font) {
            font = CTFontCreateUIFontForLanguage(kCTFontUIFontSystem, fSize, NULL);
        }
        if (!font) return -3;

        CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        if (!cs) { CFRelease(font); return -3; }
        CGFloat fgComps[4] = { text_r, text_g, text_b, text_a };
        CGColorRef fgColor = CGColorCreate(cs, fgComps);
        if (!fgColor) { CFRelease(font); CGColorSpaceRelease(cs); return -3; }

        NSDictionary *attrs = @{
            (__bridge NSString *)kCTFontAttributeName: (__bridge id)font,
            (__bridge NSString *)kCTForegroundColorAttributeName: (__bridge id)fgColor,
        };
        NSAttributedString *attrStr = [[NSAttributedString alloc] initWithString:nsText attributes:attrs];
        CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)attrStr);

        if (!line) { CGColorRelease(fgColor); CFRelease(font); CGColorSpaceRelease(cs); return -3; }
        CGFloat ascent = 0.0, descent = 0.0, leading = 0.0;
        double lineW = CTLineGetTypographicBounds(line, &ascent, &descent, &leading);
        CGFloat shadowMargin = ceil(fSize * 0.16) + 3.0;
        CGFloat px = fmax(0.0, (CGFloat)pad_x);
        CGFloat py = fmax(0.0, (CGFloat)pad_y);
        CGFloat boxW = ceil(lineW) + px * 2.0;
        CGFloat boxH = ceil(ascent + descent) + py * 2.0;

        uint32_t w = (uint32_t)fmax(4.0, fmin(4096.0, ceil(boxW + shadowMargin * 2.0)));
        uint32_t h = (uint32_t)fmax(4.0, fmin(4096.0, ceil(boxH + shadowMargin * 2.0)));

        size_t bytes = (size_t)w * (size_t)h * 4;
        uint8_t *buf = (uint8_t *)calloc(bytes, 1);
        if (!buf) {
            CFRelease(line);
            CFRelease(font);
            CGColorRelease(fgColor);
            CGColorSpaceRelease(cs);
            return -4;
        }

        CGContextRef ctx = CGBitmapContextCreate(
            buf, w, h, 8, (size_t)w * 4, cs,
            (CGBitmapInfo)(kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big)
        );
        if (!ctx) {
            free(buf);
            CFRelease(line);
            CFRelease(font);
            CGColorRelease(fgColor);
            CGColorSpaceRelease(cs);
            return -5;
        }

        CGContextSetAllowsAntialiasing(ctx, true);
        CGContextSetShouldAntialias(ctx, true);
        CGContextSetAllowsFontSmoothing(ctx, true);
        CGContextSetShouldSmoothFonts(ctx, true);

        CGRect pillRect = CGRectMake(shadowMargin, shadowMargin, boxW, boxH);
        if (bg_a > 0.01f) {
            CGFloat bgComps[4] = { bg_r, bg_g, bg_b, bg_a };
            CGColorRef bgColor = CGColorCreate(cs, bgComps);
            CGFloat shComps[4] = { 0.0, 0.0, 0.0, 0.45 };
            CGColorRef shColor = CGColorCreate(cs, shComps);

            CGContextSaveGState(ctx);
            CGContextSetShadowWithColor(ctx, CGSizeMake(0.0, -2.0), fmax(3.0, fSize * 0.14), shColor);
            if (bgColor) CGContextSetFillColorWithColor(ctx, bgColor);
            CGFloat cr = fmin(fmax(0.0, (CGFloat)corner_radius), fmin(boxW, boxH) * 0.5);
            CGPathRef pill = CGPathCreateWithRoundedRect(pillRect, cr, cr, NULL);
            if (pill) {
                CGContextAddPath(ctx, pill);
                if (bgColor) CGContextFillPath(ctx);
                CGPathRelease(pill);
            }
            CGContextRestoreGState(ctx);

            if (bgColor) CGColorRelease(bgColor);
            if (shColor) CGColorRelease(shColor);
        } else {
            CGFloat shComps[4] = { 0.0, 0.0, 0.0, 0.72 };
            CGColorRef shColor = CGColorCreate(cs, shComps);
            CGContextSetShadowWithColor(ctx, CGSizeMake(0.0, -1.5), fmax(2.5, fSize * 0.12), shColor);
            if (shColor) CGColorRelease(shColor);
        }

        CGFloat textX = shadowMargin + px;
        CGFloat textY = shadowMargin + py + descent;
        CGContextSetTextPosition(ctx, textX, textY);
        CTLineDraw(line, ctx);

        CGContextRelease(ctx);
        CFRelease(line);
        CFRelease(font);
        CGColorRelease(fgColor);
        CGColorSpaceRelease(cs);

        // Flip vertical from CoreGraphics bottom-up to standard top-down scanlines
        size_t rowBytes = (size_t)w * 4;
        uint8_t *tmpRow = (uint8_t *)malloc(rowBytes);
        if (tmpRow) {
            for (uint32_t y = 0; y < h / 2; y++) {
                uint8_t *top = buf + (size_t)y * rowBytes;
                uint8_t *bot = buf + (size_t)(h - 1 - y) * rowBytes;
                memcpy(tmpRow, top, rowBytes);
                memcpy(top, bot, rowBytes);
                memcpy(bot, tmpRow, rowBytes);
            }
            free(tmpRow);
        }

        *out_w = w;
        *out_h = h;
        *out_rgba = buf;
        return 0;
    }
}
