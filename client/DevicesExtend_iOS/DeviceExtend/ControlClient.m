#import "ControlClient.h"
#import "Net.h"
#import "Config.h"
#import <CommonCrypto/CommonHMAC.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>

static const int kPollMs = 500;
static const int kChallengeMs = 5000;
static const int kReplyMs = 10000;
static const int kApproveMs = 330000;

static BOOL WriteAll(int fd, const char *s) {
    size_t left = strlen(s);
    while (left > 0) {
        ssize_t n = send(fd, s, left, 0);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return NO;
        s += n;
        left -= (size_t)n;
    }
    return YES;
}

static void SetRecvTimeoutMs(int fd, int ms) {
    struct timeval tv = { ms / 1000, (ms % 1000) * 1000 };
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
}

static int ReadLine(int fd, char *out, size_t cap, int totalMs, ControlCancelFn cancelled, void *ctx) {
    SetRecvTimeoutMs(fd, kPollMs);
    size_t len = 0;
    int waited = 0;
    for (;;) {
        char c;
        ssize_t r = recv(fd, &c, 1, 0);
        if (r == 1) {
            if (c == '\n') { out[len] = 0; return 1; }
            if (c != '\r' && len + 1 < cap) out[len++] = c;
            continue;
        }
        if (r == 0) return -1;
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            waited += kPollMs;
            if (cancelled && cancelled(ctx)) return -2;
            if (waited >= totalMs) return 0;
            continue;
        }
        return -1;
    }
}

static ControlStatus DenyStatus(const char *reason) {
    if (strcmp(reason, "PIN") == 0) return ControlStatusWrongPin;
    if (strcmp(reason, "LOCKED") == 0) return ControlStatusLocked;
    if (strcmp(reason, "USER") == 0) return ControlStatusDenied;
    if (strcmp(reason, "TIMEOUT") == 0) return ControlStatusTimeout;
    if (strcmp(reason, "NO_UI") == 0) return ControlStatusNoUI;
    return ControlStatusFailed;
}

static ControlStatus ReadStatus(int r) {
    if (r == -2) return ControlStatusCancelled;
    return ControlStatusFailed;
}

ControlStatus ControlHandshake(int fd, const char *deviceId, const char *deviceName, const char *pin,
                               ControlHmacFn hmac, ControlCancelFn cancelled, ControlWaitFn onWait, void *ctx) {
    char line[256];
    snprintf(line, sizeof(line), "HELLO,%s,%s\n", deviceId, deviceName);
    if (!WriteAll(fd, line)) return ControlStatusFailed;

    int r = ReadLine(fd, line, sizeof(line), kChallengeMs, cancelled, ctx);
    if (r == -1) return ControlStatusLegacy;
    if (r != 1) return ReadStatus(r);
    if (strncmp(line, "DENY,", 5) == 0) return DenyStatus(line + 5);
    if (strncmp(line, "CHALLENGE,", 10) != 0) return ControlStatusFailed;

    char *nonce = line + 10;
    char *comma = strchr(nonce, ',');
    if (!comma) return ControlStatusFailed;
    *comma = 0;
    const BOOL pinRequired = comma[1] == '1';

    char reply[160];
    if (pinRequired) {
        if (!pin || !*pin) return ControlStatusNeedPin;
        char message[160], mac[65];
        snprintf(message, sizeof(message), "%s:%s", nonce, deviceId);
        hmac(pin, message, mac);
        snprintf(reply, sizeof(reply), "AUTH,%s\n", mac);
    } else {
        snprintf(reply, sizeof(reply), "AUTH,\n");
    }
    if (!WriteAll(fd, reply)) return ControlStatusFailed;

    int timeout = kReplyMs;
    BOOL waiting = NO;
    for (;;) {
        r = ReadLine(fd, line, sizeof(line), timeout, cancelled, ctx);
        if (r != 1) return ReadStatus(r);
        if (strcmp(line, "ALLOW") == 0) return ControlStatusOK;
        if (strcmp(line, "WAIT") == 0) {
            if (!waiting) {
                waiting = YES;
                timeout = kApproveMs;
                if (onWait) onWait(ctx);
            }
            continue;
        }
        if (strncmp(line, "DENY,", 5) == 0) return DenyStatus(line + 5);
        return ControlStatusFailed;
    }
}

