#import "LineClient.h"
#import "Net.h"
#include <sys/socket.h>

@interface LineClient () {
    NSCondition *_cond;
    NSMutableArray<NSString *> *_events;
    volatile BOOL _running;
    volatile BOOL _ready;
    int _fd;
    NSString *_host;
    int _port;
    void (^_fail)(void);
}
@end

@implementation LineClient

- (instancetype)init {
    if ((self = [super init])) {
        _cond = [[NSCondition alloc] init];
        _events = [NSMutableArray array];
        _running = YES;
        _ready = NO;
        _fd = -1;
    }
    return self;
}

- (void)startWithHost:(NSString *)host port:(int)port failBlock:(void (^)(void))failBlock {
    _host = [host copy];
    _port = port;
    _fail = [failBlock copy];
    [NSThread detachNewThreadSelector:@selector(threadMain) toTarget:self withObject:nil];
}

- (void)threadMain {
    @autoreleasepool {
        int fd = NetConnect(_host, _port, 3000);
        if (fd < 0) {
            if (_running && _fail) _fail();
            return;
        }
        @synchronized (self) { _fd = fd; }
        if (!_running) {
            @synchronized (self) { _fd = -1; }
            NetClose(fd);
            return;
        }
        _ready = YES;

        while (_running) {
            @autoreleasepool {
                NSString *batch;
                [_cond lock];
                while (_events.count == 0 && _running) [_cond wait];
                if (!_running) {
                    [_cond unlock];
                    break;
                }
                batch = [_events componentsJoinedByString:@""];
                [_events removeAllObjects];
                [_cond unlock];

                NSData *d = [batch dataUsingEncoding:NSASCIIStringEncoding allowLossyConversion:YES];
                if (!NetWriteFully(fd, (const uint8_t *)d.bytes, d.length)) {
                    if (_running && _fail) _fail();
                    break;
                }
            }
        }
        _ready = NO;
        @synchronized (self) { _fd = -1; }
        NetClose(fd);
    }
}

- (void)postLine:(NSString *)line coalescePrefix:(NSString *)prefix {
    if (!_ready) return;
    [_cond lock];
    if (prefix != nil && _events.count > 0 && [_events.lastObject hasPrefix:prefix]) {
        [_events removeLastObject];
    }
    [_events addObject:line];
    [_cond signal];
    [_cond unlock];
}

- (void)close {
    _running = NO;
    [_cond lock];
    [_cond broadcast];
    [_cond unlock];
    @synchronized (self) {
        if (_fd >= 0) shutdown(_fd, SHUT_RDWR);
    }
}

@end
