#import <UIKit/UIKit.h>

#define MONITOR_PORT   1212
#define MOUSE_PORT     1213
#define H264_PORT      1215
#define AUDIO_PORT     1217
#define DISCOVERY_PORT 1219
#define CONTROL_PORT   1218
#define TOUCH_PORT     1216

#define kUseH264Key    @"use_h264"
#define kTouchModeKey  @"use_touch"
#define kAudioKey      @"audio_on"
#define kAutoResKey    @"auto_res"
#define kAutoRotateKey @"auto_rotate"
#define kDevModeKey    @"dev_mode"
#define kDeviceIdKey   @"device_id"
#define kPinsKey       @"pins"
#define kThemeModeKey  @"theme_mode"

#define kKeepVideoOffKey @"keep_video_screen_off"

#define kThemeChangedNotification @"DeviceExtendThemeChanged"

#define REMOTE_W 1920
#define REMOTE_H 1080

typedef NS_ENUM(NSInteger, AppThemeMode) {
    AppThemeModeSystem = 0, // iOS 13+ only (runtime detected)
    AppThemeModeLight  = 1, // default on iOS 8-12
    AppThemeModeDark   = 2
};

@interface Theme : NSObject
+ (BOOL)supportsSystemMode;
+ (AppThemeMode)currentMode;
+ (void)setMode:(AppThemeMode)mode;
+ (BOOL)isDark;
+ (void)applyToWindow:(UIWindow *)window;
+ (void)applyToNavigationBar:(UINavigationBar *)navBar;
+ (UIImage *)homeLogoImage;
+ (void)checkSystemThemeChanged;
+ (void)checkSystemThemeChangedWithTraitCollection:(UITraitCollection *)tc;

+ (UIColor *)accentColor;
+ (UIColor *)bgColor;
+ (UIColor *)navColor;
+ (UIColor *)cardColor;
+ (UIColor *)optionBgColor;
+ (UIColor *)surfaceColor;
+ (UIColor *)separatorColor;
+ (UIColor *)textColor;
+ (UIColor *)textBodyColor;
+ (UIColor *)textSubColor;
+ (UIColor *)changelogTextColor;
+ (UIColor *)toastBgColor;
@end

#define ACCENT_COLOR         [Theme accentColor]
#define BG_COLOR             [Theme bgColor]
#define NAV_COLOR            [Theme navColor]
#define CARD_COLOR           [Theme cardColor]
#define OPTION_BG_COLOR      [Theme optionBgColor]
#define SURFACE_COLOR        [Theme surfaceColor]
#define SEPARATOR_COLOR      [Theme separatorColor]
#define TEXT_COLOR           [Theme textColor]
#define TEXT_BODY_COLOR      [Theme textBodyColor]
#define TEXT_SUB_COLOR       [Theme textSubColor]
#define CHANGELOG_TEXT_COLOR [Theme changelogTextColor]
#define TOAST_BG_COLOR       [Theme toastBgColor]
#define HAIRLINE_PX          (1.0 / MAX(1.0, [UIScreen mainScreen].scale))

#define L(key) NSLocalizedString(key, nil)
