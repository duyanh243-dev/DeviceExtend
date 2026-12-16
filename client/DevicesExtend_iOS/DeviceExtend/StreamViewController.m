#import "StreamViewController.h"
#import "InputClient.h"
#import "Net.h"
#import "Toaster.h"
#import "Config.h"
#import "AudioPlayer.h"
#import "H264Player.h"
#import "ControlClient.h"
#import <ImageIO/ImageIO.h>
#import <QuartzCore/QuartzCore.h>
#include <sys/socket.h>
#include <errno.h>
#include <notify.h>

#define MAX_FRAME_SIZE   (8 * 1024 * 1024)
#define READ_TIMEOUT_MS  15000
#define MAX_SKIPPED      5

@interface StreamViewController () {
    NSString *_host;
    int _fd;
    volatile BOOL _running;

    CALayer *_displayLayer;
    UIButton *_backButton;
    BOOL _backMoved;
    CGPoint _backFrac;
    CGPoint _backPanStart;
    InputClient *_input;

    CGImageRef _pending;
    BOOL _dispatchScheduled;

    volatile int _rxCount;
    volatile int _gapMaxMs;
    int _worstGapMs, _slowSeconds, _totalSeconds;
    volatile long _rxBytes;
    volatile int _showCount;
    UIView *_fpsBox;
    UILabel *_fpsLabel;
    NSTimer *_fpsTimer;
    BOOL _h264;
    H264Player *_player;
    UITouch *_activeTouch;
    NSTimer *_lpTimer;
    BOOL _leftDown, _longFired, _scrolling;
    CGPoint _startPt, _lastCenter;
    NSTimeInterval _twoStart;
    CGFloat _twoDist, _accX, _accY;
    AudioPlayer *_audio;
    BOOL _touchMode;
    NSMutableDictionary<NSValue *, NSNumber *> *_touchIds;
    int _lastX, _lastY;
    BOOL _autoRotate;
    BOOL _sentPortrait;
    dispatch_queue_t _ctlQueue;
    dispatch_semaphore_t _resSem;
    NSTimer *_batteryTimer;
    BOOL _screenBlanked, _inBackground, _videoPaused;
    int _blankToken;
    CGSize _frameSize;
}
@end

@implementation StreamViewController

- (instancetype)initWithHost:(NSString *)host socketFD:(int)fd h264:(BOOL)h264 {
    if ((self = [super initWithNibName:nil bundle:nil])) {
        _host = [host copy];
        _fd = fd;
        _controlFD = -1;
        NSUserDefaults *ud = [NSUserDefaults standardUserDefaults];
        _autoRotate = [ud boolForKey:kAutoRotateKey] && [ud boolForKey:kAutoResKey];
        _sentPortrait = _autoRotate && UIInterfaceOrientationIsPortrait([UIApplication sharedApplication].statusBarOrientation);
        _ctlQueue = dispatch_queue_create("deviceextend.ctl", DISPATCH_QUEUE_SERIAL);
        _h264 = h264;
        _running = YES;
        _touchMode = [[NSUserDefaults standardUserDefaults] boolForKey:kTouchModeKey];
        _touchIds = [NSMutableDictionary dictionary];
        _lastX = -1;
        _lastY = -1;
        _frameSize = CGSizeMake(REMOTE_W, REMOTE_H);
        self.modalTransitionStyle = UIModalTransitionStyleCrossDissolve;
    }
    return self;
}

- (void)dealloc {
    [self stopAll];
    @synchronized (self) {
        if (_pending) { CGImageRelease(_pending); _pending = NULL; }
    }
}

#pragma mark - Lifecycle

- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = [UIColor blackColor];
    self.view.multipleTouchEnabled = YES;

    if (_h264) {
        _player = [[H264Player alloc] init];
        __weak StreamViewController *weakSelf = self;
        _player.sizeChanged = ^(CGSize size) {
            dispatch_async(dispatch_get_main_queue(), ^{
                StreamViewController *s = weakSelf;
                if (s) s->_frameSize = size;
            });
        };
        [self.view.layer addSublayer:_player.layer];
    } else {
        _displayLayer = [CALayer layer];
        _displayLayer.backgroundColor = [UIColor blackColor].CGColor;
        _displayLayer.contentsGravity = kCAGravityResizeAspect;
        _displayLayer.opaque = YES;
        [self.view.layer addSublayer:_displayLayer];
    }

    _backButton = [UIButton buttonWithType:UIButtonTypeCustom];
    [_backButton setImage:[UIImage imageNamed:@"menu_ico"] forState:UIControlStateNormal];
    _backButton.imageView.contentMode = UIViewContentModeScaleAspectFit;
    _backButton.imageEdgeInsets = UIEdgeInsetsMake(7, 7, 7, 7);
    _backButton.alpha = 0.72;
    _backButton.frame = CGRectMake(10, 10, 44, 44);
    _backButton.accessibilityLabel = L(@"disconnect_title");
    [_backButton addTarget:self action:@selector(askDisconnect) forControlEvents:UIControlEventTouchUpInside];
    [_backButton addGestureRecognizer:[[UIPanGestureRecognizer alloc] initWithTarget:self action:@selector(backPanned:)]];
    [self.view addSubview:_backButton];

    if ([[NSUserDefaults standardUserDefaults] boolForKey:kDevModeKey]) {
        _fpsBox = [[UIView alloc] init];
        _fpsBox.backgroundColor = [UIColor colorWithWhite:0 alpha:0.55];
        _fpsBox.layer.cornerRadius = 8;
        _fpsBox.userInteractionEnabled = NO;
        [self.view addSubview:_fpsBox];

        _fpsLabel = [[UILabel alloc] init];
        _fpsLabel.textColor = [UIColor colorWithRed:0.4 green:1.0 blue:0.4 alpha:1];
        _fpsLabel.font = [UIFont boldSystemFontOfSize:12];
        _fpsLabel.textAlignment = NSTextAlignmentRight;
        _fpsLabel.numberOfLines = 0;
        _fpsLabel.text = @"...";
        [_fpsBox addSubview:_fpsLabel];
        _fpsTimer = [NSTimer scheduledTimerWithTimeInterval:1.0 target:self selector:@selector(updateFPS)
                                                   userInfo:nil repeats:YES];
    }

    [self startInput];
    [self startControlChannel];

    if ([[NSUserDefaults standardUserDefaults] boolForKey:kAudioKey]) {
        _audio = [[AudioPlayer alloc] init];
        [_audio startWithHost:_host port:AUDIO_PORT failBlock:^{
            dispatch_async(dispatch_get_main_queue(), ^{
                if (self->_running) [Toaster show:L(@"error_audio_connect_failed") duration:4];
            });
        }];
    }

    [NSThread detachNewThreadSelector:(_h264 ? @selector(readLoopH264) : @selector(readLoop)) toTarget:self withObject:nil];

    if (_h264) {
        NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
        [nc addObserver:self selector:@selector(appDidEnterBackground) name:UIApplicationDidEnterBackgroundNotification object:nil];
        [nc addObserver:self selector:@selector(appWillEnterForeground) name:UIApplicationWillEnterForegroundNotification object:nil];
        __weak StreamViewController *weakSelf = self;
        _blankToken = 0;
        notify_register_dispatch("com.apple.springboard.hasBlankedScreen", &_blankToken, dispatch_get_main_queue(), ^(int t) {
            StreamViewController *s = weakSelf;
            if (!s) return;
            uint64_t state = 0;
            notify_get_state(t, &state);
            s->_screenBlanked = (state != 0);
            [s updateVideoPause];
        });
    }
}

