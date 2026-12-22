#import <Foundation/Foundation.h>
#import <AVFoundation/AVFoundation.h>
#import <CoreGraphics/CoreGraphics.h>

@interface H264Player : NSObject

@property (nonatomic, readonly) AVSampleBufferDisplayLayer *layer;

@property (nonatomic, copy) void (^sizeChanged)(CGSize size);

- (void)submitAccessUnit:(const uint8_t *)data length:(size_t)length;

- (int)takeDroppedCount;

@end
