#import <Foundation/Foundation.h>
#import <AVFoundation/AVFoundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <CoreGraphics/CoreGraphics.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static void pinshot_media_write_err(char *err_buf, size_t err_len, NSString *message) {
    if (err_buf == NULL || err_len == 0) {
        return;
    }
    const char *utf8 = (message != nil) ? [message UTF8String] : "Unknown macOS media error";
    if (utf8 == NULL) {
        utf8 = "Unknown macOS media error";
    }
    strncpy(err_buf, utf8, err_len - 1);
    err_buf[err_len - 1] = '\0';
}

@interface PinShotMacRecorder : NSObject
@property (nonatomic, strong) AVAssetWriter *writer;
@property (nonatomic, strong) AVAssetWriterInput *videoInput;
@property (nonatomic, strong) AVAssetWriterInputPixelBufferAdaptor *adaptor;
@property (nonatomic, assign) uint32_t width;
@property (nonatomic, assign) uint32_t height;
@property (nonatomic, assign) BOOL started;
@end

@implementation PinShotMacRecorder
@end

void *pinshot_macos_recorder_create(
    const char *output_path,
    uint32_t width,
    uint32_t height,
    uint32_t fps,
    uint32_t bitrate,
    bool use_hevc,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (output_path == NULL || width < 2 || height < 2) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid recorder arguments");
            return NULL;
        }
        NSString *pathStr = [NSString stringWithUTF8String:output_path];
        if (pathStr == nil || pathStr.length == 0) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid UTF-8 output path");
            return NULL;
        }
        NSFileManager *fm = [NSFileManager defaultManager];
        if ([fm fileExistsAtPath:pathStr]) {
            [fm removeItemAtPath:pathStr error:nil];
        }

        NSURL *url = [NSURL fileURLWithPath:pathStr];
        NSError *writerErr = nil;
        AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:url fileType:AVFileTypeMPEG4 error:&writerErr];
        if (writer == nil) {
            pinshot_media_write_err(err_buf, err_len, writerErr.localizedDescription ?: @"Failed to create AVAssetWriter");
            return NULL;
        }

        NSString *codecType = use_hevc ? AVVideoCodecTypeHEVC : AVVideoCodecTypeH264;
        uint32_t safeFps = fps > 0 ? fps : 30;
        uint32_t safeBitrate = bitrate > 0 ? bitrate : 5000000;

        NSDictionary *compressionProps = @{
            AVVideoAverageBitRateKey: @(safeBitrate),
            AVVideoExpectedSourceFrameRateKey: @(safeFps),
            AVVideoMaxKeyFrameIntervalKey: @(safeFps * 2)
        };
        NSDictionary *videoSettings = @{
            AVVideoCodecKey: codecType,
            AVVideoWidthKey: @(width),
            AVVideoHeightKey: @(height),
            AVVideoCompressionPropertiesKey: compressionProps
        };

        AVAssetWriterInput *input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:videoSettings];
        input.expectsMediaDataInRealTime = YES;

        if (![writer canAddInput:input]) {
            pinshot_media_write_err(err_buf, err_len, @"AVAssetWriter cannot accept configured video input");
            return NULL;
        }
        [writer addInput:input];

        NSDictionary *pixelAttrs = @{
            (NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA),
            (NSString *)kCVPixelBufferWidthKey: @(width),
            (NSString *)kCVPixelBufferHeightKey: @(height)
        };
        AVAssetWriterInputPixelBufferAdaptor *adaptor =
            [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input
                                                                             sourcePixelBufferAttributes:pixelAttrs];

        if (![writer startWriting]) {
            pinshot_media_write_err(err_buf, err_len, writer.error.localizedDescription ?: @"AVAssetWriter startWriting failed");
            return NULL;
        }

        PinShotMacRecorder *rec = [[PinShotMacRecorder alloc] init];
        rec.writer = writer;
        rec.videoInput = input;
        rec.adaptor = adaptor;
        rec.width = width;
        rec.height = height;
        rec.started = NO;
        return (__bridge_retained void *)rec;
    }
}