- (void)updateVideoPause {
    BOOL keep = [[NSUserDefaults standardUserDefaults] boolForKey:kKeepVideoOffKey];
    BOOL want = !keep && (_screenBlanked || _inBackground);
    if (want == _videoPaused || !_running) return;
    _videoPaused = want;
    int fd;
    @synchronized (self) { fd = _fd; }
    if (fd >= 0) {
        NetSetRecvTimeout(fd, want ? 0 : READ_TIMEOUT_MS);
        uint8_t cmd = want ? 'P' : 'R';
        NetWriteFully(fd, &cmd, 1);
    }
}

- (void)appDidEnterBackground { _inBackground = YES; [self updateVideoPause]; }
- (void)appWillEnterForeground { _inBackground = NO; _screenBlanked = NO; [self updateVideoPause]; }

- (void)startInput {
    _input = [[InputClient alloc] init];
    [_input startWithHost:_host port:(_touchMode ? TOUCH_PORT : MOUSE_PORT) failBlock:^{
        dispatch_async(dispatch_get_main_queue(), ^{
            if (self->_running) [Toaster show:L(@"error_input_connect_failed") duration:5];
        });
    }];
}

- (void)restartInput {
    [self resetGesture];
    [_input close];
    [_touchIds removeAllObjects];
    _lastX = -1;
    _lastY = -1;
    [self startInput];
}

- (void)syncOrientation {
    if (!_autoRotate || _controlFD < 0 || !_running) return;
    CGSize b = self.view.bounds.size;
    BOOL portrait = b.height > b.width;
    if (portrait == _sentPortrait) return;
    _sentPortrait = portrait;
    CGSize px = [UIScreen mainScreen].nativeBounds.size;
    const int hi = (int)MAX(px.width, px.height), lo = (int)MIN(px.width, px.height);
    const int w = portrait ? lo : hi, h = portrait ? hi : lo;
    const int cfd = _controlFD;
    dispatch_async(_ctlQueue, ^{
        while (dispatch_semaphore_wait(self->_resSem, DISPATCH_TIME_NOW) == 0) {}
        char line[48];
        const int n = snprintf(line, sizeof(line), "RES,%d,%d\n", w, h);
        const BOOL ok = NetWriteFully(cfd, (const uint8_t *)line, (size_t)n) &&
                        dispatch_semaphore_wait(self->_resSem, dispatch_time(DISPATCH_TIME_NOW, 15 * NSEC_PER_SEC)) == 0;
        dispatch_async(dispatch_get_main_queue(), ^{
            if (self->_running && ok) [self restartInput];
        });
    });
}

- (void)viewDidAppear:(BOOL)animated {
    [super viewDidAppear:animated];
    [self syncOrientation];
}

- (void)viewWillTransitionToSize:(CGSize)size withTransitionCoordinator:(id<UIViewControllerTransitionCoordinator>)coordinator {
    [super viewWillTransitionToSize:size withTransitionCoordinator:coordinator];
    [coordinator animateAlongsideTransition:nil completion:^(id<UIViewControllerTransitionCoordinatorContext> ctx) {
        [self syncOrientation];
    }];
}

- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    [UIApplication sharedApplication].idleTimerDisabled = YES;
}

- (void)layoutFpsLabel {
    if (_fpsBox == nil || _fpsLabel == nil) return;
    CGSize maxSz = CGSizeMake(MIN(400, self.view.bounds.size.width - 80), 160);
    CGSize fit = [_fpsLabel sizeThatFits:maxSz];
    CGFloat fw = ceil(fit.width) + 20;
    CGFloat fh = ceil(fit.height) + 12;
    _fpsBox.frame = CGRectMake(self.view.bounds.size.width - fw - 12, 12, fw, fh);
    _fpsLabel.frame = CGRectMake(10, 6, ceil(fit.width), ceil(fit.height));
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _displayLayer.frame = self.view.bounds;
    _player.layer.frame = self.view.bounds;
    [self layoutFpsLabel];
    [CATransaction commit];
    if (_backMoved) _backButton.center = [self clampedBackCenter:CGPointMake(_backFrac.x * self.view.bounds.size.width,
                                                                            _backFrac.y * self.view.bounds.size.height)];
    else _backButton.frame = CGRectMake(10, 10, 44, 44);
}

