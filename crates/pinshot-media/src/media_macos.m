#import <Foundation/Foundation.h>
#import <AVFoundation/AVFoundation.h>
#import <AudioToolbox/AudioToolbox.h>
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

@class PinShotMacAudioDelegate;

@interface PinShotMacRecorder : NSObject
@property (nonatomic, strong) AVAssetWriter *writer;
@property (nonatomic, strong) AVAssetWriterInput *videoInput;
@property (nonatomic, strong) AVAssetWriterInputPixelBufferAdaptor *adaptor;
@property (nonatomic, strong) AVAssetWriterInput *audioInput;
@property (nonatomic, strong) AVCaptureSession *captureSession;
@property (nonatomic, strong) PinShotMacAudioDelegate *audioDelegate;
@property (nonatomic, strong) dispatch_queue_t audioQueue;
@property (nonatomic, assign) uint32_t width;
@property (nonatomic, assign) uint32_t height;
@property (atomic, assign) BOOL started;
@property (atomic, assign) BOOL paused;
@property (atomic, assign) BOOL finishing;
@property (atomic, assign) BOOL hasAudio;
@property (atomic, assign) BOOL audioSampleAppended;
@property (atomic, assign) int64_t latestVideoPtsMs;
@property (atomic, assign) float micLevel;
@property (nonatomic, assign) CMTime lastAudioEndPts;
@end

@implementation PinShotMacRecorder
@end

static float pinshot_compute_cmsample_rms(CMSampleBufferRef sampleBuffer) {
    CMBlockBufferRef block = CMSampleBufferGetDataBuffer(sampleBuffer);
    if (block == NULL) {
        return 0.0f;
    }
    size_t lengthAtOffset = 0;
    size_t totalLength = 0;
    char *dataPtr = NULL;
    if (CMBlockBufferGetDataPointer(block, 0, &lengthAtOffset, &totalLength, &dataPtr) != kCMBlockBufferNoErr
        || dataPtr == NULL
        || lengthAtOffset == 0) {
        return 0.0f;
    }

    CMFormatDescriptionRef fmtDesc = CMSampleBufferGetFormatDescription(sampleBuffer);
    const AudioStreamBasicDescription *asbd = fmtDesc != NULL
        ? CMAudioFormatDescriptionGetStreamBasicDescription(fmtDesc)
        : NULL;

    double sumSq = 0.0;
    size_t sampleCount = 0;

    if (asbd != NULL && (asbd->mFormatFlags & kAudioFormatFlagIsFloat) != 0 && asbd->mBitsPerChannel == 32) {
        size_t count = lengthAtOffset / sizeof(float);
        size_t step = count > 2048 ? (count / 2048) : 1;
        const float *floats = (const float *)dataPtr;
        for (size_t i = 0; i < count; i += step) {
            double v = (double)floats[i];
            if (isfinite(v)) {
                if (v > 1.0) v = 1.0;
                if (v < -1.0) v = -1.0;
                sumSq += v * v;
                sampleCount++;
            }
        }
    } else if (asbd != NULL && asbd->mBitsPerChannel == 16) {
        size_t count = lengthAtOffset / sizeof(int16_t);
        size_t step = count > 2048 ? (count / 2048) : 1;
        const int16_t *pcm = (const int16_t *)dataPtr;
        for (size_t i = 0; i < count; i += step) {
            double v = (double)pcm[i] / 32767.0;
            sumSq += v * v;
            sampleCount++;
        }
    }

    if (sampleCount == 0) {
        return 0.0f;
    }
    double rms = sqrt(sumSq / (double)sampleCount);
    if (!isfinite(rms) || rms < 0.0) return 0.0f;
    if (rms > 1.0) return 1.0f;
    return (float)rms;
}

@interface PinShotMacAudioDelegate : NSObject <AVCaptureAudioDataOutputSampleBufferDelegate>
@property (nonatomic, weak) PinShotMacRecorder *recorder;
@end

@implementation PinShotMacAudioDelegate