int pinshot_macos_recorder_append_rgba(
    void *handle,
    const uint8_t *rgba_bytes,
    uint32_t width,
    uint32_t height,
    int64_t pts_ms,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (handle == NULL || rgba_bytes == NULL) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid recorder handle or frame buffer");
            return -1;
        }
        PinShotMacRecorder *rec = (__bridge PinShotMacRecorder *)handle;
        if (rec.writer.status != AVAssetWriterStatusWriting) {
            pinshot_media_write_err(err_buf, err_len, rec.writer.error.localizedDescription ?: @"Recorder not in writing state");
            return -2;
        }
        if (!rec.videoInput.isReadyForMoreMediaData) {
            return 1; // Frame dropped due to encoder backpressure (non-fatal)
        }

        CMTime pts = CMTimeMake(pts_ms >= 0 ? pts_ms : 0, 1000);
        if (!rec.started) {
            [rec.writer startSessionAtSourceTime:pts];
            rec.started = YES;
        }

        CVPixelBufferPoolRef pool = rec.adaptor.pixelBufferPool;
        CVPixelBufferRef pixelBuffer = NULL;
        CVReturn status = kCVReturnError;
        if (pool != NULL) {
            status = CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, pool, &pixelBuffer);
        } else {
            NSDictionary *attrs = @{
                (NSString *)kCVPixelBufferCGImageCompatibilityKey: @YES,
                (NSString *)kCVPixelBufferCGBitmapContextCompatibilityKey: @YES
            };
            status = CVPixelBufferCreate(
                kCFAllocatorDefault,
                rec.width,
                rec.height,
                kCVPixelFormatType_32BGRA,
                (__bridge CFDictionaryRef)attrs,
                &pixelBuffer
            );
        }

        if (status != kCVReturnSuccess || pixelBuffer == NULL) {
            pinshot_media_write_err(err_buf, err_len, @"Failed to allocate CVPixelBuffer");
            return -3;
        }

        CVPixelBufferLockBaseAddress(pixelBuffer, 0);
        uint8_t *dstBase = (uint8_t *)CVPixelBufferGetBaseAddress(pixelBuffer);
        size_t dstStride = CVPixelBufferGetBytesPerRow(pixelBuffer);
        uint32_t copyW = width < rec.width ? width : rec.width;
        uint32_t copyH = height < rec.height ? height : rec.height;

        for (uint32_t y = 0; y < rec.height; y++) {
            uint8_t *dstRow = dstBase + (size_t)y * dstStride;
            if (y < copyH) {
                const uint8_t *srcRow = rgba_bytes + (size_t)y * (size_t)width * 4;
                for (uint32_t x = 0; x < copyW; x++) {
                    size_t si = (size_t)x * 4;
                    dstRow[si + 0] = srcRow[si + 2]; // B
                    dstRow[si + 1] = srcRow[si + 1]; // G
                    dstRow[si + 2] = srcRow[si + 0]; // R
                    dstRow[si + 3] = srcRow[si + 3]; // A
                }
                if (copyW < rec.width) {
                    memset(dstRow + (size_t)copyW * 4, 0, (size_t)(rec.width - copyW) * 4);
                }
            } else {
                memset(dstRow, 0, dstStride);
            }
        }
        CVPixelBufferUnlockBaseAddress(pixelBuffer, 0);

        BOOL appended = [rec.adaptor appendPixelBuffer:pixelBuffer withPresentationTime:pts];
        CVPixelBufferRelease(pixelBuffer);
        if (!appended) {
            pinshot_media_write_err(err_buf, err_len, rec.writer.error.localizedDescription ?: @"appendPixelBuffer failed");
            return -4;
        }
        return 0;
    }
}

int pinshot_macos_recorder_finish(void *handle, char *err_buf, size_t err_len) {
    @autoreleasepool {
        if (handle == NULL) {
            return 0;
        }
        PinShotMacRecorder *rec = (__bridge_transfer PinShotMacRecorder *)handle;
        if (!rec.started) {
            [rec.writer cancelWriting];
            pinshot_media_write_err(err_buf, err_len, @"未录制到有效画面帧");
            return -3;
        }
        [rec.videoInput markAsFinished];

        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [rec.writer finishWritingWithCompletionHandler:^{
            dispatch_semaphore_signal(sem);
        }];
        dispatch_time_t timeout = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(20 * NSEC_PER_SEC));
        if (dispatch_semaphore_wait(sem, timeout) != 0) {
            pinshot_media_write_err(err_buf, err_len, @"Timed out finalizing AVAssetWriter");
            return -1;
        }
        if (rec.writer.status != AVAssetWriterStatusCompleted) {
            pinshot_media_write_err(err_buf, err_len, rec.writer.error.localizedDescription ?: @"AVAssetWriter did not complete");
            return -2;
        }
        return 0;
    }
}

void pinshot_macos_recorder_cancel(void *handle) {
    @autoreleasepool {
        if (handle == NULL) {
            return;
        }
        PinShotMacRecorder *rec = (__bridge_transfer PinShotMacRecorder *)handle;
        [rec.writer cancelWriting];
    }
}

int pinshot_macos_probe_video(
    const char *input_path,
    uint64_t *out_duration_ms,
    uint32_t *out_width,
    uint32_t *out_height
) {
    @autoreleasepool {
        if (input_path == NULL) {
            return -1;
        }
        NSString *pathStr = [NSString stringWithUTF8String:input_path];
        if (pathStr == nil) {
            return -1;
        }
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:pathStr] options:nil];
        CMTime dur = asset.duration;
        double seconds = CMTimeGetSeconds(dur);
        if (out_duration_ms != NULL) {
            *out_duration_ms = (seconds > 0.0 && isfinite(seconds)) ? (uint64_t)(seconds * 1000.0) : 0;
        }
        NSArray<AVAssetTrack *> *tracks = [asset tracksWithMediaType:AVMediaTypeVideo];
        if (tracks.count > 0) {
            AVAssetTrack *track = tracks[0];
            CGSize natural = CGSizeApplyAffineTransform(track.naturalSize, track.preferredTransform);
            if (out_width != NULL) {
                *out_width = (uint32_t)fabs(natural.width);
            }
            if (out_height != NULL) {
                *out_height = (uint32_t)fabs(natural.height);
            }
        }
        return 0;
    }
}