- (CGPoint)clampedBackCenter:(CGPoint)c {
    CGSize b = self.view.bounds.size;
    const CGFloat h = _backButton.bounds.size.width / 2;
    return CGPointMake(MIN(MAX(c.x, h), MAX(h, b.width - h)), MIN(MAX(c.y, h), MAX(h, b.height - h)));
}

- (void)backPanned:(UIPanGestureRecognizer *)g {
    if (g.state == UIGestureRecognizerStateBegan) {
        _backPanStart = _backButton.center;
        _backButton.alpha = 1.0;
    }
    CGPoint t = [g translationInView:self.view];
    CGPoint c = [self clampedBackCenter:CGPointMake(_backPanStart.x + t.x, _backPanStart.y + t.y)];
    _backButton.center = c;
    if (g.state == UIGestureRecognizerStateEnded || g.state == UIGestureRecognizerStateCancelled) {
        _backMoved = YES;
        CGSize b = self.view.bounds.size;
        _backFrac = CGPointMake(c.x / b.width, c.y / b.height);
        _backButton.alpha = 0.78;
    }
}

- (BOOL)prefersStatusBarHidden { return YES; }
- (BOOL)prefersHomeIndicatorAutoHidden { return YES; }
- (BOOL)shouldAutorotate { return YES; }
- (UIInterfaceOrientationMask)supportedInterfaceOrientations { return _autoRotate ? UIInterfaceOrientationMaskAll : UIInterfaceOrientationMaskLandscape; }
- (UIInterfaceOrientation)preferredInterfaceOrientationForPresentation { return UIInterfaceOrientationLandscapeRight; }

#pragma mark - Receiving and drawing video

- (void)readLoop {
    int fd;
    @synchronized (self) { fd = _fd; }
    size_t cap = 256 * 1024;
    uint8_t *buf = (uint8_t *)malloc(cap);
    uint8_t header[4];
    int skipped = 0;
    if (buf != NULL) {
        NetSetRecvTimeout(fd, READ_TIMEOUT_MS);
        while (_running) {
            if (!NetReadFully(fd, header, 4)) break;
            uint32_t len = (uint32_t)header[0] | ((uint32_t)header[1] << 8)
                         | ((uint32_t)header[2] << 16) | ((uint32_t)header[3] << 24);
            if (len == 0 || len > MAX_FRAME_SIZE) break;
            if (len > cap) {
                uint8_t *nb = (uint8_t *)realloc(buf, len);
                if (nb == NULL) break;
                buf = nb;
                cap = len;
            }
            if (!NetReadFully(fd, buf, len)) break;
            __sync_fetch_and_add(&_rxCount, 1);

            if (NetBytesAvailable(fd) > (int)len && skipped < MAX_SKIPPED) {
                skipped++;
                continue;
            }
            skipped = 0;

            @autoreleasepool {
                CGImageRef img = [self newDecodedImageFromBytes:buf length:len];
                if (img != NULL) {
                    [self publishFrame:img];
                    CGImageRelease(img);
                }
            }
        }
    }
    if (buf) free(buf);
    @synchronized (self) { _fd = -1; }
    NetClose(fd);
    if (_running) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self connectionLost]; });
    }
}