#pragma mark - Wrapper

@interface ControlCallbacks : NSObject
@property (nonatomic, copy) BOOL (^cancelled)(void);
@property (nonatomic, copy) void (^wait)(void);
@end
@implementation ControlCallbacks
@end

static int CallbackCancelled(void *ctx) {
    ControlCallbacks *cb = (__bridge ControlCallbacks *)ctx;
    return cb.cancelled && cb.cancelled();
}

static void CallbackWait(void *ctx) {
    ControlCallbacks *cb = (__bridge ControlCallbacks *)ctx;
    if (cb.wait) cb.wait();
}

static void HmacHex(const char *pin, const char *message, char out[65]) {
    unsigned char mac[CC_SHA256_DIGEST_LENGTH];
    CCHmac(kCCHmacAlgSHA256, pin, strlen(pin), message, strlen(message), mac);
    for (int i = 0; i < CC_SHA256_DIGEST_LENGTH; i++) snprintf(out + i * 2, 3, "%02x", mac[i]);
}

static NSString *DeviceID(void) {
    NSUserDefaults *d = [NSUserDefaults standardUserDefaults];
    NSString *id_ = [d stringForKey:kDeviceIdKey];
    if (id_.length < 16) {
        id_ = [[[NSUUID UUID] UUIDString] stringByReplacingOccurrencesOfString:@"-" withString:@""];
        [d setObject:id_ forKey:kDeviceIdKey];
        [d synchronize];
    }
    return id_;
}

static NSString *DeviceName(void) {
    NSString *raw = [UIDevice currentDevice].name;
    NSMutableString *name = [NSMutableString string];
    for (NSUInteger i = 0; i < raw.length; i++) {
        unichar c = [raw characterAtIndex:i];
        if (c >= 0x20 && c != 0x7f && c != ',') [name appendFormat:@"%C", c];
    }
    NSString *trimmed = [name stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceCharacterSet]];
    if (trimmed.length > 40) trimmed = [trimmed substringToIndex:40];
    return trimmed.length ? trimmed : @"iOS device";
}

ControlStatus ControlConnect(NSString *host, int width, int height, NSString *pin,
                             BOOL (^cancelled)(void), void (^onWait)(void), int *outFD) {
    *outFD = -1;
    int fd = NetConnect(host, CONTROL_PORT, 2000);
    if (fd < 0) return ControlStatusUnreachable;

    ControlCallbacks *cb = [[ControlCallbacks alloc] init];
    cb.cancelled = cancelled;
    cb.wait = onWait;
    ControlStatus st = ControlHandshake(fd, [DeviceID() UTF8String], [DeviceName() UTF8String], pin.UTF8String,
                                        HmacHex, CallbackCancelled, CallbackWait, (__bridge void *)cb);
    if (st == ControlStatusLegacy) {
        NetClose(fd);
        fd = NetConnect(host, CONTROL_PORT, 2000);
        if (fd < 0) return ControlStatusFailed;
        st = ControlStatusOK;
    }
    if (st != ControlStatusOK) {
        NetClose(fd);
        return st;
    }
    if (!ControlRequest(fd, width, height, 15000)) {
        NetClose(fd);
        return ControlStatusFailed;
    }
    *outFD = fd;
    return ControlStatusOK;
}

BOOL ControlRequest(int fd, int width, int height, int timeoutMs) {
    char line[64];
    int n = snprintf(line, sizeof(line), "RES,%d,%d\n", width, height);
    if (!NetWriteFully(fd, (const uint8_t *)line, (size_t)n)) return NO;
    NetSetRecvTimeout(fd, timeoutMs);
    char reply[64];
    size_t len = 0;
    BOOL got = NO;
    while (len < sizeof(reply) - 1) {
        ssize_t r = recv(fd, reply + len, 1, 0);
        if (r <= 0) break;
        if (reply[len] == '\n') { got = YES; break; }
        len++;
    }
    reply[len] = 0;
    NetSetRecvTimeout(fd, 0);
    return got && strncmp(reply, "OK", 2) == 0;
}
