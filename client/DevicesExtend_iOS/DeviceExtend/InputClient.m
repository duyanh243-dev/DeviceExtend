#import "InputClient.h"

@implementation InputClient

- (void)moveToX:(int)x y:(int)y {
    [self postLine:[NSString stringWithFormat:@"M,%d,%d\n", x, y] coalescePrefix:@"M,"];
}

- (void)button:(char)button down:(BOOL)down {
    [self postLine:[NSString stringWithFormat:@"%@,%c\n", down ? @"D" : @"U", button] coalescePrefix:nil];
}

- (void)touchFrame:(NSString *)line {
    [self postLine:line coalescePrefix:nil];
}

- (void)wheel:(int)delta {
    if (delta != 0) [self postLine:[NSString stringWithFormat:@"W,%d\n", delta] coalescePrefix:nil];
}

- (void)hwheel:(int)delta {
    if (delta != 0) [self postLine:[NSString stringWithFormat:@"H,%d\n", delta] coalescePrefix:nil];
}

@end
