#import <Foundation/Foundation.h>

@interface LineClient : NSObject

- (void)startWithHost:(NSString *)host port:(int)port failBlock:(void (^)(void))failBlock;

- (void)postLine:(NSString *)line coalescePrefix:(NSString *)prefix;

- (void)close;

@end
