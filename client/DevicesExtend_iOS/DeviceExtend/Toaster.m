#import "Toaster.h"
#import "Config.h"

@implementation Toaster

+ (void)show:(NSString *)message duration:(NSTimeInterval)seconds {
    if (![NSThread isMainThread]) {
        dispatch_async(dispatch_get_main_queue(), ^{ [self show:message duration:seconds]; });
        return;
    }
    UIWindow *window = [UIApplication sharedApplication].keyWindow;
    if (window == nil) window = [UIApplication sharedApplication].windows.firstObject;
    if (window == nil || message.length == 0) return;

    CGFloat maxW = MIN(340, window.bounds.size.width * 0.76);
    UILabel *label = [[UILabel alloc] init];
    label.numberOfLines = 0;
    label.textAlignment = NSTextAlignmentCenter;
    label.textColor = [UIColor whiteColor];
    label.font = [UIFont systemFontOfSize:14];
    label.text = message;
    CGSize fit = [label sizeThatFits:CGSizeMake(maxW - 36, CGFLOAT_MAX)];
    CGFloat w = MIN(maxW, fit.width + 36);
    CGFloat h = MAX(38, fit.height + 20);

    CGFloat finalY = window.bounds.size.height - h - 54;
    UIView *toast = [[UIView alloc] initWithFrame:CGRectMake((window.bounds.size.width - w) / 2, finalY, w, h)];
    toast.backgroundColor = [CARD_COLOR colorWithAlphaComponent:0.95];
    toast.layer.cornerRadius = h < 48 ? h / 2.0 : 14.0;
    toast.userInteractionEnabled = NO;
    toast.alpha = 0;
    toast.autoresizingMask = UIViewAutoresizingFlexibleTopMargin
                           | UIViewAutoresizingFlexibleLeftMargin | UIViewAutoresizingFlexibleRightMargin;
    label.frame = CGRectMake(18, (h - fit.height) / 2, w - 36, fit.height);
    [toast addSubview:label];
    [window addSubview:toast];

    [UIView animateWithDuration:0.2 animations:^{ toast.alpha = 1; } completion:^(BOOL f) {
        [UIView animateWithDuration:0.3 delay:seconds options:0 animations:^{ toast.alpha = 0; }
                         completion:^(BOOL f2) { [toast removeFromSuperview]; }];
    }];
}

@end
