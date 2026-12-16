#import "H264Player.h"
#import <UIKit/UIKit.h>
#import <CoreMedia/CoreMedia.h>

@interface H264Player () {
    CMVideoFormatDescriptionRef _format;
    NSData *_sps;
    NSData *_pps;
    volatile int _dropped;
    BOOL _needKey;
}
@end

@implementation H264Player

- (instancetype)init {
    if ((self = [super init])) {
        _layer = [[AVSampleBufferDisplayLayer alloc] init];
        _layer.videoGravity = AVLayerVideoGravityResizeAspect;
        _layer.backgroundColor = [UIColor blackColor].CGColor;
        _layer.opaque = YES;
        _needKey = YES;
    }
    return self;
}

- (void)dealloc {
    if (_format) CFRelease(_format);
}

- (void)rebuildFormat {
    if (_sps == nil || _pps == nil) return;
    const uint8_t *sets[2] = { (const uint8_t *)_sps.bytes, (const uint8_t *)_pps.bytes };
    const size_t sizes[2] = { _sps.length, _pps.length };
    CMVideoFormatDescriptionRef fmt = NULL;
    OSStatus st = CMVideoFormatDescriptionCreateFromH264ParameterSets(kCFAllocatorDefault, 2, sets, sizes, 4, &fmt);
    if (st != noErr || fmt == NULL) return;
    if (_format) CFRelease(_format);
    _format = fmt;
    _needKey = YES;
    CMVideoDimensions dim = CMVideoFormatDescriptionGetDimensions(fmt);
    if (self.sizeChanged) self.sizeChanged(CGSizeMake(dim.width, dim.height));
}

- (int)takeDroppedCount {
    return __sync_lock_test_and_set(&_dropped, 0);
}

- (void)submitAccessUnit:(const uint8_t *)d length:(size_t)len {
    BOOL isKey = NO;
    NSMutableData *vcl = [NSMutableData dataWithCapacity:len];
    BOOL paramsChanged = NO;

    size_t pos = 0;
    while (pos + 4 <= len) {
        uint32_t n = ((uint32_t)d[pos] << 24) | ((uint32_t)d[pos + 1] << 16)
                   | ((uint32_t)d[pos + 2] << 8) | (uint32_t)d[pos + 3];
        pos += 4;
        if (n == 0 || pos + n > len) break;
        int type = d[pos] & 0x1F;
        if (type == 7) {
            NSData *nal = [NSData dataWithBytes:d + pos length:n];
            if (![nal isEqualToData:_sps]) { _sps = nal; paramsChanged = YES; }
        } else if (type == 8) {
            NSData *nal = [NSData dataWithBytes:d + pos length:n];
            if (![nal isEqualToData:_pps]) { _pps = nal; paramsChanged = YES; }
        } else if (type == 1 || type == 5) {
            if (type == 5) isKey = YES;
            [vcl appendBytes:d + pos - 4 length:n + 4];
        }
        pos += n;
    }

    if (paramsChanged) [self rebuildFormat];
    if (_format == NULL || vcl.length == 0) return;

    if (_layer.status == AVQueuedSampleBufferRenderingStatusFailed) {
        [_layer flush];
        _needKey = YES;
    }
    if (_needKey && !isKey) { __sync_fetch_and_add(&_dropped, 1); return; }
    if (!_layer.readyForMoreMediaData) {
        _needKey = YES;
        __sync_fetch_and_add(&_dropped, 1);
        return;
    }
    if (isKey) _needKey = NO;

    CMBlockBufferRef block = NULL;
    OSStatus st = CMBlockBufferCreateWithMemoryBlock(kCFAllocatorDefault, NULL, vcl.length, kCFAllocatorDefault,
                                                     NULL, 0, vcl.length, kCMBlockBufferAssureMemoryNowFlag, &block);
    if (st != kCMBlockBufferNoErr || block == NULL) return;
    st = CMBlockBufferReplaceDataBytes(vcl.bytes, block, 0, vcl.length);
    if (st != kCMBlockBufferNoErr) { CFRelease(block); return; }

    CMSampleTimingInfo timing;
    timing.duration = kCMTimeInvalid;
    timing.presentationTimeStamp = kCMTimeInvalid;
    timing.decodeTimeStamp = kCMTimeInvalid;
    const size_t sampleSize = vcl.length;
    CMSampleBufferRef sample = NULL;
    st = CMSampleBufferCreate(kCFAllocatorDefault, block, true, NULL, NULL, _format, 1, 1, &timing, 1, &sampleSize, &sample);
    CFRelease(block);
    if (st != noErr || sample == NULL) return;

    CFArrayRef atts = CMSampleBufferGetSampleAttachmentsArray(sample, YES);
    if (atts != NULL && CFArrayGetCount(atts) > 0) {
        CFMutableDictionaryRef dict = (CFMutableDictionaryRef)CFArrayGetValueAtIndex(atts, 0);
        CFDictionarySetValue(dict, kCMSampleAttachmentKey_DisplayImmediately, kCFBooleanTrue);
    }
    [_layer enqueueSampleBuffer:sample];
    CFRelease(sample);
}

@end
