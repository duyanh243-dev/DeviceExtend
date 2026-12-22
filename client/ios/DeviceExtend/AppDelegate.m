#import "AppDelegate.h"
#import "MainViewController.h"
#import "Config.h"
#import <objc/message.h>
#import <QuartzCore/QuartzCore.h>

typedef NSInteger (*DEGetStyleFn)(id, SEL);
typedef void (*DESetStyleFn)(id, SEL, NSInteger);

static BOOL gLastResolvedDark = NO;
static BOOL gHasLastResolved = NO;

static NSInteger DEStyleFromTraitCollection(UITraitCollection *tc) {
    if (tc == nil) return 0;
    SEL sel = NSSelectorFromString(@"userInterfaceStyle");
    if (![tc respondsToSelector:sel]) return 0;
    return ((DEGetStyleFn)objc_msgSend)(tc, sel);
}

static UITraitCollection *DECurrentClassTraitCollection(void) {
    SEL sel = NSSelectorFromString(@"currentTraitCollection");
    Class cls = [UITraitCollection class];
    if ([cls respondsToSelector:sel]) {
        typedef id (*DEGetObjFn)(id, SEL);
        id obj = ((DEGetObjFn)objc_msgSend)(cls, sel);
        if ([obj isKindOfClass:[UITraitCollection class]]) return (UITraitCollection *)obj;
    }
    return nil;
}

static UITraitCollection *DEWindowSceneTraitCollection(UIWindow *window) {
    if (window == nil) return nil;
    SEL sceneSel = NSSelectorFromString(@"windowScene");
    if (![window respondsToSelector:sceneSel]) return nil;
    typedef id (*DEGetObjFn)(id, SEL);
    id scene = ((DEGetObjFn)objc_msgSend)(window, sceneSel);
    if (scene == nil) return nil;
    SEL tcSel = NSSelectorFromString(@"traitCollection");
    if (![scene respondsToSelector:tcSel]) return nil;
    id tc = ((DEGetObjFn)objc_msgSend)(scene, tcSel);
    return [tc isKindOfClass:[UITraitCollection class]] ? (UITraitCollection *)tc : nil;
}

static UIWindow *DEPrimaryWindow(void) {
    UIApplication *app = [UIApplication sharedApplication];
    UIWindow *w = app.keyWindow;
    if (w == nil) w = app.windows.firstObject;
    return w;
}

@implementation Theme

+ (BOOL)supportsSystemMode {
    NSOperatingSystemVersion ver = [NSProcessInfo processInfo].operatingSystemVersion;
    if (ver.majorVersion < 13) return NO;
    SEL sel = NSSelectorFromString(@"userInterfaceStyle");
    UITraitCollection *tc = [UIScreen mainScreen].traitCollection;
    if (tc != nil && [tc respondsToSelector:sel]) return YES;
    UIWindow *w = DEPrimaryWindow();
    return w != nil && w.traitCollection != nil && [w.traitCollection respondsToSelector:sel];
}

+ (BOOL)systemIsDarkWithTraitCollection:(UITraitCollection *)hintTC {
    if (![self supportsSystemMode]) return NO;
    AppThemeMode mode = [self currentMode];
    UIWindow *win = DEPrimaryWindow();

    // 1. If called from traitCollectionDidChange: while in System mode, trust the fresh VC/view traitCollection first
    if (mode == AppThemeModeSystem && hintTC != nil) {
        NSInteger s = DEStyleFromTraitCollection(hintTC);
        if (s == 2) return YES;
        if (s == 1) {
            // Double-check screen traitCollection in case VC lagged during transition
            NSInteger ss = DEStyleFromTraitCollection([UIScreen mainScreen].traitCollection);
            if (ss == 2) return YES;
            return NO;
        }
    }

    // 2. Check screen-level trait collections (unaffected by window overrides)
    NSInteger sScreen = DEStyleFromTraitCollection([UIScreen mainScreen].traitCollection);
    if (sScreen == 2) return YES;
    if (win != nil && win.screen != nil && win.screen != [UIScreen mainScreen]) {
        NSInteger sWinScreen = DEStyleFromTraitCollection(win.screen.traitCollection);
        if (sWinScreen == 2) return YES;
    }

    // 3. When in System mode (no override set), also inspect scene / window / rootVC / current trait collections
    if (mode == AppThemeModeSystem) {
        NSInteger sScene = DEStyleFromTraitCollection(DEWindowSceneTraitCollection(win));
        if (sScene == 2) return YES;

        NSInteger sWin = DEStyleFromTraitCollection(win.traitCollection);
        if (sWin == 2) return YES;

        NSInteger sRoot = DEStyleFromTraitCollection(win.rootViewController.traitCollection);
        if (sRoot == 2) return YES;

        NSInteger sCur = DEStyleFromTraitCollection(DECurrentClassTraitCollection());
        if (sCur == 2) return YES;
    }

    return NO;
}

+ (BOOL)systemIsDark {
    return [self systemIsDarkWithTraitCollection:nil];
}

