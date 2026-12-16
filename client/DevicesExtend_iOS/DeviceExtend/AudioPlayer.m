#import "AudioPlayer.h"
#import "AudioRing.h"
#import "Net.h"
#import <AudioToolbox/AudioToolbox.h>
#import <AVFoundation/AVFoundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <UIKit/UIKit.h>
#include <errno.h>
#include <sys/socket.h>

static const int kBufferMs    = 20;
static const int kBufferCount = 3;
static const int kPrebufferMs = 40;
static const int kMaxFillMs   = 160;
static const int kTrimToMs    = 60;

@interface AudioPlayer () {
    volatile BOOL _running;
    int _fd;
    AudioRing _ring;
    BOOL _ringReady;
    AudioQueueRef _queue;
    UInt32 _rate;
    size_t _frameBytes;
    size_t _bufBytes;
    size_t _prebufBytes;
    BOOL _playing;
    volatile int _underruns;
    volatile int _trims;
    volatile int _interrupts;
    volatile int _restarts;
    volatile int _worstRecvGapMs;
    id _obs;
    volatile BOOL _muted;
    NSString *_sessInfo;
    NSArray *_cmdTargets;
}
@end

@implementation AudioPlayer

- (instancetype)init {
    if ((self = [super init])) {
        _fd = -1;
    }
    return self;
}

- (void)startWithHost:(NSString *)host port:(int)port failBlock:(void (^)(void))failBlock {
    if (_running) return;
    _running = YES;
    AVAudioSession *session = [AVAudioSession sharedInstance];
    NSError *e1 = nil, *e2 = nil;
    [session setCategory:AVAudioSessionCategoryPlayback error:&e1];
    [session setActive:YES error:&e2];
    _sessInfo = [NSString stringWithFormat:@"%@ e%ld/%ld", [session.category isEqualToString:AVAudioSessionCategoryPlayback] ? @"Playback" : session.category,
                 (long)e1.code, (long)e2.code];
    __weak AudioPlayer *weakSelf = self;
    _obs = [[NSNotificationCenter defaultCenter] addObserverForName:AVAudioSessionInterruptionNotification
                                                             object:nil queue:nil usingBlock:^(NSNotification *n) {
        AudioPlayer *me = weakSelf;
        if (!me || !me->_running) return;
        NSUInteger type = [n.userInfo[AVAudioSessionInterruptionTypeKey] unsignedIntegerValue];
        if (type == AVAudioSessionInterruptionTypeBegan) {
            __sync_fetch_and_add(&me->_interrupts, 1);
        } else {
            [[AVAudioSession sharedInstance] setActive:YES error:nil];
            if (me->_queue) AudioQueueStart(me->_queue, NULL);
        }
    }];

    [self registerNowPlaying];

    NSString *h = [host copy];
    id fail = failBlock ? (id)[failBlock copy] : (id)[NSNull null];
    [NSThread detachNewThreadSelector:@selector(runWithInfo:) toTarget:self
                           withObject:@{ @"host": h, @"port": @(port), @"fail": fail }];
}

- (NSString *)takeStatsString {
    int und = __sync_lock_test_and_set(&_underruns, 0);
    int trim = __sync_lock_test_and_set(&_trims, 0);
    int bufMs = 0;
    if (_ringReady && _frameBytes > 0 && _rate > 0) {
        bufMs = (int)(AudioRingCount(&_ring) / _frameBytes * 1000 / _rate);
    }
    return [NSString stringWithFormat:@"aud und %d trim %d buf %dms int %d rst %d gap %dms\nsess %@ other %d", und, trim, bufMs,
            _interrupts, _restarts, _worstRecvGapMs, _sessInfo, (int)[AVAudioSession sharedInstance].otherAudioPlaying];
}

