#import <Foundation/Foundation.h>
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Vision/Vision.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static char *pinshot_dup_nsstring(NSString *str) {
    if (str == nil) {
        return NULL;
    }
    const char *utf8 = [str UTF8String];
    if (utf8 == NULL) {
        return NULL;
    }
    size_t len = strlen(utf8);
    char *copy = (char *)malloc(len + 1);
    if (copy == NULL) {
        return NULL;
    }
    memcpy(copy, utf8, len + 1);
    return copy;
}

static void pinshot_write_err(char *err_buf, size_t err_len, NSString *message) {
    if (err_buf == NULL || err_len == 0) {
        return;
    }
    const char *utf8 = (message != nil) ? [message UTF8String] : "Unknown macOS error";
    if (utf8 == NULL) {
        utf8 = "Unknown macOS error";
    }
    strncpy(err_buf, utf8, err_len - 1);
    err_buf[err_len - 1] = '\0';
}

bool pinshot_macos_has_screen_capture_permission(void) {
    if (@available(macOS 10.15, *)) {
        return CGPreflightScreenCaptureAccess();
    }
    return true;
}

bool pinshot_macos_request_screen_capture_permission(void) {
    if (@available(macOS 10.15, *)) {
        return CGRequestScreenCaptureAccess();
    }
    return true;
}

bool pinshot_macos_has_accessibility_permission(void) {
    return AXIsProcessTrusted();
}

bool pinshot_macos_get_cursor_location(double *out_x, double *out_y) {
    if (out_x == NULL || out_y == NULL) {
        return false;
    }
    CGEventRef ev = CGEventCreate(NULL);
    if (ev == NULL) {
        return false;
    }
    CGPoint pt = CGEventGetLocation(ev);
    CFRelease(ev);
    if (!isfinite(pt.x) || !isfinite(pt.y)) {
        return false;
    }
    *out_x = (double)pt.x;
    *out_y = (double)pt.y;
    return true;
}

bool pinshot_macos_is_primary_mouse_down(void) {
    return CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonLeft);
}

bool pinshot_macos_activate_app(void) {
    @autoreleasepool {
        if ([NSThread isMainThread]) {
            [[NSApplication sharedApplication] activateIgnoringOtherApps:YES];
        } else {
            dispatch_async(dispatch_get_main_queue(), ^{
                [[NSApplication sharedApplication] activateIgnoringOtherApps:YES];
            });
        }
        return true;
    }
}

int64_t pinshot_macos_clipboard_change_count(void) {
    @autoreleasepool {
        return (int64_t)[[NSPasteboard generalPasteboard] changeCount];
    }
}

char *pinshot_macos_frontmost_app_name(void) {
    @autoreleasepool {
        NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
        if (app == nil) {
            return NULL;
        }
        NSString *name = app.localizedName != nil ? app.localizedName : app.bundleIdentifier;
        return pinshot_dup_nsstring(name);
    }
}

/**
 * Runs 100% offline Apple Vision text recognition (zh-Hans + en-US) over an RGBA8 pixel buffer.
 * Returns a heap-allocated UTF-8 JSON array of objects:
 *   [{"text":"...","x":0.0,"y":0.0,"width":10.0,"height":10.0,"confidence":0.95}, ...]
 * Caller MUST free the returned pointer with `pinshot_macos_free_string`.
 */