+ (AppThemeMode)currentMode {
    NSUserDefaults *ud = [NSUserDefaults standardUserDefaults];
    id saved = [ud objectForKey:kThemeModeKey];
    if (saved == nil) {
        return [self supportsSystemMode] ? AppThemeModeSystem : AppThemeModeLight;
    }
    NSInteger v = [saved integerValue];
    if (v == AppThemeModeSystem) {
        return [self supportsSystemMode] ? AppThemeModeSystem : AppThemeModeLight;
    }
    if (v == AppThemeModeDark) return AppThemeModeDark;
    return AppThemeModeLight;
}

+ (BOOL)isDark {
    AppThemeMode mode = [self currentMode];
    if (mode == AppThemeModeSystem) return [self systemIsDarkWithTraitCollection:nil];
    return mode == AppThemeModeDark;
}

+ (void)applyOverrideStyle:(NSInteger)style toWindow:(UIWindow *)window {
    if (window == nil) return;
    SEL setSel = NSSelectorFromString(@"setOverrideUserInterfaceStyle:");
    if ([window respondsToSelector:setSel]) {
        ((DESetStyleFn)objc_msgSend)(window, setSel, style);
    }
}

+ (void)applyToWindow:(UIWindow *)window {
    if (window == nil) return;
    AppThemeMode mode = [self currentMode];
    // UIUserInterfaceStyle: Unspecified=0, Light=1, Dark=2
    NSInteger style = (mode == AppThemeModeSystem) ? 0 : (mode == AppThemeModeDark ? 2 : 1);
    if ([self supportsSystemMode]) {
        NSArray<UIWindow *> *allWindows = [UIApplication sharedApplication].windows;
        if (allWindows.count > 0) {
            for (UIWindow *w in allWindows) {
                [self applyOverrideStyle:style toWindow:w];
            }
        }
        [self applyOverrideStyle:style toWindow:window];
    }
    window.backgroundColor = [self bgColor];
}

+ (void)applyToNavigationBar:(UINavigationBar *)navBar {
    if (navBar == nil) return;
    BOOL dark = [self isDark];
    navBar.barStyle = dark ? UIBarStyleBlack : UIBarStyleDefault;
    navBar.translucent = NO;
    navBar.barTintColor = [self navColor];
    navBar.tintColor = [self accentColor];
    navBar.titleTextAttributes = @{
        NSForegroundColorAttributeName : [self textColor],
        NSFontAttributeName : [UIFont boldSystemFontOfSize:17]
    };
}

+ (void)postThemeNotificationAnimated:(BOOL)animated {
    UIWindow *window = DEPrimaryWindow();
    UIApplication *app = [UIApplication sharedApplication];
    BOOL canAnimate = animated && window != nil && !window.hidden && app.applicationState == UIApplicationStateActive;

    void (^applyUpdates)(void) = ^{
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        if (window != nil) {
            window.backgroundColor = [self bgColor];
            if ([window.rootViewController isKindOfClass:[UINavigationController class]]) {
                UINavigationController *nav = (UINavigationController *)window.rootViewController;
                [self applyToNavigationBar:nav.navigationBar];
            }
        }
        [[NSNotificationCenter defaultCenter] postNotificationName:kThemeChangedNotification object:nil];
        if (window != nil) [window layoutIfNeeded];
        [CATransaction commit];
    };

    if (canAnimate) {
        [UIView transitionWithView:window
                          duration:0.22
                           options:(UIViewAnimationOptionTransitionCrossDissolve |
                                    UIViewAnimationOptionAllowUserInteraction |
                                    UIViewAnimationOptionBeginFromCurrentState)
                        animations:applyUpdates
                        completion:nil];
    } else {
        applyUpdates();
    }
}

+ (void)setMode:(AppThemeMode)mode {
    if (mode == AppThemeModeSystem && ![self supportsSystemMode]) {
        mode = AppThemeModeLight;
    }
    BOOL prevDark = gHasLastResolved ? gLastResolvedDark : [self isDark];
    [[NSUserDefaults standardUserDefaults] setInteger:mode forKey:kThemeModeKey];

    UIWindow *window = DEPrimaryWindow();
    [self applyToWindow:window];

    BOOL newDark = [self isDark];
    gLastResolvedDark = newDark;
    gHasLastResolved = YES;

    if (newDark != prevDark) {
        [self postThemeNotificationAnimated:YES];
    } else {
        if (window != nil) {
            window.backgroundColor = [self bgColor];
            if ([window.rootViewController isKindOfClass:[UINavigationController class]]) {
                UINavigationController *nav = (UINavigationController *)window.rootViewController;
                [self applyToNavigationBar:nav.navigationBar];
            }
        }
        [[NSNotificationCenter defaultCenter] postNotificationName:kThemeChangedNotification object:nil];
    }

    // Re-check once on next main-queue turn after UIKit propagates overrideUserInterfaceStyle changes
    if (mode == AppThemeModeSystem) {
        dispatch_async(dispatch_get_main_queue(), ^{
            [self checkSystemThemeChangedWithTraitCollection:window.rootViewController.traitCollection];
        });
    }
}

