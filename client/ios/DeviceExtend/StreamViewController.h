#import <UIKit/UIKit.h>

@interface StreamViewController : UIViewController

- (instancetype)initWithHost:(NSString *)host socketFD:(int)fd h264:(BOOL)h264;

@property (nonatomic) int controlFD;

@end
