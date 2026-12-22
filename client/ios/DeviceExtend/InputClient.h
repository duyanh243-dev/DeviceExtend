#import "LineClient.h"

@interface InputClient : LineClient

- (void)moveToX:(int)x y:(int)y;
- (void)button:(char)button down:(BOOL)down;
- (void)touchFrame:(NSString *)line;
- (void)wheel:(int)delta;
- (void)hwheel:(int)delta;

@end
