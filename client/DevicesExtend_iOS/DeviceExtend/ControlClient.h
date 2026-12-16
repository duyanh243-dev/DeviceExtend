#import <Foundation/Foundation.h>

typedef NS_ENUM(int, ControlStatus) {
    ControlStatusOK,
    ControlStatusUnreachable,
    ControlStatusNeedPin,
    ControlStatusWrongPin,
    ControlStatusLocked,
    ControlStatusDenied,
    ControlStatusTimeout,
    ControlStatusNoUI,
    ControlStatusFailed,
    ControlStatusCancelled,
    ControlStatusLegacy
};

typedef int (*ControlCancelFn)(void *ctx);
typedef void (*ControlWaitFn)(void *ctx);
typedef void (*ControlHmacFn)(const char *pin, const char *message, char hexOut[65]);

ControlStatus ControlHandshake(int fd, const char *deviceId, const char *deviceName, const char *pin,
                               ControlHmacFn hmac, ControlCancelFn cancelled, ControlWaitFn onWait, void *ctx);

ControlStatus ControlConnect(NSString *host, int width, int height, NSString *pin,
                             BOOL (^cancelled)(void), void (^onWait)(void), int *outFD);

BOOL ControlRequest(int fd, int width, int height, int timeoutMs);
