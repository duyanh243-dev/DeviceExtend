#import <Foundation/Foundation.h>

@interface Discovery : NSObject

@property (nonatomic, copy) void (^onChange)(NSArray<NSDictionary *> *entries);

- (void)start;
- (void)stop;

@end