- (void)captureOutput:(AVCaptureOutput *)output
didOutputSampleBuffer:(CMSampleBufferRef)sampleBuffer
       fromConnection:(AVCaptureConnection *)connection {
    (void)output;
    (void)connection;
    PinShotMacRecorder *rec = self.recorder;
    if (rec == nil) {
        return;
    }

    float rawLevel = pinshot_compute_cmsample_rms(sampleBuffer);

    @synchronized(rec) {
        if (rec.finishing || !rec.started || rec.paused || rec.audioInput == nil) {
            rec.micLevel = 0.0f;
            return;
        }
        rec.micLevel = rec.micLevel * 0.35f + rawLevel * 0.65f;
        if (rec.writer.status != AVAssetWriterStatusWriting || !rec.audioInput.isReadyForMoreMediaData) {
            return;
        }

        CMItemCount count = 0;
        if (CMSampleBufferGetSampleTimingInfoArray(sampleBuffer, 0, NULL, &count) != noErr || count <= 0) {
            return;
        }
        CMSampleTimingInfo *timing = (CMSampleTimingInfo *)calloc((size_t)count, sizeof(CMSampleTimingInfo));
        if (timing == NULL) {
            return;
        }
        if (CMSampleBufferGetSampleTimingInfoArray(sampleBuffer, count, timing, &count) != noErr) {
            free(timing);
            return;
        }

        CMTime videoPts = CMTimeMake(rec.latestVideoPtsMs, 1000);
        CMTime startPts = videoPts;
        if (CMTIME_IS_VALID(rec.lastAudioEndPts) && CMTimeCompare(rec.lastAudioEndPts, startPts) > 0) {
            startPts = rec.lastAudioEndPts;
        }

        CMTime origFirstPts = timing[0].presentationTimeStamp;
        for (CMItemCount i = 0; i < count; i++) {
            CMTime relOffset = kCMTimeZero;
            if (CMTIME_IS_VALID(origFirstPts) && CMTIME_IS_VALID(timing[i].presentationTimeStamp)) {
                relOffset = CMTimeSubtract(timing[i].presentationTimeStamp, origFirstPts);
                if (CMTimeCompare(relOffset, kCMTimeZero) < 0) {
                    relOffset = kCMTimeZero;
                }
            }
            timing[i].presentationTimeStamp = CMTimeAdd(startPts, relOffset);
            timing[i].decodeTimeStamp = kCMTimeInvalid;
        }

        CMSampleBufferRef retimed = NULL;
        OSStatus copyStatus = CMSampleBufferCreateCopyWithNewTiming(
            kCFAllocatorDefault,
            sampleBuffer,
            count,
            timing,
            &retimed
        );
        free(timing);

        if (copyStatus == noErr && retimed != NULL) {
            if ([rec.audioInput appendSampleBuffer:retimed]) {
                CMTime bufDur = CMSampleBufferGetDuration(retimed);
                if (!CMTIME_IS_VALID(bufDur) || CMTimeCompare(bufDur, kCMTimeZero) <= 0) {
                    CMItemCount numSamples = CMSampleBufferGetNumSamples(retimed);
                    bufDur = numSamples > 0 ? CMTimeMake((int64_t)numSamples, 48000) : CMTimeMake(21, 1000);
                }
                rec.lastAudioEndPts = CMTimeAdd(startPts, bufDur);
                rec.audioSampleAppended = YES;
            }
            CFRelease(retimed);
        }
    }
}

@end

