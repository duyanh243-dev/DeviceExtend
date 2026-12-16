#import "Discovery.h"
#import "Config.h"
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <string.h>
#include <unistd.h>

static const double kProbeInterval = 2.0;
static const double kExpire = 6.5;

@interface Discovery () {
    volatile BOOL _running;
    int _gen;
}
@end

@implementation Discovery

- (void)start {
    if (_running) return;
    _running = YES;
    int gen = ++_gen;
    [NSThread detachNewThreadSelector:@selector(loopWithGen:) toTarget:self withObject:@(gen)];
}

- (void)stop {
    _running = NO;
}

static NSString *const kReplyPrefix = @"DEVICEEXTEND,";

static void SendProbes(int fd) {
    const char *msg = "DEVICEEXTEND?";
    struct sockaddr_in to;
    memset(&to, 0, sizeof(to));
    to.sin_len = sizeof(to);
    to.sin_family = AF_INET;
    to.sin_port = htons(DISCOVERY_PORT);
    to.sin_addr.s_addr = INADDR_BROADCAST;
    sendto(fd, msg, strlen(msg), 0, (struct sockaddr *)&to, sizeof(to));

    struct ifaddrs *list = NULL;
    if (getifaddrs(&list) == 0) {
        for (struct ifaddrs *a = list; a != NULL; a = a->ifa_next) {
            if (a->ifa_addr == NULL || a->ifa_addr->sa_family != AF_INET) continue;
            if (!(a->ifa_flags & IFF_UP) || !(a->ifa_flags & IFF_BROADCAST) || (a->ifa_flags & IFF_LOOPBACK)) continue;
            if (a->ifa_dstaddr == NULL) continue;
            struct sockaddr_in b;
            memcpy(&b, a->ifa_dstaddr, sizeof(b));
            b.sin_port = htons(DISCOVERY_PORT);
            sendto(fd, msg, strlen(msg), 0, (struct sockaddr *)&b, sizeof(b));
        }
        freeifaddrs(list);
    }
}

- (void)loopWithGen:(NSNumber *)genObj {
    @autoreleasepool {
        const int gen = genObj.intValue;
        int fd = socket(AF_INET, SOCK_DGRAM, 0);
        if (fd < 0) { _running = NO; return; }
        int yes = 1;
        setsockopt(fd, SOL_SOCKET, SO_BROADCAST, &yes, sizeof(yes));
        struct sockaddr_in me;
        memset(&me, 0, sizeof(me));
        me.sin_len = sizeof(me);
        me.sin_family = AF_INET;
        me.sin_addr.s_addr = htonl(INADDR_ANY);
        me.sin_port = 0;
        bind(fd, (struct sockaddr *)&me, sizeof(me));
        struct timeval tv = { 0, 300000 };
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));

        NSMutableDictionary<NSString *, NSDictionary *> *found = [NSMutableDictionary dictionary];
        CFAbsoluteTime lastProbe = 0;
        while (_running && gen == _gen) {
            CFAbsoluteTime now = CFAbsoluteTimeGetCurrent();
            if (now - lastProbe >= kProbeInterval) {
                SendProbes(fd);
                lastProbe = now;
            }
            BOOL changed = NO;
            char buf[512];
            struct sockaddr_in from;
            socklen_t fl = sizeof(from);
            ssize_t n = recvfrom(fd, buf, sizeof(buf) - 1, 0, (struct sockaddr *)&from, &fl);
            if (n > 0) {
                NSString *s = [[NSString alloc] initWithBytes:buf length:(NSUInteger)n encoding:NSUTF8StringEncoding];
                if ([s hasPrefix:kReplyPrefix]) {
                    NSString *name = @"";
                    NSRange r = [s rangeOfString:@"," options:0 range:NSMakeRange(kReplyPrefix.length, s.length - kReplyPrefix.length)];
                    if (r.location != NSNotFound) name = [s substringFromIndex:r.location + 1];
                    char ipbuf[INET_ADDRSTRLEN];
                    inet_ntop(AF_INET, &from.sin_addr, ipbuf, sizeof(ipbuf));
                    NSString *ip = [NSString stringWithUTF8String:ipbuf];
                    NSDictionary *old = found[ip];
                    found[ip] = @{ @"name": name, @"ip": ip, @"t": @(CFAbsoluteTimeGetCurrent()) };
                    if (old == nil || ![old[@"name"] isEqualToString:name]) changed = YES;
                }
            }
            now = CFAbsoluteTimeGetCurrent();
            for (NSString *ip in [found allKeys]) {
                if (now - [found[ip][@"t"] doubleValue] > kExpire) { [found removeObjectForKey:ip]; changed = YES; }
            }
            if (changed) {
                NSArray *list = [[found allValues] sortedArrayUsingComparator:^NSComparisonResult(NSDictionary *a, NSDictionary *b) {
                    NSComparisonResult c = [a[@"name"] compare:b[@"name"] options:NSCaseInsensitiveSearch];
                    return c != NSOrderedSame ? c : [a[@"ip"] compare:b[@"ip"]];
                }];
                NSMutableArray *clean = [NSMutableArray array];
                for (NSDictionary *e in list) [clean addObject:@{ @"name": e[@"name"], @"ip": e[@"ip"] }];
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (gen == self->_gen && self->_running && self.onChange) self.onChange(clean);
                });
            }
        }
        close(fd);
    }
}

@end