+ (void)checkSystemThemeChanged {
    [self checkSystemThemeChangedWithTraitCollection:nil];
}

+ (void)checkSystemThemeChangedWithTraitCollection:(UITraitCollection *)tc {
    AppThemeMode mode = [self currentMode];
    BOOL dark = (mode == AppThemeModeSystem) ? [self systemIsDarkWithTraitCollection:tc] : (mode == AppThemeModeDark);
    if (!gHasLastResolved) {
        gLastResolvedDark = dark;
        gHasLastResolved = YES;
        return;
    }
    if (dark != gLastResolvedDark) {
        gLastResolvedDark = dark;
        [self postThemeNotificationAnimated:YES];
    }
}

+ (UIImage *)homeLogoImage {
    UIImage *img = [UIImage imageNamed:([self isDark] ? @"home_logo_dark" : @"home_logo")];
    return img ?: [UIImage imageNamed:@"home_logo"];
}

+ (UIColor *)accentColor {
    return [self isDark]
        ? [UIColor colorWithRed:0.000 green:0.706 blue:0.847 alpha:1.0]
        : [UIColor colorWithRed:0.000 green:0.592 blue:0.722 alpha:1.0];
}

+ (UIColor *)bgColor {
    return [self isDark]
        ? [UIColor blackColor]
        : [UIColor colorWithRed:0.949 green:0.949 blue:0.969 alpha:1.0];
}

+ (UIColor *)navColor {
    return [self isDark]
        ? [UIColor colorWithWhite:0.07 alpha:1.0]
        : [UIColor colorWithRed:0.976 green:0.976 blue:0.980 alpha:1.0];
}

+ (UIColor *)cardColor {
    return [self isDark]
        ? [UIColor colorWithRed:0.110 green:0.110 blue:0.118 alpha:1.0]
        : [UIColor whiteColor];
}

+ (UIColor *)optionBgColor {
    return [self isDark]
        ? [UIColor colorWithWhite:0.08 alpha:1.0]
        : [UIColor colorWithRed:0.965 green:0.965 blue:0.980 alpha:1.0];
}

+ (UIColor *)surfaceColor {
    return [self isDark]
        ? [UIColor colorWithRed:0.173 green:0.173 blue:0.180 alpha:1.0]
        : [UIColor colorWithRed:0.898 green:0.898 blue:0.918 alpha:1.0];
}

+ (UIColor *)separatorColor {
    return [self isDark]
        ? [UIColor colorWithWhite:0.30 alpha:1.0]
        : [UIColor colorWithRed:0.776 green:0.776 blue:0.784 alpha:1.0];
}

+ (UIColor *)textColor {
    return [self isDark] ? [UIColor whiteColor] : [UIColor blackColor];
}

+ (UIColor *)textBodyColor {
    return [self isDark]
        ? [UIColor colorWithWhite:0.86 alpha:1.0]
        : [UIColor colorWithRed:0.110 green:0.110 blue:0.118 alpha:1.0];
}

+ (UIColor *)textSubColor {
    return [self isDark]
        ? [UIColor colorWithRed:0.557 green:0.557 blue:0.576 alpha:1.0]
        : [UIColor colorWithRed:0.424 green:0.424 blue:0.439 alpha:1.0];
}

+ (UIColor *)changelogTextColor {
    return [self isDark]
        ? [UIColor colorWithWhite:0.65 alpha:1.0]
        : [UIColor colorWithWhite:0.33 alpha:1.0];
}

+ (UIColor *)toastBgColor {
    return [self isDark]
        ? [UIColor colorWithRed:0.110 green:0.110 blue:0.118 alpha:0.95]
        : [UIColor colorWithRed:0.110 green:0.110 blue:0.118 alpha:0.92];
}

@end

@implementation AppDelegate

- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)launchOptions {
    [[NSUserDefaults standardUserDefaults] registerDefaults:@{
        kUseH264Key : @YES,
        kAudioKey   : @YES,
        kAutoResKey : @YES
    }];

    self.window = [[UIWindow alloc] initWithFrame:[UIScreen mainScreen].bounds];
    [Theme applyToWindow:self.window];

    MainViewController *main = [[MainViewController alloc] init];
    UINavigationController *nav = [[UINavigationController alloc] initWithRootViewController:main];
    [Theme applyToNavigationBar:nav.navigationBar];

    self.window.rootViewController = nav;
    [self.window makeKeyAndVisible];
    [Theme checkSystemThemeChanged];
    return YES;
}

- (void)applicationWillEnterForeground:(UIApplication *)application {
    // Wait until UIKit finishes restoring the scene traits cleanly before crossfading
}

- (void)applicationDidBecomeActive:(UIApplication *)application {
    [Theme checkSystemThemeChanged];
}

@end
