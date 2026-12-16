#import "AppDelegate.h"
#import "MainViewController.h"
#import "Config.h"

@implementation AppDelegate

- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)launchOptions {
    [[NSUserDefaults standardUserDefaults] registerDefaults:@{ kUseH264Key : @YES, kAudioKey : @YES, kAutoResKey : @YES }];

    self.window = [[UIWindow alloc] initWithFrame:[UIScreen mainScreen].bounds];
    self.window.backgroundColor = [UIColor blackColor];

    MainViewController *main = [[MainViewController alloc] init];
    UINavigationController *nav = [[UINavigationController alloc] initWithRootViewController:main];
    nav.navigationBar.barStyle = UIBarStyleBlack;
    nav.navigationBar.translucent = NO;
    nav.navigationBar.barTintColor = NAV_COLOR;
    nav.navigationBar.tintColor = ACCENT_COLOR;
    nav.navigationBar.titleTextAttributes = @{
        NSForegroundColorAttributeName : [UIColor whiteColor],
        NSFontAttributeName : [UIFont boldSystemFontOfSize:17]
    };

    self.window.rootViewController = nav;
    [self.window makeKeyAndVisible];
    return YES;
}

@end