- (void)updateNowPlaying {
    [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo = @{
        MPMediaItemPropertyTitle: @"PC audio",
        MPMediaItemPropertyArtist: @"DeviceExtend",
        MPNowPlayingInfoPropertyPlaybackRate: @(_muted ? 0.0 : 1.0),
        MPNowPlayingInfoPropertyElapsedPlaybackTime: @0 };
}

- (void)setMuted:(BOOL)m { _muted = m; [self updateNowPlaying]; }
- (void)toggleMuted { [self setMuted:!_muted]; }

- (void)registerNowPlaying {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!self->_running) return;
        [[UIApplication sharedApplication] beginReceivingRemoteControlEvents];
        MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
        __weak AudioPlayer *w = self;
        cc.playCommand.enabled = YES;
        cc.pauseCommand.enabled = YES;
        cc.togglePlayPauseCommand.enabled = YES;
        id play = [cc.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *e) {
            [w setMuted:NO]; return MPRemoteCommandHandlerStatusSuccess; }];
        id pause = [cc.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *e) {
            [w setMuted:YES]; return MPRemoteCommandHandlerStatusSuccess; }];
        id toggle = [cc.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *e) {
            [w toggleMuted]; return MPRemoteCommandHandlerStatusSuccess; }];
        self->_cmdTargets = @[ play, pause, toggle ];
        self->_muted = NO;
        [self updateNowPlaying];
    });
}