- (void)readLoopH264 {
    int fd;
    @synchronized (self) { fd = _fd; }
    size_t cap = 256 * 1024;
    uint8_t *buf = (uint8_t *)malloc(cap);
    uint8_t header[4];
    CFTimeInterval lastFrame = CACurrentMediaTime();
    if (buf != NULL) {
        NetSetRecvTimeout(fd, READ_TIMEOUT_MS);
        while (_running) {
            if (!NetReadFully(fd, header, 4)) break;
            uint32_t len = (uint32_t)header[0] | ((uint32_t)header[1] << 8)
                         | ((uint32_t)header[2] << 16) | ((uint32_t)header[3] << 24);
            if (len == 0 || len > MAX_FRAME_SIZE) break;
            if (len > cap) {
                uint8_t *nb = (uint8_t *)realloc(buf, len);
                if (nb == NULL) break;
                buf = nb;
                cap = len;
            }
            if (!NetReadFully(fd, buf, len)) break;
            __sync_fetch_and_add(&_rxCount, 1);
            __sync_fetch_and_add(&_rxBytes, (long)len + 4);
            CFTimeInterval now = CACurrentMediaTime();
            int gap = (int)((now - lastFrame) * 1000);
            lastFrame = now;
            if (gap > _gapMaxMs) _gapMaxMs = gap;
            @autoreleasepool {
                [_player submitAccessUnit:buf length:len];
            }
        }
    }
    if (buf) free(buf);
    @synchronized (self) { _fd = -1; }
    NetClose(fd);
    if (_running) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self connectionLost]; });
    }
}

- (CGImageRef)newDecodedImageFromBytes:(const uint8_t *)bytes length:(size_t)len {
    CFDataRef data = CFDataCreate(NULL, bytes, (CFIndex)len);
    if (data == NULL) return NULL;
    CGImageSourceRef src = CGImageSourceCreateWithData(data, NULL);
    CFRelease(data);
    if (src == NULL) return NULL;
    const void *keys[1] = { kCGImageSourceShouldCacheImmediately };
    const void *vals[1] = { kCFBooleanTrue };
    CFDictionaryRef opts = CFDictionaryCreate(NULL, keys, vals, 1,
                                              &kCFTypeDictionaryKeyCallBacks,
                                              &kCFTypeDictionaryValueCallBacks);
    CGImageRef img = CGImageSourceCreateImageAtIndex(src, 0, opts);
    if (opts) CFRelease(opts);
    CFRelease(src);
    return img;
}

- (void)publishFrame:(CGImageRef)img {
    BOOL schedule = NO;
    @synchronized (self) {
        if (_pending) CGImageRelease(_pending);
        _pending = CGImageRetain(img);
        if (!_dispatchScheduled) {
            _dispatchScheduled = YES;
            schedule = YES;
        }
    }
    if (!schedule) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        CGImageRef next = NULL;
        @synchronized (self) {
            next = self->_pending;
            self->_pending = NULL;
            self->_dispatchScheduled = NO;
        }
        if (next == NULL) return;
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        self->_frameSize = CGSizeMake((CGFloat)CGImageGetWidth(next), (CGFloat)CGImageGetHeight(next));
        self->_displayLayer.contents = (__bridge id)next;
        __sync_fetch_and_add(&self->_showCount, 1);
        [CATransaction commit];
        CGImageRelease(next);
    });
}

#pragma mark - Control channel

- (void)startControlChannel {
    if (_controlFD < 0) return;
    _resSem = dispatch_semaphore_create(0);
    [UIDevice currentDevice].batteryMonitoringEnabled = YES;
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
    [nc addObserver:self selector:@selector(sendBattery) name:UIDeviceBatteryLevelDidChangeNotification object:nil];
    [nc addObserver:self selector:@selector(sendBattery) name:UIDeviceBatteryStateDidChangeNotification object:nil];
    _batteryTimer = [NSTimer scheduledTimerWithTimeInterval:30 target:self selector:@selector(sendBattery)
                                                   userInfo:nil repeats:YES];
    [self sendBattery];
    [NSThread detachNewThreadSelector:@selector(controlLoop:) toTarget:self withObject:@(_controlFD)];
}