char *pinshot_macos_ocr_rgba_lang(
    const uint8_t *rgba_bytes,
    uint32_t width,
    uint32_t height,
    const char *preferred_lang,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (rgba_bytes == NULL || width == 0 || height == 0) {
            pinshot_write_err(err_buf, err_len, @"Invalid empty RGBA buffer for Vision OCR");
            return NULL;
        }

        size_t byte_count = (size_t)width * (size_t)height * 4;
        CFDataRef cf_data = CFDataCreate(kCFAllocatorDefault, rgba_bytes, (CFIndex)byte_count);
        if (cf_data == NULL) {
            pinshot_write_err(err_buf, err_len, @"Failed to allocate CFData for Vision OCR");
            return NULL;
        }

        CGDataProviderRef provider = CGDataProviderCreateWithCFData(cf_data);
        CGColorSpaceRef color_space = CGColorSpaceCreateDeviceRGB();
        CGBitmapInfo bitmap_info = kCGBitmapByteOrder32Big | kCGImageAlphaLast;
        CGImageRef cg_image = CGImageCreate(
            (size_t)width,
            (size_t)height,
            8,
            32,
            (size_t)width * 4,
            color_space,
            bitmap_info,
            provider,
            NULL,
            false,
            kCGRenderingIntentDefault
        );

        CGColorSpaceRelease(color_space);
        CGDataProviderRelease(provider);
        CFRelease(cf_data);

        if (cg_image == NULL) {
            pinshot_write_err(err_buf, err_len, @"Failed to create CGImage for Vision OCR");
            return NULL;
        }

        VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
        request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
        request.usesLanguageCorrection = YES;
        NSString *pref = (preferred_lang != NULL && preferred_lang[0] != '\0')
            ? [NSString stringWithUTF8String:preferred_lang]
            : nil;
        if (pref != nil && ![pref isEqualToString:@"auto"]) {
            if ([pref isEqualToString:@"en-US"]) {
                request.usesLanguageCorrection = NO;
                request.recognitionLanguages = @[ @"en-US" ];
            } else {
                request.recognitionLanguages = @[ pref, @"en-US" ];
            }
        } else {
            request.recognitionLanguages = @[ @"zh-Hans", @"en-US", @"zh-Hant", @"ja-JP" ];
        }

        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:cg_image options:@{}];
        NSError *vision_err = nil;
        BOOL ok = [handler performRequests:@[ request ] error:&vision_err];
        CGImageRelease(cg_image);

        if (!ok) {
            NSString *msg = vision_err != nil ? vision_err.localizedDescription : @"Vision OCR request failed";
            pinshot_write_err(err_buf, err_len, msg);
            return NULL;
        }

        NSMutableArray<NSDictionary *> *items = [NSMutableArray array];
        NSArray<VNRecognizedTextObservation *> *observations = request.results;
        if (observations != nil) {
            for (VNRecognizedTextObservation *obs in observations) {
                NSArray<VNRecognizedText *> *candidates = [obs topCandidates:1];
                if (candidates.count == 0) {
                    continue;
                }
                VNRecognizedText *best = candidates[0];
                NSString *text = best.string != nil ? best.string : @"";
                if (text.length == 0) {
                    continue;
                }
                CGRect box = obs.boundingBox;
                double px = box.origin.x * (double)width;
                double pw = box.size.width * (double)width;
                double ph = box.size.height * (double)height;
                double py = (1.0 - box.origin.y - box.size.height) * (double)height;
                if (px < 0.0) px = 0.0;
                if (py < 0.0) py = 0.0;
                if (pw < 1.0) pw = 1.0;
                if (ph < 1.0) ph = 1.0;

                [items addObject:@{
                    @"text": text,
                    @"x": @(px),
                    @"y": @(py),
                    @"width": @(pw),
                    @"height": @(ph),
                    @"confidence": @((double)best.confidence)
                }];
            }
        }

        NSError *json_err = nil;
        NSData *json_data = [NSJSONSerialization dataWithJSONObject:items options:0 error:&json_err];
        if (json_data == nil) {
            NSString *msg = json_err != nil ? json_err.localizedDescription : @"Failed to encode Vision OCR JSON";
            pinshot_write_err(err_buf, err_len, msg);
            return NULL;
        }

        NSString *json_str = [[NSString alloc] initWithData:json_data encoding:NSUTF8StringEncoding];
        return pinshot_dup_nsstring(json_str);
    }
}

char *pinshot_macos_ocr_rgba(
    const uint8_t *rgba_bytes,
    uint32_t width,
    uint32_t height,
    char *err_buf,
    size_t err_len
) {
    return pinshot_macos_ocr_rgba_lang(rgba_bytes, width, height, "auto", err_buf, err_len);
}