char *pinshot_macos_list_audio_inputs_json(void) {
    @autoreleasepool {
        // Avoid `@available(macOS 14.0, *)` because Rust Release LTO links with `-nodefaultlibs`
        // (omitting `libclang_rt.osx.a`'s `___isPlatformVersionAtLeast` under MACOSX_DEPLOYMENT_TARGET=12.0).
        NSMutableArray<AVCaptureDeviceType> *deviceTypes = [NSMutableArray array];
        NSOperatingSystemVersion macOS14 = { 14, 0, 0 };
        BOOL isMacOS14Plus = [[NSProcessInfo processInfo] isOperatingSystemAtLeastVersion:macOS14];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wunguarded-availability-new"
#pragma clang diagnostic ignored "-Wtautological-pointer-compare"
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        if (isMacOS14Plus) {
            if (&AVCaptureDeviceTypeMicrophone != NULL && AVCaptureDeviceTypeMicrophone != nil) {
                [deviceTypes addObject:AVCaptureDeviceTypeMicrophone];
            }
            if (&AVCaptureDeviceTypeExternal != NULL && AVCaptureDeviceTypeExternal != nil) {
                [deviceTypes addObject:AVCaptureDeviceTypeExternal];
            }
        }
        if (deviceTypes.count == 0) {
            if (&AVCaptureDeviceTypeBuiltInMicrophone != NULL && AVCaptureDeviceTypeBuiltInMicrophone != nil) {
                [deviceTypes addObject:AVCaptureDeviceTypeBuiltInMicrophone];
            }
            if (&AVCaptureDeviceTypeExternalUnknown != NULL && AVCaptureDeviceTypeExternalUnknown != nil) {
                [deviceTypes addObject:AVCaptureDeviceTypeExternalUnknown];
            }
        }
#pragma clang diagnostic pop
        if (deviceTypes.count == 0) {
            return strdup("[]");
        }

        AVCaptureDeviceDiscoverySession *session =
            [AVCaptureDeviceDiscoverySession discoverySessionWithDeviceTypes:deviceTypes
                                                                   mediaType:AVMediaTypeAudio
                                                                    position:AVCaptureDevicePositionUnspecified];
        AVCaptureDevice *defaultDev = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeAudio];
        NSString *defaultUid = defaultDev != nil ? defaultDev.uniqueID : @"";

        NSMutableArray<NSDictionary *> *items = [NSMutableArray array];
        for (AVCaptureDevice *dev in session.devices) {
            NSString *uid = dev.uniqueID ?: @"";
            NSString *name = dev.localizedName ?: @"Microphone";
            if (uid.length == 0) {
                continue;
            }
            BOOL isDef = [uid isEqualToString:defaultUid];
            [items addObject:@{
                @"id": uid,
                @"name": name,
                @"isDefault": @(isDef)
            }];
        }

        NSData *jsonData = [NSJSONSerialization dataWithJSONObject:items options:0 error:nil];
        if (jsonData == nil) {
            return strdup("[]");
        }
        NSString *jsonStr = [[NSString alloc] initWithData:jsonData encoding:NSUTF8StringEncoding];
        if (jsonStr == nil) {
            return strdup("[]");
        }
        const char *utf8 = [jsonStr UTF8String];
        return utf8 != NULL ? strdup(utf8) : strdup("[]");
    }
}

void pinshot_macos_free_cstr(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}