- (void)sendBattery {
    const int cfd = _controlFD;
    if (!_running || cfd < 0) return;
    UIDevice *dev = [UIDevice currentDevice];
    const int percent = dev.batteryLevel < 0 ? -1 : (int)lroundf(dev.batteryLevel * 100);
    NSString *line;
    if (dev.batteryState == UIDeviceBatteryStateUnknown) {
        line = [NSString stringWithFormat:@"BATTERY,%d,\n", percent];
    } else {
        const BOOL charging = dev.batteryState == UIDeviceBatteryStateCharging || dev.batteryState == UIDeviceBatteryStateFull;
        line = [NSString stringWithFormat:@"BATTERY,%d,%d\n", percent, charging ? 1 : 0];
    }
    dispatch_async(_ctlQueue, ^{
        const char *bytes = [line UTF8String];
        NetWriteFully(cfd, (const uint8_t *)bytes, strlen(bytes));
    });
}

- (void)controlLoop:(NSNumber *)fdNumber {
    const int fd = fdNumber.intValue;
    char line[128];
    size_t len = 0;
    BOOL kicked = NO;
    for (;;) {
        char c;
        const ssize_t r = recv(fd, &c, 1, 0);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) break;
        if (c == '\r') continue;
        if (c != '\n') {
            if (len < sizeof(line) - 1) line[len++] = c;
            continue;
        }
        line[len] = 0;
        len = 0;
        if (strncmp(line, "OK", 2) == 0) {
            dispatch_semaphore_signal(_resSem);
        } else if (strncmp(line, "DISCONNECT", 10) == 0) {
            kicked = YES;
            break;
        }
    }
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!self->_running) return;
        if (kicked) [self closeStreamWithMessage:L(@"error_kicked")];
        else [self connectionLost];
    });
}

#pragma mark - Exit / connection lost

- (void)stopAll {
    _running = NO;
    @synchronized (self) {
        if (_fd >= 0) shutdown(_fd, SHUT_RDWR);
    }
    [_input close];
    [_audio stop];
    int cfd = _controlFD;
    _controlFD = -1;
    if (cfd >= 0) { shutdown(cfd, SHUT_RDWR); NetClose(cfd); }
    [[NSNotificationCenter defaultCenter] removeObserver:self];
    [_batteryTimer invalidate];
    _batteryTimer = nil;
    [UIDevice currentDevice].batteryMonitoringEnabled = NO;
    if (_blankToken) { notify_cancel(_blankToken); _blankToken = 0; }
    if ([NSThread isMainThread]) [UIApplication sharedApplication].idleTimerDisabled = NO;
}

- (void)updateFPS {
    int rx = __sync_lock_test_and_set(&_rxCount, 0);
    int shown = __sync_lock_test_and_set(&_showCount, 0);
    if (_h264) {
        int gap = __sync_lock_test_and_set(&_gapMaxMs, 0);
        long bytes = __sync_lock_test_and_set(&_rxBytes, 0);
        int dropped = [_player takeDroppedCount];
        if (gap > _worstGapMs) _worstGapMs = gap;
        _totalSeconds++;
        if (rx < 50) _slowSeconds++;
        NSMutableString *t = [NSMutableString stringWithFormat:@"rx %d fps  %.1f Mbps\ngap %d ms  drop %d\nworst gap %d ms  slow %d/%ds",
                              rx, bytes * 8.0 / 1e6, gap, dropped, _worstGapMs, _slowSeconds, _totalSeconds];
        if (_audio) [t appendFormat:@"\n%@", [_audio takeStatsString]];
        _fpsLabel.text = t;
    } else {
        NSMutableString *t = [NSMutableString stringWithFormat:@"rx %d  show %d fps", rx, shown];
        if (_audio) [t appendFormat:@"\n%@", [_audio takeStatsString]];
        _fpsLabel.text = t;
    }
    [self layoutFpsLabel];
}

- (void)closeStreamWithMessage:(NSString *)message {
    [self resetGesture];
    [_fpsTimer invalidate];
    _fpsTimer = nil;
    UIViewController *presenter = self.presentingViewController;
    [self stopAll];
    [presenter dismissViewControllerAnimated:YES completion:^{
        if (message) [Toaster show:message duration:3.5];
    }];
}