void pinshot_macos_free_string(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}

static pid_t g_pinshot_last_ext_pid = 0;
static bool g_pinshot_has_saved_ext_frame = false;
static pid_t g_pinshot_saved_ext_pid = 0;
static CGPoint g_pinshot_saved_ext_pos = {0, 0};
static CGSize g_pinshot_saved_ext_size = {0, 0};

/**
 * Returns the screen's usable visible frame (excluding the macOS Menu Bar and Dock) in
 * top-left physical pixel coordinates matching `DisplayTargetInfo`.
 */
bool pinshot_macos_get_screen_visible_rect(
    int32_t disp_x_px,
    int32_t disp_y_px,
    int32_t *out_x,
    int32_t *out_y,
    uint32_t *out_w,
    uint32_t *out_h
) {
    if (out_x == NULL || out_y == NULL || out_w == NULL || out_h == NULL) {
        return false;
    }
    @autoreleasepool {
        NSArray<NSScreen *> *screens = [NSScreen screens];
        if (screens == nil || screens.count == 0) {
            return false;
        }
        NSScreen *primary = screens[0];
        CGFloat primary_h_pt = primary.frame.size.height;
        NSScreen *matched = primary;
        for (NSScreen *scr in screens) {
            CGFloat scale = scr.backingScaleFactor > 0.5 ? scr.backingScaleFactor : 1.0;
            CGRect f = scr.frame;
            CGFloat top_y_pt = primary_h_pt - (f.origin.y + f.size.height);
            int32_t sx = (int32_t)llround(f.origin.x * scale);
            int32_t sy = (int32_t)llround(top_y_pt * scale);
            int32_t sw = (int32_t)llround(f.size.width * scale);
            int32_t sh = (int32_t)llround(f.size.height * scale);
            if (disp_x_px >= sx - 8 && disp_x_px < sx + sw + 8 &&
                disp_y_px >= sy - 8 && disp_y_px < sy + sh + 8) {
                matched = scr;
                break;
            }
        }
        CGFloat scale = matched.backingScaleFactor > 0.5 ? matched.backingScaleFactor : 1.0;
        CGRect vis = matched.visibleFrame;
        CGFloat vis_top_pt = primary_h_pt - (vis.origin.y + vis.size.height);
        *out_x = (int32_t)llround(vis.origin.x * scale);
        *out_y = (int32_t)llround(vis_top_pt * scale);
        *out_w = (uint32_t)fmax(1.0, llround(vis.size.width * scale));
        *out_h = (uint32_t)fmax(1.0, llround(vis.size.height * scale));
        return true;
    }
}

void pinshot_macos_record_external_front_app(void) {
    @autoreleasepool {
        NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
        if (app == nil) {
            return;
        }
        pid_t pid = app.processIdentifier;
        if (pid > 0 && pid != getpid()) {
            g_pinshot_last_ext_pid = pid;
        }
    }
}