- (void)unregisterNowPlaying {
    dispatch_async(dispatch_get_main_queue(), ^{
        MPRemoteCommandCenter *cc = [MPRemoteCommandCenter sharedCommandCenter];
        NSArray *t = self->_cmdTargets;
        if (t.count == 3) {
            [cc.playCommand removeTarget:t[0]];
            [cc.pauseCommand removeTarget:t[1]];
            [cc.togglePlayPauseCommand removeTarget:t[2]];
        }
        self->_cmdTargets = nil;
        [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo = nil;
        [[UIApplication sharedApplication] endReceivingRemoteControlEvents];
    });
}

- (void)stop {
    _running = NO;
    [self unregisterNowPlaying];
    int fd = _fd;
    if (fd >= 0) shutdown(fd, SHUT_RDWR);
}

static void OutputCallback(void *ctx, AudioQueueRef q, AudioQueueBufferRef buf) {
    AudioPlayer *p = (__bridge AudioPlayer *)ctx;
    [p fillBuffer:buf];
}

- (void)fillBuffer:(AudioQueueBufferRef)buf {
    uint8_t *dst = (uint8_t *)buf->mAudioData;
    size_t need = _bufBytes, got = 0;
    if (!_playing && AudioRingCount(&_ring) >= _prebufBytes) _playing = YES;
    if (_playing) {
        got = AudioRingRead(&_ring, dst, need);
        if (_muted) { memset(dst, 0, need); got = need; }
        if (got < need) { _playing = NO; __sync_fetch_and_add(&_underruns, 1); }
    }
    if (got < need) memset(dst + got, 0, need - got);
    buf->mAudioDataByteSize = (UInt32)need;
    if (_queue) AudioQueueEnqueueBuffer(_queue, buf, 0, NULL);
}

- (BOOL)createQueueWithRate:(UInt32)rate channels:(UInt32)channels {
    AudioStreamBasicDescription fmt;
    memset(&fmt, 0, sizeof(fmt));
    fmt.mSampleRate = rate;
    fmt.mFormatID = kAudioFormatLinearPCM;
    fmt.mFormatFlags = kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked;
    fmt.mChannelsPerFrame = channels;
    fmt.mBitsPerChannel = 16;
    fmt.mFramesPerPacket = 1;
    fmt.mBytesPerFrame = channels * 2;
    fmt.mBytesPerPacket = fmt.mBytesPerFrame;

    _rate = rate;
    _frameBytes = fmt.mBytesPerFrame;
    _bufBytes = (size_t)rate * kBufferMs / 1000 * _frameBytes;
    _prebufBytes = (size_t)rate * kPrebufferMs / 1000 * _frameBytes;
    AudioRingInit(&_ring, (size_t)rate * 2 * _frameBytes);
    _ringReady = YES;
    _playing = NO;

    if (AudioQueueNewOutput(&fmt, OutputCallback, (__bridge void *)self, NULL, NULL, 0, &_queue) != noErr) {
        _queue = NULL;
        return NO;
    }
    for (int i = 0; i < kBufferCount; i++) {
        AudioQueueBufferRef b = NULL;
        if (AudioQueueAllocateBuffer(_queue, (UInt32)_bufBytes, &b) != noErr || b == NULL) return NO;
        [self fillBuffer:b];
    }
    return AudioQueueStart(_queue, NULL) == noErr;
}

- (void)teardown {
    if (_obs) { [[NSNotificationCenter defaultCenter] removeObserver:_obs]; _obs = nil; }
    if (_queue) {
        AudioQueueStop(_queue, true);
        AudioQueueDispose(_queue, true);
        _queue = NULL;
    }
    if (_ringReady) {
        AudioRingFree(&_ring);
        _ringReady = NO;
    }
}

- (void)runWithInfo:(NSDictionary *)info {
    @autoreleasepool {
        id failObj = info[@"fail"];
        void (^fail)(void) = [failObj isKindOfClass:[NSNull class]] ? nil : failObj;

        int fd = NetConnect(info[@"host"], [info[@"port"] intValue], 3000);
        if (fd < 0) {
            _running = NO;
            if (fail) fail();
            return;
        }
        _fd = fd;
        if (!_running) {
            NetClose(fd); _fd = -1;
            return;
        }

        uint8_t hdr[8];
        BOOL ok = NetReadFully(fd, hdr, sizeof(hdr));
        UInt32 rate = 0; UInt16 channels = 0, bits = 0;
        if (ok) {
            memcpy(&rate, hdr, 4); memcpy(&channels, hdr + 4, 2); memcpy(&bits, hdr + 6, 2);
            ok = (bits == 16 && (channels == 1 || channels == 2) && rate >= 8000 && rate <= 96000);
        }
        if (!ok || ![self createQueueWithRate:rate channels:channels]) {
            [self teardown];
            NetClose(fd); _fd = -1;
            _running = NO;
            if (fail) fail();
            return;
        }

        NetSetRecvTimeout(fd, 1000);
        size_t maxFill = (size_t)rate * kMaxFillMs / 1000 * _frameBytes;
        size_t trimTo = (size_t)rate * kTrimToMs / 1000 * _frameBytes;
        uint8_t buf[8192 + 8];
        size_t carry = 0;
        CFAbsoluteTime lastRx = CFAbsoluteTimeGetCurrent();
        while (_running) {
            ssize_t n = recv(fd, buf + carry, 8192, 0);
            CFAbsoluteTime now = CFAbsoluteTimeGetCurrent();
            if (n > 0) {
                int g = (int)((now - lastRx) * 1000);
                if (g > _worstRecvGapMs) _worstRecvGapMs = g;
                lastRx = now;
            }
            if (_queue) {
                UInt32 isRun = 1, sz = sizeof(isRun);
                AudioQueueGetProperty(_queue, kAudioQueueProperty_IsRunning, &isRun, &sz);
                if (!isRun) {
                    [[AVAudioSession sharedInstance] setActive:YES error:nil];
                    AudioQueueStart(_queue, NULL);
                    __sync_fetch_and_add(&_restarts, 1);
                }
            }
            if (n > 0) {
                size_t total = carry + (size_t)n;
                size_t usable = total / _frameBytes * _frameBytes;
                if (usable > 0) {
                    AudioRingWrite(&_ring, buf, usable);
                    if (AudioRingTrim(&_ring, maxFill, trimTo) > 0) __sync_fetch_and_add(&_trims, 1);
                }
                carry = total - usable;
                if (carry > 0) memmove(buf, buf + usable, carry);
            } else if (n == 0) {
                break;
            } else if (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR) {
                continue;
            } else {
                break;
            }
        }
        [self teardown];
        NetClose(fd);
        _fd = -1;
        _running = NO;
    }
}

@end