void *pinshot_macos_recorder_create(
    const char *output_path,
    uint32_t width,
    uint32_t height,
    uint32_t fps,
    uint32_t bitrate,
    bool use_hevc,
    bool record_microphone,
    const char *microphone_device_id,
    bool *out_has_audio,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (out_has_audio != NULL) {
            *out_has_audio = false;
        }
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
        uint32_t safeFps = fps > 0 ? fps : 30;
        uint32_t safeBitrate = bitrate > 0 ? bitrate : 5000000;

        // Check/request microphone permission once before initializing writer attempts.
        BOOL micAllowed = NO;
        if (record_microphone) {
            micAllowed = YES;
            if (@available(macOS 10.14, *)) {
                AVAuthorizationStatus authStatus =
                    [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
                if (authStatus == AVAuthorizationStatusAuthorized) {
                    micAllowed = YES;
                } else if (authStatus == AVAuthorizationStatusNotDetermined
                           && ![NSThread isMainThread]) {
                    __block BOOL granted = NO;
                    dispatch_semaphore_t authSem = dispatch_semaphore_create(0);
                    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio
                                             completionHandler:^(BOOL allowed) {
                        granted = allowed;
                        dispatch_semaphore_signal(authSem);
                    }];
                    dispatch_time_t authTimeout =
                        dispatch_time(DISPATCH_TIME_NOW, (int64_t)(3 * NSEC_PER_SEC));
                    if (dispatch_semaphore_wait(authSem, authTimeout) == 0) {
                        micAllowed = granted;
                    } else {
                        micAllowed = NO;
                    }
                } else {
                    micAllowed = NO;
                }
            }
        }

        // Try HEVC when requested, automatically falling back to H.264 on older Macs/VMs
        // where VideoToolbox HEVC encoding is unavailable.
        NSArray<NSString *> *codecAttempts = use_hevc
            ? @[ AVVideoCodecTypeHEVC, AVVideoCodecTypeH264 ]
            : @[ AVVideoCodecTypeH264 ];
        NSString *lastErrMsg = @"Failed to create AVAssetWriter";

        for (NSUInteger attemptIdx = 0; attemptIdx < codecAttempts.count; attemptIdx++) {
            NSString *codecType = codecAttempts[attemptIdx];
            if ([fm fileExistsAtPath:pathStr]) {
                [fm removeItemAtPath:pathStr error:nil];
            }

            NSError *writerErr = nil;
            AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:url
                                                             fileType:AVFileTypeMPEG4
                                                                error:&writerErr];
            if (writer == nil) {
                lastErrMsg = writerErr.localizedDescription ?: @"Failed to create AVAssetWriter";
                continue;
            }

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

            AVAssetWriterInput *input =
                [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo
                                                   outputSettings:videoSettings];
            input.expectsMediaDataInRealTime = YES;

            if (![writer canAddInput:input]) {
                lastErrMsg = @"AVAssetWriter cannot accept configured video input";
                continue;
            }
            [writer addInput:input];

            NSDictionary *pixelAttrs = @{
                (NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA),
                (NSString *)kCVPixelBufferWidthKey: @(width),
                (NSString *)kCVPixelBufferHeightKey: @(height)
            };
            AVAssetWriterInputPixelBufferAdaptor *adaptor =
                [AVAssetWriterInputPixelBufferAdaptor
                    assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input
                                               sourcePixelBufferAttributes:pixelAttrs];

            PinShotMacRecorder *rec = [[PinShotMacRecorder alloc] init];
            rec.writer = writer;
            rec.videoInput = input;
            rec.adaptor = adaptor;
            rec.width = width;
            rec.height = height;
            rec.started = NO;
            rec.paused = NO;
            rec.finishing = NO;
            rec.hasAudio = NO;
            rec.audioSampleAppended = NO;
            rec.latestVideoPtsMs = 0;
            rec.micLevel = 0.0f;
            rec.lastAudioEndPts = kCMTimeInvalid;

            // Optional hardware AAC microphone capture (gracefully degrades to video-only on denied mic)
            if (record_microphone && micAllowed) {
                AVCaptureDevice *micDevice = nil;
                if (microphone_device_id != NULL && strlen(microphone_device_id) > 0) {
                    NSString *requestedId = [NSString stringWithUTF8String:microphone_device_id];
                    if (requestedId != nil && requestedId.length > 0) {
                        micDevice = [AVCaptureDevice deviceWithUniqueID:requestedId];
                    }
                }
                if (micDevice == nil) {
                    micDevice = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeAudio];
                }
                NSError *micErr = nil;
                AVCaptureDeviceInput *micInput = micDevice != nil
                    ? [AVCaptureDeviceInput deviceInputWithDevice:micDevice error:&micErr]
                    : nil;
                if (micInput != nil) {
                    NSDictionary *audioSettings = @{
                        AVFormatIDKey: @(kAudioFormatMPEG4AAC),
                        AVNumberOfChannelsKey: @(2),
                        AVSampleRateKey: @(48000),
                        AVEncoderBitRateKey: @(128000)
                    };
                    AVAssetWriterInput *audioInput =
                        [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeAudio
                                                           outputSettings:audioSettings];
                    audioInput.expectsMediaDataInRealTime = YES;
                    if ([writer canAddInput:audioInput]) {
                        AVCaptureSession *session = [[AVCaptureSession alloc] init];
                        AVCaptureAudioDataOutput *audioOut = [[AVCaptureAudioDataOutput alloc] init];
                        if ([session canAddInput:micInput] && [session canAddOutput:audioOut]) {
                            [session addInput:micInput];
                            [session addOutput:audioOut];
                            dispatch_queue_t q = dispatch_queue_create(
                                "cn.fwpt.pinshot.audio",
                                DISPATCH_QUEUE_SERIAL
                            );
                            PinShotMacAudioDelegate *delegate = [[PinShotMacAudioDelegate alloc] init];
                            delegate.recorder = rec;
                            [audioOut setSampleBufferDelegate:delegate queue:q];

                            [writer addInput:audioInput];
                            rec.audioInput = audioInput;
                            rec.captureSession = session;
                            rec.audioDelegate = delegate;
                            rec.audioQueue = q;
                            rec.hasAudio = YES;
                        }
                    }
                }
            }

            if (![writer startWriting]) {
                lastErrMsg = writer.error.localizedDescription ?: @"AVAssetWriter startWriting failed";
                continue;
            }

            if (rec.captureSession != nil) {
                [rec.captureSession startRunning];
            }
            if (out_has_audio != NULL) {
                *out_has_audio = rec.hasAudio ? true : false;
            }
            return (__bridge_retained void *)rec;
        }

        if ([fm fileExistsAtPath:pathStr]) {
            [fm removeItemAtPath:pathStr error:nil];
        }
        pinshot_media_write_err(err_buf, err_len, lastErrMsg);
        return NULL;
    }
}

