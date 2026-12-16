#import <Foundation/Foundation.h>

int NetConnect(NSString *host, int port, int timeoutMs);

void NetSetRecvTimeout(int fd, int timeoutMs);

int NetBytesAvailable(int fd);

BOOL NetReadFully(int fd, uint8_t *buf, size_t len);

BOOL NetWriteFully(int fd, const uint8_t *buf, size_t len);

void NetClose(int fd);