int pinshot_macos_transcode_mp4(
    const char *input_path,
    const char *output_path,
    uint32_t target_height,
    bool use_hevc,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (input_path == NULL || output_path == NULL) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid transcode paths");
            return -1;
        }
        NSString *inStr = [NSString stringWithUTF8String:input_path];
        NSString *outStr = [NSString stringWithUTF8String:output_path];
        if (inStr == nil || outStr == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid UTF-8 transcode paths");
            return -1;
        }
        NSFileManager *fm = [NSFileManager defaultManager];
        if ([fm fileExistsAtPath:outStr]) {
            [fm removeItemAtPath:outStr error:nil];
        }

        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:inStr] options:nil];
        NSString *preset = AVAssetExportPreset1920x1080;
        if (use_hevc) {
            preset = AVAssetExportPresetHEVC1920x1080;
        } else if (target_height <= 720) {
            preset = AVAssetExportPreset1280x720;
        }

        AVAssetExportSession *session = [[AVAssetExportSession alloc] initWithAsset:asset presetName:preset];
        if (session == nil) {
            session = [[AVAssetExportSession alloc] initWithAsset:asset presetName:AVAssetExportPresetHighestQuality];
        }
        if (session == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Failed to create AVAssetExportSession");
            return -2;
        }
        session.outputURL = [NSURL fileURLWithPath:outStr];
        session.outputFileType = AVFileTypeMPEG4;
        session.shouldOptimizeForNetworkUse = YES;

        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [session exportAsynchronouslyWithCompletionHandler:^{
            dispatch_semaphore_signal(sem);
        }];
        dispatch_time_t timeout = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(180 * NSEC_PER_SEC));
        if (dispatch_semaphore_wait(sem, timeout) != 0) {
            [session cancelExport];
            pinshot_media_write_err(err_buf, err_len, @"AVAssetExportSession timed out");
            return -3;
        }
        if (session.status != AVAssetExportSessionStatusCompleted) {
            pinshot_media_write_err(err_buf, err_len, session.error.localizedDescription ?: @"AVAssetExportSession failed");
            return -4;
        }
        return 0;
    }
}

uint8_t *pinshot_macos_extract_frame_rgba(
    const char *input_path,
    uint64_t timestamp_ms,
    uint32_t max_width,
    uint32_t *out_width,
    uint32_t *out_height,
    size_t *out_len,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (input_path == NULL || out_width == NULL || out_height == NULL || out_len == NULL) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid extract_frame arguments");
            return NULL;
        }
        NSString *inStr = [NSString stringWithUTF8String:input_path];
        if (inStr == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid UTF-8 video path");
            return NULL;
        }
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:inStr] options:nil];
        AVAssetImageGenerator *gen = [[AVAssetImageGenerator alloc] initWithAsset:asset];
        gen.appliesPreferredTrackTransform = YES;
        gen.requestedTimeToleranceBefore = CMTimeMake(100, 1000);
        gen.requestedTimeToleranceAfter = CMTimeMake(100, 1000);
        if (max_width > 0) {
            gen.maximumSize = CGSizeMake((CGFloat)max_width, (CGFloat)max_width);
        }

        CMTime time = CMTimeMake((int64_t)timestamp_ms, 1000);
        NSError *genErr = nil;
        CGImageRef cgImg = [gen copyCGImageAtTime:time actualTime:NULL error:&genErr];
        if (cgImg == NULL) {
            pinshot_media_write_err(err_buf, err_len, genErr.localizedDescription ?: @"AVAssetImageGenerator failed");
            return NULL;
        }

        uint32_t w = (uint32_t)CGImageGetWidth(cgImg);
        uint32_t h = (uint32_t)CGImageGetHeight(cgImg);
        size_t byteLen = (size_t)w * (size_t)h * 4;
        uint8_t *rgba = (uint8_t *)calloc(1, byteLen);
        if (rgba == NULL) {
            CGImageRelease(cgImg);
            pinshot_media_write_err(err_buf, err_len, @"Out of memory allocating frame buffer");
            return NULL;
        }

        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGBitmapInfo info = kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast;
        CGContextRef ctx = CGBitmapContextCreate(rgba, w, h, 8, (size_t)w * 4, cs, info);
        CGColorSpaceRelease(cs);
        if (ctx == NULL) {
            free(rgba);
            CGImageRelease(cgImg);
            pinshot_media_write_err(err_buf, err_len, @"Failed to create CGBitmapContext");
            return NULL;
        }
        CGContextDrawImage(ctx, CGRectMake(0, 0, (CGFloat)w, (CGFloat)h), cgImg);
        CGContextRelease(ctx);
        CGImageRelease(cgImg);

        *out_width = w;
        *out_height = h;
        *out_len = byteLen;
        return rgba;
    }
}

void pinshot_macos_free_bytes(uint8_t *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