void pinshot_macos_recorder_set_paused(void *handle, bool paused) {
    if (handle == NULL) {
        return;
    }
    PinShotMacRecorder *rec = (__bridge PinShotMacRecorder *)handle;
    @synchronized(rec) {
        rec.paused = paused ? YES : NO;
        if (paused) {
            rec.micLevel = 0.0f;
        }
    }
}

float pinshot_macos_recorder_get_mic_level(void *handle) {
    if (handle == NULL) {
        return 0.0f;
    }
    PinShotMacRecorder *rec = (__bridge PinShotMacRecorder *)handle;
    return rec.micLevel;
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
        @synchronized(rec) {
            rec.latestVideoPtsMs = pts_ms >= 0 ? pts_ms : 0;
            if (!rec.started) {
                [rec.writer startSessionAtSourceTime:pts];
                rec.started = YES;
            }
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

        if (CVPixelBufferLockBaseAddress(pixelBuffer, 0) != kCVReturnSuccess) {
            CVPixelBufferRelease(pixelBuffer);
            pinshot_media_write_err(err_buf, err_len, @"Failed to lock CVPixelBuffer base address");
            return -3;
        }
        uint8_t *dstBase = (uint8_t *)CVPixelBufferGetBaseAddress(pixelBuffer);
        if (dstBase == NULL) {
            CVPixelBufferUnlockBaseAddress(pixelBuffer, 0);
            CVPixelBufferRelease(pixelBuffer);
            pinshot_media_write_err(err_buf, err_len, @"CVPixelBuffer base address is NULL");
            return -3;
        }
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

int pinshot_macos_recorder_finish(void *handle, bool *out_has_audio, char *err_buf, size_t err_len) {
    @autoreleasepool {
        if (out_has_audio != NULL) {
            *out_has_audio = false;
        }
        if (handle == NULL) {
            return 0;
        }
        PinShotMacRecorder *rec = (__bridge_transfer PinShotMacRecorder *)handle;
        @synchronized(rec) {
            rec.finishing = YES;
        }
        if (rec.captureSession != nil) {
            [rec.captureSession stopRunning];
        }
        if (rec.audioQueue != nil) {
            dispatch_sync(rec.audioQueue, ^{});
        }
        if (!rec.started) {
            [rec.writer cancelWriting];
            pinshot_media_write_err(err_buf, err_len, @"未录制到有效画面帧");
            return -3;
        }
        [rec.videoInput markAsFinished];
        if (rec.audioInput != nil) {
            [rec.audioInput markAsFinished];
        }

        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [rec.writer finishWritingWithCompletionHandler:^{
            dispatch_semaphore_signal(sem);
        }];
        dispatch_time_t timeout = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(20 * NSEC_PER_SEC));
        if (dispatch_semaphore_wait(sem, timeout) != 0) {
            [rec.writer cancelWriting];
            pinshot_media_write_err(err_buf, err_len, @"Timed out finalizing AVAssetWriter");
            return -1;
        }
        if (rec.writer.status != AVAssetWriterStatusCompleted) {
            pinshot_media_write_err(err_buf, err_len, rec.writer.error.localizedDescription ?: @"AVAssetWriter did not complete");
            return -2;
        }
        if (out_has_audio != NULL) {
            *out_has_audio = (rec.hasAudio && rec.audioSampleAppended) ? true : false;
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
        @synchronized(rec) {
            rec.finishing = YES;
        }
        if (rec.captureSession != nil) {
            [rec.captureSession stopRunning];
        }
        if (rec.audioQueue != nil) {
            dispatch_sync(rec.audioQueue, ^{});
        }
        [rec.writer cancelWriting];
    }
}

int pinshot_macos_probe_video(
    const char *input_path,
    uint64_t *out_duration_ms,
    uint32_t *out_width,
    uint32_t *out_height,
    bool *out_has_audio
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
        if (out_has_audio != NULL) {
            NSArray<AVAssetTrack *> *audioTracks = [asset tracksWithMediaType:AVMediaTypeAudio];
            *out_has_audio = (audioTracks.count > 0) ? true : false;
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
        NSArray<NSString *> *compatible = [AVAssetExportSession exportPresetsCompatibleWithAsset:asset];
        NSString *preset = AVAssetExportPreset1920x1080;
        if (use_hevc) {
            preset = [compatible containsObject:AVAssetExportPresetHEVC1920x1080]
                ? AVAssetExportPresetHEVC1920x1080
                : AVAssetExportPreset1920x1080;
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

int pinshot_macos_trim_speed_mp4(
    const char *input_path,
    const char *output_path,
    double start_sec,
    double end_sec,
    double speed_factor,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (input_path == NULL || output_path == NULL) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid trim/speed paths");
            return -1;
        }
        NSString *inStr = [NSString stringWithUTF8String:input_path];
        NSString *outStr = [NSString stringWithUTF8String:output_path];
        if (inStr == nil || outStr == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid UTF-8 trim/speed paths");
            return -1;
        }
        NSFileManager *fm = [NSFileManager defaultManager];
        if ([fm fileExistsAtPath:outStr]) {
            [fm removeItemAtPath:outStr error:nil];
        }

        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:inStr] options:nil];
        double totalSec = CMTimeGetSeconds(asset.duration);
        if (!isfinite(totalSec) || totalSec <= 0.05) {
            pinshot_media_write_err(err_buf, err_len, @"源视频时长无效，无法裁剪");
            return -2;
        }

        double safeStart = isfinite(start_sec) && start_sec > 0.0 ? start_sec : 0.0;
        if (safeStart >= totalSec - 0.05) {
            safeStart = fmax(0.0, totalSec - 0.1);
        }
        double safeEnd = (isfinite(end_sec) && end_sec > safeStart + 0.05)
            ? fmin(end_sec, totalSec)
            : totalSec;
        double spanSec = fmax(0.05, safeEnd - safeStart);
        double safeSpeed = (isfinite(speed_factor) && speed_factor >= 0.5 && speed_factor <= 16.0)
            ? speed_factor
            : 1.0;

        AVMutableComposition *composition = [AVMutableComposition composition];
        CMTime startTime = CMTimeMakeWithSeconds(safeStart, 600);
        CMTime clipDur = CMTimeMakeWithSeconds(spanSec, 600);
        CMTimeRange srcRange = CMTimeRangeMake(startTime, clipDur);

        NSError *insertErr = nil;
        if (![composition insertTimeRange:srcRange ofAsset:asset atTime:kCMTimeZero error:&insertErr]) {
            pinshot_media_write_err(
                err_buf,
                err_len,
                insertErr.localizedDescription ?: @"AVMutableComposition insertTimeRange failed"
            );
            return -3;
        }

        if (fabs(safeSpeed - 1.0) > 0.01) {
            double scaledSec = fmax(0.05, spanSec / safeSpeed);
            CMTime scaledDur = CMTimeMakeWithSeconds(scaledSec, 600);
            [composition scaleTimeRange:CMTimeRangeMake(kCMTimeZero, clipDur) toDuration:scaledDur];
        }

        AVAssetExportSession *session =
            [[AVAssetExportSession alloc] initWithAsset:composition
                                             presetName:AVAssetExportPresetHighestQuality];
        if (session == nil) {
            session = [[AVAssetExportSession alloc] initWithAsset:composition
                                                       presetName:AVAssetExportPreset1920x1080];
        }
        if (session == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Failed to create AVAssetExportSession for trim/speed");
            return -4;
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
            pinshot_media_write_err(err_buf, err_len, @"AVAssetExportSession trim/speed timed out");
            return -5;
        }
        if (session.status != AVAssetExportSessionStatusCompleted) {
            pinshot_media_write_err(
                err_buf,
                err_len,
                session.error.localizedDescription ?: @"AVAssetExportSession trim/speed failed"
            );
            return -6;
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
            // Height=0 keeps vertical dimension unconstrained so portrait clips are not over-shrunk.
            gen.maximumSize = CGSizeMake((CGFloat)max_width, 0);
        }

        uint64_t effectiveMs = timestamp_ms;
        double durSec = CMTimeGetSeconds(asset.duration);
        if (isfinite(durSec) && durSec > 0.0) {
            uint64_t durMs = (uint64_t)(durSec * 1000.0);
            uint64_t maxMs = durMs > 1 ? (durMs - 1) : 0;
            if (effectiveMs > maxMs) {
                effectiveMs = maxMs;
            }
        }

        CMTime time = CMTimeMake((int64_t)effectiveMs, 1000);
        NSError *genErr = nil;
        CGImageRef cgImg = [gen copyCGImageAtTime:time actualTime:NULL error:&genErr];
        if (cgImg == NULL) {
            // Retry once with unbounded tolerance at t=0 for ultra-short or sparse-keyframe clips.
            gen.requestedTimeToleranceBefore = kCMTimePositiveInfinity;
            gen.requestedTimeToleranceAfter = kCMTimePositiveInfinity;
            genErr = nil;
            cgImg = [gen copyCGImageAtTime:kCMTimeZero actualTime:NULL error:&genErr];
        }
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

int pinshot_macos_mux_studio_audio(
    const char *video_only_path,
    const char *audio_source_path,
    const char *output_path,
    const uint64_t *seg_start_ms,
    const uint64_t *seg_end_ms,
    const double *seg_speed,
    const uint8_t *seg_muted,
    size_t seg_count,
    float master_gain,
    char *err_buf,
    size_t err_len
) {
    @autoreleasepool {
        if (video_only_path == NULL || audio_source_path == NULL || output_path == NULL) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid studio mux paths");
            return -1;
        }
        NSString *vidStr = [NSString stringWithUTF8String:video_only_path];
        NSString *audStr = [NSString stringWithUTF8String:audio_source_path];
        NSString *outStr = [NSString stringWithUTF8String:output_path];
        if (vidStr == nil || audStr == nil || outStr == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Invalid UTF-8 studio mux paths");
            return -1;
        }

        NSFileManager *fm = [NSFileManager defaultManager];
        if ([fm fileExistsAtPath:outStr]) {
            [fm removeItemAtPath:outStr error:nil];
        }

        AVURLAsset *vidAsset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:vidStr] options:nil];
        AVURLAsset *audAsset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:audStr] options:nil];
        AVAssetTrack *vidTrack = [[vidAsset tracksWithMediaType:AVMediaTypeVideo] firstObject];
        AVAssetTrack *audTrack = [[audAsset tracksWithMediaType:AVMediaTypeAudio] firstObject];
        if (vidTrack == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Missing rendered video track");
            return -2;
        }
        if (audTrack == nil || seg_count == 0 || master_gain <= 0.001f) {
            NSError *copyErr = nil;
            if (![fm copyItemAtPath:vidStr toPath:outStr error:&copyErr]) {
                pinshot_media_write_err(err_buf, err_len, copyErr.localizedDescription ?: @"Copy rendered video failed");
                return -3;
            }
            return 0;
        }

        AVMutableComposition *comp = [AVMutableComposition composition];
        AVMutableCompositionTrack *compVideo = [comp addMutableTrackWithMediaType:AVMediaTypeVideo
                                                                 preferredTrackID:kCMPersistentTrackID_Invalid];
        NSError *err = nil;
        CMTime vidDur = vidAsset.duration;
        if (![compVideo insertTimeRange:CMTimeRangeMake(kCMTimeZero, vidDur)
                                ofTrack:vidTrack
                                 atTime:kCMTimeZero
                                  error:&err]) {
            pinshot_media_write_err(err_buf, err_len, err.localizedDescription ?: @"Insert video track failed");
            return -4;
        }

        AVMutableCompositionTrack *compAudio = [comp addMutableTrackWithMediaType:AVMediaTypeAudio
                                                                 preferredTrackID:kCMPersistentTrackID_Invalid];
        double audTotalSec = CMTimeGetSeconds(audAsset.duration);
        CMTime outCursor = kCMTimeZero;
        for (size_t i = 0; i < seg_count; i++) {
            double s0 = (double)seg_start_ms[i] / 1000.0;
            double s1 = (double)seg_end_ms[i] / 1000.0;
            if (isfinite(audTotalSec) && audTotalSec > 0.05) {
                if (s0 >= audTotalSec) {
                    continue;
                }
                if (s1 > audTotalSec) {
                    s1 = audTotalSec;
                }
            }
            if (s1 <= s0 + 0.02) {
                continue;
            }
            double spd = (isfinite(seg_speed[i]) && seg_speed[i] >= 0.25 && seg_speed[i] <= 8.0) ? seg_speed[i] : 1.0;
            double srcSpan = s1 - s0;
            double outSpan = fmax(0.02, srcSpan / spd);
            CMTime srcStart = CMTimeMakeWithSeconds(s0, 600);
            CMTime srcDur = CMTimeMakeWithSeconds(srcSpan, 600);
            CMTime outDur = CMTimeMakeWithSeconds(outSpan, 600);

            if (seg_muted[i] != 0) {
                [compAudio insertEmptyTimeRange:CMTimeRangeMake(outCursor, outDur)];
            } else {
                NSError *aErr = nil;
                if ([compAudio insertTimeRange:CMTimeRangeMake(srcStart, srcDur)
                                       ofTrack:audTrack
                                        atTime:outCursor
                                         error:&aErr]) {
                    if (fabs(spd - 1.0) > 0.01) {
                        [compAudio scaleTimeRange:CMTimeRangeMake(outCursor, srcDur) toDuration:outDur];
                    }
                } else {
                    [compAudio insertEmptyTimeRange:CMTimeRangeMake(outCursor, outDur)];
                }
            }
            outCursor = CMTimeAdd(outCursor, outDur);
        }

        AVAssetExportSession *session =
            [[AVAssetExportSession alloc] initWithAsset:comp presetName:AVAssetExportPresetHighestQuality];
        if (session == nil) {
            pinshot_media_write_err(err_buf, err_len, @"Failed to create AVAssetExportSession for studio mux");
            return -5;
        }
        float clampedGain = fminf(fmaxf(master_gain, 0.0f), 1.0f);
        if (fabsf(clampedGain - 1.0f) > 0.02f) {
            AVMutableAudioMix *mix = [AVMutableAudioMix audioMix];
            AVMutableAudioMixInputParameters *params =
                [AVMutableAudioMixInputParameters audioMixInputParametersWithTrack:compAudio];
            [params setVolume:clampedGain atTime:kCMTimeZero];
            mix.inputParameters = @[params];
            session.audioMix = mix;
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
            pinshot_media_write_err(err_buf, err_len, @"Studio audio mux timed out");
            return -6;
        }
        if (session.status != AVAssetExportSessionStatusCompleted) {
            pinshot_media_write_err(err_buf, err_len, session.error.localizedDescription ?: @"Studio audio mux failed");
            return -7;
        }
        return 0;
    }
}