- (void)connectionLost {
    if (!_running) return;
    [self closeStreamWithMessage:L(@"error_connection_lost")];
}

- (void)askDisconnect {
    if (self.presentedViewController != nil) return;
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:L(@"disconnect_title")
                                                                   message:nil
                                                            preferredStyle:UIAlertControllerStyleAlert];
    [alert addAction:[UIAlertAction actionWithTitle:L(@"dialog_yes") style:UIAlertActionStyleDefault
                                            handler:^(UIAlertAction *a) { [self closeStreamWithMessage:nil]; }]];
    [alert addAction:[UIAlertAction actionWithTitle:L(@"dialog_no") style:UIAlertActionStyleCancel handler:nil]];
    [self presentViewController:alert animated:YES completion:nil];
}

#pragma mark - Touch gestures

- (BOOL)remotePointForViewPoint:(CGPoint)p x:(int *)ox y:(int *)oy {
    CGSize s = self.view.bounds.size;
    CGFloat scale = MIN(s.width / _frameSize.width, s.height / _frameSize.height);
    if (scale <= 0) return NO;
    CGFloat imgW = _frameSize.width * scale, imgH = _frameSize.height * scale;
    CGFloat left = (s.width - imgW) / 2;
    CGFloat top = (s.height - imgH) / 2;
    int x = (int)lroundf((float)((p.x - left) / imgW * (REMOTE_W - 1)));
    int y = (int)lroundf((float)((p.y - top) / imgH * (REMOTE_H - 1)));
    *ox = MAX(0, MIN(REMOTE_W - 1, x));
    *oy = MAX(0, MIN(REMOTE_H - 1, y));
    return YES;
}

- (void)sendPosition:(CGPoint)p {
    int x, y;
    if (![self remotePointForViewPoint:p x:&x y:&y]) return;
    if (x == _lastX && y == _lastY) return;
    _lastX = x;
    _lastY = y;
    [_input moveToX:x y:y];
}

#pragma mark - Multi-touch ("Touch input" mode)

- (NSNumber *)allocTouchId {
    NSArray *used = _touchIds.allValues;
    for (int i = 0; i < 10; i++) {
        if (![used containsObject:@(i)]) return @(i);
    }
    return nil;
}

- (void)sendTouchFrame:(UIEvent *)event {
    NSMutableString *body = [NSMutableString string];
    NSMutableArray<NSValue *> *finished = [NSMutableArray array];
    NSInteger n = 0;
    for (UITouch *t in [event touchesForView:self.view]) {
        NSValue *key = [NSValue valueWithNonretainedObject:t];
        NSNumber *tid = _touchIds[key];
        int state = 1;
        if (t.phase == UITouchPhaseBegan) state = 0;
        else if (t.phase == UITouchPhaseEnded || t.phase == UITouchPhaseCancelled) state = 2;
        if (tid == nil) {
            if (state == 2) continue;
            tid = [self allocTouchId];
            if (tid == nil) continue;
            _touchIds[key] = tid;
            state = 0;
        }
        int x, y;
        if (![self remotePointForViewPoint:[t locationInView:self.view] x:&x y:&y]) continue;
        [body appendFormat:@",%d,%d,%d,%d", tid.intValue, state, x, y];
        n++;
        if (state == 2) [finished addObject:key];
    }
    [_touchIds removeObjectsForKeys:finished];
    if (n > 0) [_input touchFrame:[NSString stringWithFormat:@"T,%ld%@\n", (long)n, body]];
}

- (NSInteger)activeTouchCount:(UIEvent *)event {
    NSInteger n = 0;
    for (UITouch *t in [event touchesForView:self.view]) {
        if (t.phase != UITouchPhaseEnded && t.phase != UITouchPhaseCancelled) n++;
    }
    return n;
}