bool pinshot_macos_fit_external_window(double x_pt, double y_pt, double w_pt, double h_pt) {
    if (!AXIsProcessTrusted() || w_pt < 200.0 || h_pt < 160.0) {
        return false;
    }
    pid_t pid = g_pinshot_last_ext_pid;
    if (pid <= 0 || pid == getpid()) {
        return false;
    }
    AXUIElementRef app_elem = AXUIElementCreateApplication(pid);
    if (app_elem == NULL) {
        return false;
    }
    CFTypeRef win_ref = NULL;
    AXError err = AXUIElementCopyAttributeValue(app_elem, kAXFocusedWindowAttribute, &win_ref);
    if (err != kAXErrorSuccess || win_ref == NULL) {
        err = AXUIElementCopyAttributeValue(app_elem, kAXMainWindowAttribute, &win_ref);
    }
    CFRelease(app_elem);
    if (err != kAXErrorSuccess || win_ref == NULL) {
        return false;
    }
    AXUIElementRef win_elem = (AXUIElementRef)win_ref;

    if (!g_pinshot_has_saved_ext_frame || g_pinshot_saved_ext_pid != pid) {
        CFTypeRef pos_ref = NULL;
        CFTypeRef size_ref = NULL;
        CGPoint cur_pos = {0, 0};
        CGSize cur_size = {0, 0};
        bool got_pos = AXUIElementCopyAttributeValue(win_elem, kAXPositionAttribute, &pos_ref) == kAXErrorSuccess
            && pos_ref != NULL
            && AXValueGetValue((AXValueRef)pos_ref, kAXValueCGPointType, &cur_pos);
        bool got_size = AXUIElementCopyAttributeValue(win_elem, kAXSizeAttribute, &size_ref) == kAXErrorSuccess
            && size_ref != NULL
            && AXValueGetValue((AXValueRef)size_ref, kAXValueCGSizeType, &cur_size);
        if (pos_ref != NULL) CFRelease(pos_ref);
        if (size_ref != NULL) CFRelease(size_ref);
        if (got_pos && got_size) {
            g_pinshot_has_saved_ext_frame = true;
            g_pinshot_saved_ext_pid = pid;
            g_pinshot_saved_ext_pos = cur_pos;
            g_pinshot_saved_ext_size = cur_size;
        }
    }

    CGPoint pt = CGPointMake(x_pt, y_pt);
    CGSize sz = CGSizeMake(w_pt, h_pt);
    AXValueRef pos_val = AXValueCreate(kAXValueCGPointType, &pt);
    AXValueRef size_val = AXValueCreate(kAXValueCGSizeType, &sz);
    bool ok = false;
    if (pos_val != NULL && size_val != NULL) {
        AXError e1 = AXUIElementSetAttributeValue(win_elem, kAXPositionAttribute, pos_val);
        AXError e2 = AXUIElementSetAttributeValue(win_elem, kAXSizeAttribute, size_val);
        ok = (e1 == kAXErrorSuccess || e2 == kAXErrorSuccess);
    }
    if (pos_val != NULL) CFRelease(pos_val);
    if (size_val != NULL) CFRelease(size_val);
    CFRelease(win_ref);
    return ok;
}

bool pinshot_macos_restore_external_window(void) {
    if (!g_pinshot_has_saved_ext_frame || !AXIsProcessTrusted()) {
        g_pinshot_has_saved_ext_frame = false;
        return false;
    }
    pid_t pid = g_pinshot_saved_ext_pid;
    CGPoint pt = g_pinshot_saved_ext_pos;
    CGSize sz = g_pinshot_saved_ext_size;
    g_pinshot_has_saved_ext_frame = false;

    AXUIElementRef app_elem = AXUIElementCreateApplication(pid);
    if (app_elem == NULL) {
        return false;
    }
    CFTypeRef win_ref = NULL;
    AXError err = AXUIElementCopyAttributeValue(app_elem, kAXFocusedWindowAttribute, &win_ref);
    if (err != kAXErrorSuccess || win_ref == NULL) {
        err = AXUIElementCopyAttributeValue(app_elem, kAXMainWindowAttribute, &win_ref);
    }
    CFRelease(app_elem);
    if (err != kAXErrorSuccess || win_ref == NULL) {
        return false;
    }
    AXUIElementRef win_elem = (AXUIElementRef)win_ref;
    AXValueRef pos_val = AXValueCreate(kAXValueCGPointType, &pt);
    AXValueRef size_val = AXValueCreate(kAXValueCGSizeType, &sz);
    bool ok = false;
    if (pos_val != NULL && size_val != NULL) {
        AXError e1 = AXUIElementSetAttributeValue(win_elem, kAXPositionAttribute, pos_val);
        AXError e2 = AXUIElementSetAttributeValue(win_elem, kAXSizeAttribute, size_val);
        ok = (e1 == kAXErrorSuccess || e2 == kAXErrorSuccess);
    }
    if (pos_val != NULL) CFRelease(pos_val);
    if (size_val != NULL) CFRelease(size_val);
    CFRelease(win_ref);
    return ok;
}
