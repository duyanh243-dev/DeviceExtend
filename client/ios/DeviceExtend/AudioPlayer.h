#import <Foundation/Foundation.h>

@interface AudioPlayer : NSObject

- (void)startWithHost:(NSString *)host port:(int)port failBlock:(void (^)(void))failBlock;

- (NSString *)takeStatsString;

- (void)stop;

@end