- (CGPoint)activeCenter:(UIEvent *)event {
    CGFloat sx = 0, sy = 0; NSInteger n = 0;
    for (UITouch *t in [event touchesForView:self.view]) {
        if (t.phase == UITouchPhaseEnded || t.phase == UITouchPhaseCancelled) continue;
        CGPoint p = [t locationInView:self.view];
        sx += p.x; sy += p.y; n++;
    }
    return n ? CGPointMake(sx / n, sy / n) : CGPointZero;
}

- (void)cancelLongPress {
    [_lpTimer invalidate];
    _lpTimer = nil;
}

- (void)longPressFired {
    _lpTimer = nil;
    if (_activeTouch == nil || _leftDown || _scrolling) return;
    _longFired = YES;
    [_input button:'R' down:YES];
    [_input button:'R' down:NO];
}

- (void)resetGesture {
    [self cancelLongPress];
    if (_leftDown) [_input button:'L' down:NO];
    _leftDown = NO; _longFired = NO; _scrolling = NO; _activeTouch = nil;
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (_touchMode) { [self sendTouchFrame:event]; return; }
    NSInteger n = [self activeTouchCount:event];
    if (n >= 2) {
        [self cancelLongPress];
        if (_leftDown) { [_input button:'L' down:NO]; _leftDown = NO; }
        if (!_scrolling) {
            _scrolling = YES;
            _twoStart = event.timestamp;
            _twoDist = 0;
            _accX = _accY = 0;
        }
        _lastCenter = [self activeCenter:event];
        return;
    }
    if (_activeTouch != nil || _scrolling) return;
    _activeTouch = touches.anyObject;
    _leftDown = NO; _longFired = NO;
    _startPt = [_activeTouch locationInView:self.view];
    [self sendPosition:_startPt];
    [self cancelLongPress];
    _lpTimer = [NSTimer scheduledTimerWithTimeInterval:0.5 target:self selector:@selector(longPressFired)
                                              userInfo:nil repeats:NO];
}

- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (_touchMode) { [self sendTouchFrame:event]; return; }
    if (_scrolling) {
        CGPoint c = [self activeCenter:event];
        CGFloat dx = c.x - _lastCenter.x, dy = c.y - _lastCenter.y;
        _lastCenter = c;
        _twoDist += fabs(dx) + fabs(dy);
        if (_twoDist < 12) return;
        _accY += dy * 4;
        _accX -= dx * 4;
        int wy = (int)_accY, wx = (int)_accX;
        if (wy != 0) { [_input wheel:wy];  _accY -= wy; }
        if (wx != 0) { [_input hwheel:wx]; _accX -= wx; }
        return;
    }
    if (_activeTouch == nil || ![touches containsObject:_activeTouch] || _longFired) return;
    CGPoint p = [_activeTouch locationInView:self.view];
    if (!_leftDown) {
        if (hypot(p.x - _startPt.x, p.y - _startPt.y) < 10) return;
        [self cancelLongPress];
        [_input button:'L' down:YES];
        _leftDown = YES;
    }
    [self sendPosition:p];
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (_touchMode) { [self sendTouchFrame:event]; return; }
    if (_scrolling) {
        if ([self activeTouchCount:event] == 0) {
            if (_twoDist < 12 && event.timestamp - _twoStart < 0.4) {
                [_input button:'R' down:YES];
                [_input button:'R' down:NO];
            }
            [self resetGesture];
        }
        return;
    }
    if (_activeTouch == nil || ![touches containsObject:_activeTouch]) return;
    [self cancelLongPress];
    if (!_longFired) {
        CGPoint p = [_activeTouch locationInView:self.view];
        if (!_leftDown) {
            [self sendPosition:_startPt];
            [_input button:'L' down:YES];
            _leftDown = YES;
        } else {
            [self sendPosition:p];
        }
        [_input button:'L' down:NO];
        _leftDown = NO;
    }
    _longFired = NO;
    _activeTouch = nil;
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (_touchMode) { [self sendTouchFrame:event]; return; }
    if (_scrolling && [self activeTouchCount:event] != 0) return;
    [self resetGesture];
}

@end
