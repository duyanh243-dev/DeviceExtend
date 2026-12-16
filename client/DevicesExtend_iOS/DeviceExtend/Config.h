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

#define kKeepVideoOffKey @"keep_video_screen_off"

#define REMOTE_W 1920
#define REMOTE_H 1080

#define ACCENT_COLOR    [UIColor colorWithRed:0.000 green:0.706 blue:0.847 alpha:1.0]
#define BG_COLOR        [UIColor blackColor]
#define NAV_COLOR       [UIColor colorWithWhite:0.07 alpha:1.0]
#define CARD_COLOR      [UIColor colorWithRed:0.110 green:0.110 blue:0.118 alpha:1.0]
#define SURFACE_COLOR   [UIColor colorWithRed:0.173 green:0.173 blue:0.180 alpha:1.0]
#define SEPARATOR_COLOR [UIColor colorWithWhite:0.30 alpha:1.0]
#define TEXT_SUB_COLOR  [UIColor colorWithRed:0.557 green:0.557 blue:0.576 alpha:1.0]
#define HAIRLINE_PX     (1.0 / MAX(1.0, [UIScreen mainScreen].scale))

#define L(key) NSLocalizedString(key, nil)
