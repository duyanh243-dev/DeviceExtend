#import "SettingsViewController.h"
#import "Toaster.h"
#import "Config.h"
#import "AboutViewController.h"

@interface ChevronView : UIView
@end

@implementation ChevronView
- (instancetype)init {
    if ((self = [super initWithFrame:CGRectMake(0, 0, 20, 20)])) {
        self.backgroundColor = [UIColor clearColor];
        self.opaque = NO;
    }
    return self;
}
- (void)drawRect:(CGRect)rect {
    UIBezierPath *p = [UIBezierPath bezierPath];
    p.lineWidth = 2.0;
    p.lineCapStyle = kCGLineCapRound;
    p.lineJoinStyle = kCGLineJoinRound;
    [p moveToPoint:CGPointMake(6.5, 4.5)];
    [p addLineToPoint:CGPointMake(13.5, 10)];
    [p addLineToPoint:CGPointMake(6.5, 15.5)];
    [TEXT_SUB_COLOR setStroke];
    [p stroke];
}
+ (CGAffineTransform)transformForOpen:(BOOL)open {
    return CGAffineTransformMakeRotation(open ? -M_PI_2 : M_PI_2);
}
@end

@interface SettingsViewController () <UIGestureRecognizerDelegate> {
    BOOL _devScreen;
    BOOL _showDevRow;
    BOOL _decoderOpen;
    BOOL _interactiveOpen;
    BOOL _appearanceOpen;
    NSArray<NSArray<NSString *> *> *_cachedSections;
    CGFloat _lastLayoutW;
}
@end

@implementation SettingsViewController

- (instancetype)init {
    return [super initWithStyle:UITableViewStyleGrouped];
}

- (instancetype)initDeveloperSettings {
    if ((self = [super initWithStyle:UITableViewStyleGrouped])) _devScreen = YES;
    return self;
}

- (UIStatusBarStyle)preferredStatusBarStyle {
    return [Theme isDark] ? UIStatusBarStyleLightContent : UIStatusBarStyleDefault;
}

- (BOOL)devModeOn { return [[NSUserDefaults standardUserDefaults] boolForKey:kDevModeKey]; }

- (NSArray<NSString *> *)optionsOfMenu:(NSString *)menu {
    if ([menu isEqualToString:@"decoder"]) return @[ @"decoder_h264", @"decoder_mjpeg" ];
    if ([menu isEqualToString:@"interactive"]) return @[ @"interactive_touch", @"interactive_mouse" ];
    if ([menu isEqualToString:@"appearance"]) {
        if ([Theme supportsSystemMode]) return @[ @"appearance_system", @"appearance_light", @"appearance_dark" ];
        return @[ @"appearance_light", @"appearance_dark" ];
    }
    return nil;
}

- (BOOL)isMenuOpen:(NSString *)menu {
    if ([menu isEqualToString:@"decoder"]) return _decoderOpen;
    if ([menu isEqualToString:@"interactive"]) return _interactiveOpen;
    if ([menu isEqualToString:@"appearance"]) return _appearanceOpen;
    return NO;
}

- (void)setMenu:(NSString *)menu open:(BOOL)open {
    if ([menu isEqualToString:@"decoder"]) _decoderOpen = open;
    else if ([menu isEqualToString:@"interactive"]) _interactiveOpen = open;
    else if ([menu isEqualToString:@"appearance"]) _appearanceOpen = open;
}

- (BOOL)isOptionKey:(NSString *)key {
    return [key hasPrefix:@"decoder_"] || [key hasPrefix:@"interactive_"] || [key hasPrefix:@"appearance_"];
}

- (NSString *)parentMenuForOption:(NSString *)opt {
    if ([opt hasPrefix:@"decoder_"]) return @"decoder";
    if ([opt hasPrefix:@"interactive_"]) return @"interactive";
    if ([opt hasPrefix:@"appearance_"]) return @"appearance";
    return nil;
}

- (void)rebuildSections {
    if (_devScreen) {
        _cachedSections = @[ @[ @"dev_mode_switch", @"dev_keep_video_off" ] ];
        return;
    }
    NSMutableArray *s0 = [NSMutableArray array];
    for (NSString *k in @[ @"decoder", @"interactive", @"appearance" ]) {
        [s0 addObject:k];
        if ([self isMenuOpen:k]) [s0 addObjectsFromArray:[self optionsOfMenu:k]];
    }
    NSArray *s1 = @[ @"audio", @"auto_res", @"auto_rotate" ];
    NSMutableArray *s2 = [NSMutableArray array];
    if (_showDevRow) [s2 addObject:@"dev_settings"];
    [s2 addObject:@"about"];
    _cachedSections = @[ s0, s1, s2 ];
}

- (NSArray<NSArray<NSString *> *> *)sections {
    if (_cachedSections == nil) [self rebuildSections];
    return _cachedSections;
}

- (NSString *)defaultsKeyForRow:(NSString *)row {
    if ([row isEqualToString:@"audio"]) return kAudioKey;
    if ([row isEqualToString:@"auto_res"]) return kAutoResKey;
    if ([row isEqualToString:@"auto_rotate"]) return kAutoRotateKey;
    if ([row isEqualToString:@"dev_mode_switch"]) return kDevModeKey;
    if ([row isEqualToString:@"dev_keep_video_off"]) return kKeepVideoOffKey;
    return nil;
}

- (BOOL)optionSelected:(NSString *)opt {
    NSUserDefaults *d = [NSUserDefaults standardUserDefaults];
    if ([opt isEqualToString:@"decoder_h264"]) return [d boolForKey:kUseH264Key];
    if ([opt isEqualToString:@"decoder_mjpeg"]) return ![d boolForKey:kUseH264Key];
    if ([opt isEqualToString:@"interactive_touch"]) return [d boolForKey:kTouchModeKey];
    if ([opt isEqualToString:@"interactive_mouse"]) return ![d boolForKey:kTouchModeKey];
    AppThemeMode mode = [Theme currentMode];
    if ([opt isEqualToString:@"appearance_system"]) return mode == AppThemeModeSystem;
    if ([opt isEqualToString:@"appearance_light"]) return mode == AppThemeModeLight;
    if ([opt isEqualToString:@"appearance_dark"]) return mode == AppThemeModeDark;
    return NO;
}

- (void)selectOption:(NSString *)opt {
    NSUserDefaults *d = [NSUserDefaults standardUserDefaults];
    if ([opt isEqualToString:@"decoder_h264"]) [d setBool:YES forKey:kUseH264Key];
    else if ([opt isEqualToString:@"decoder_mjpeg"]) [d setBool:NO forKey:kUseH264Key];
    else if ([opt isEqualToString:@"interactive_touch"]) [d setBool:YES forKey:kTouchModeKey];
    else if ([opt isEqualToString:@"interactive_mouse"]) [d setBool:NO forKey:kTouchModeKey];
    else if ([opt isEqualToString:@"appearance_system"]) [Theme setMode:AppThemeModeSystem];
    else if ([opt isEqualToString:@"appearance_light"]) [Theme setMode:AppThemeModeLight];
    else if ([opt isEqualToString:@"appearance_dark"]) [Theme setMode:AppThemeModeDark];
}

- (NSString *)currentChoiceOfMenu:(NSString *)menu {
    for (NSString *opt in [self optionsOfMenu:menu]) if ([self optionSelected:opt]) return L(opt);
    return @"";
}

- (void)applyThemeToCell:(UITableViewCell *)cell key:(NSString *)key {
    BOOL isMenu = [self optionsOfMenu:key] != nil;
    BOOL isOption = [self isOptionKey:key];
    UIColor *rowBg = isOption ? OPTION_BG_COLOR : CARD_COLOR;

    cell.backgroundColor = BG_COLOR;
    cell.contentView.backgroundColor = BG_COLOR;

    UIView *bg = [cell.contentView viewWithTag:100];
    bg.backgroundColor = rowBg;
    [bg viewWithTag:105].backgroundColor = rowBg;
    [bg viewWithTag:106].backgroundColor = rowBg;
    [bg viewWithTag:101].backgroundColor = SEPARATOR_COLOR;

    UILabel *title = (UILabel *)[bg viewWithTag:102];
    title.backgroundColor = [UIColor clearColor];
    title.textColor = TEXT_COLOR;

    if (isMenu) {
        UILabel *detail = (UILabel *)[bg viewWithTag:103];
        detail.backgroundColor = [UIColor clearColor];
        detail.textColor = TEXT_SUB_COLOR;
        detail.text = [self currentChoiceOfMenu:key];
        UIView *chev = [bg viewWithTag:104];
        [chev setNeedsDisplay];
    } else if (isOption) {
        UILabel *chk = (UILabel *)[bg viewWithTag:104];
        chk.backgroundColor = [UIColor clearColor];
        chk.textColor = ACCENT_COLOR;
        chk.text = [self optionSelected:key] ? @"✓" : @"";
    } else if ([self defaultsKeyForRow:key] != nil) {
        UISwitch *sw = (UISwitch *)[bg viewWithTag:104];
        sw.onTintColor = ACCENT_COLOR;
    } else if ([key isEqualToString:@"dev_settings"] || [key isEqualToString:@"about"]) {
        UILabel *discl = (UILabel *)[bg viewWithTag:104];
        discl.backgroundColor = [UIColor clearColor];
        discl.textColor = TEXT_SUB_COLOR;
    }
}

- (void)applyTheme {
    self.view.backgroundColor = BG_COLOR;
    self.tableView.backgroundColor = BG_COLOR;
    for (UITableViewCell *cell in self.tableView.visibleCells) {
        NSIndexPath *ip = [self.tableView indexPathForCell:cell];
        if (!ip) continue;
        NSString *key = [self sections][(NSUInteger)ip.section][(NSUInteger)ip.row];
        [self applyThemeToCell:cell key:key];
    }
    [self setNeedsStatusBarAppearanceUpdate];
}

- (void)themeChanged {
    [self applyTheme];
}

- (void)traitCollectionDidChange:(UITraitCollection *)previousTraitCollection {
    [super traitCollectionDidChange:previousTraitCollection];
    [Theme checkSystemThemeChangedWithTraitCollection:self.traitCollection];
}

- (void)dealloc {
    [[NSNotificationCenter defaultCenter] removeObserver:self];
}

- (void)viewDidLoad {
    [super viewDidLoad];
    self.title = L(_devScreen ? @"dev_settings" : @"settings");
    self.view.backgroundColor = BG_COLOR;
    self.tableView.backgroundColor = BG_COLOR;
    self.tableView.separatorStyle = UITableViewCellSeparatorStyleNone;
    self.tableView.sectionHeaderHeight = 14;
    self.tableView.sectionFooterHeight = 6;
    self.tableView.contentInset = UIEdgeInsetsMake(6, 0, 20, 0);
    _showDevRow = !_devScreen && [self devModeOn];
    [self rebuildSections];
    if (!_devScreen) {
        UITapGestureRecognizer *tapOutside = [[UITapGestureRecognizer alloc] initWithTarget:self action:@selector(backgroundTapped:)];
        tapOutside.cancelsTouchesInView = NO;
        tapOutside.delegate = self;
        [self.tableView addGestureRecognizer:tapOutside];
    }
    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(themeChanged) name:kThemeChangedNotification object:nil];
}

- (BOOL)isAppearanceRowKey:(NSString *)key {
    return [key isEqualToString:@"appearance"] || [key hasPrefix:@"appearance_"];
}

- (BOOL)gestureRecognizer:(UIGestureRecognizer *)gestureRecognizer shouldReceiveTouch:(UITouch *)touch {
    if (!_appearanceOpen) return NO;
    CGPoint pt = [touch locationInView:self.tableView];
    NSIndexPath *ip = [self.tableView indexPathForRowAtPoint:pt];
    if (ip == nil) return YES; // tapped empty background / header / footer
    NSString *key = [self sections][(NSUInteger)ip.section][(NSUInteger)ip.row];
    if ([self isAppearanceRowKey:key]) return NO;
    // Let didSelectRowAtIndexPath: handle menus/nav rows; close directly for empty space and switch rows
    return ([self defaultsKeyForRow:key] != nil);
}

- (void)backgroundTapped:(UITapGestureRecognizer *)gr {
    if (_appearanceOpen) {
        [self toggleMenu:@"appearance"];
    }
}

- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    [self.navigationController setNavigationBarHidden:NO animated:animated];
    [self applyTheme];
}

- (void)viewDidAppear:(BOOL)animated {
    [super viewDidAppear:animated];
    BOOL dev = [self devModeOn];
    if (!_devScreen && _showDevRow != dev) {
        _showDevRow = dev;
        [self rebuildSections];
        [self.tableView reloadSections:[NSIndexSet indexSetWithIndex:2] withRowAnimation:UITableViewRowAnimationFade];
    }
}

- (NSInteger)numberOfSectionsInTableView:(UITableView *)tableView {
    return (NSInteger)[self sections].count;
}

- (NSInteger)tableView:(UITableView *)tableView numberOfRowsInSection:(NSInteger)section {
    return (NSInteger)[self sections][(NSUInteger)section].count;
}

- (CGFloat)tableView:(UITableView *)tableView heightForRowAtIndexPath:(NSIndexPath *)indexPath {
    NSString *key = [self sections][(NSUInteger)indexPath.section][(NSUInteger)indexPath.row];
    return [self isOptionKey:key] ? 44 : 48;
}

- (void)applyGroupingToCell:(UITableViewCell *)cell atIndexPath:(NSIndexPath *)indexPath isOption:(BOOL)isOption {
    NSArray<NSString *> *rows = [self sections][(NSUInteger)indexPath.section];
    BOOL first = indexPath.row == 0;
    BOOL last = indexPath.row == (NSInteger)rows.count - 1;
    UIView *bg = [cell.contentView viewWithTag:100];
    UIView *topCap = [bg viewWithTag:105];
    UIView *botCap = [bg viewWithTag:106];
    UIView *sep = [bg viewWithTag:101];
    UILabel *title = (UILabel *)[bg viewWithTag:102];
    UILabel *detail = (UILabel *)[bg viewWithTag:103];
    UIView *rightView = [bg viewWithTag:104];

    CGFloat w = cell.contentView.bounds.size.width;
    if (w < 40) w = self.tableView.bounds.size.width;
    CGFloat h = cell.contentView.bounds.size.height;
    if (h < 10) h = isOption ? 44 : 48;
    CGFloat inset = 16;
    CGFloat bw = MAX(40, w - 2 * inset);
    bg.frame = CGRectMake(inset, 0, bw, h);

    // Zero-offscreen-pass rounded corners (no CAShapeLayer mask) for 60fps on iPad mini 1 (A5)
    bg.layer.cornerRadius = (first || last) ? 12 : 0;
    topCap.hidden = first || !last;
    botCap.hidden = last || !first;
    topCap.frame = CGRectMake(0, 0, bw, 12);
    botCap.frame = CGRectMake(0, h - 12, bw, 12);

    CGFloat tx = isOption ? 34 : 16;
    CGFloat px = HAIRLINE_PX;
    sep.hidden = last;
    sep.frame = CGRectMake(tx, h - px, MAX(0, bw - tx), px);

    CGFloat rightEdge = bw - 14;
    if (rightView != nil) {
        CGSize rs = rightView.bounds.size;
        rightView.center = CGPointMake(rightEdge - rs.width / 2, h / 2);
        rightEdge -= rs.width + 8;
    }
    if (detail != nil) {
        CGSize ds = [detail sizeThatFits:CGSizeMake(170, h - px)];
        detail.frame = CGRectMake(rightEdge - ds.width, 0, ds.width, h - px);
        rightEdge -= ds.width + 8;
    }
    title.frame = CGRectMake(tx, 0, MAX(40, rightEdge - tx), h - px);
}

- (UITableViewCell *)tableView:(UITableView *)tableView cellForRowAtIndexPath:(NSIndexPath *)indexPath {
    NSString *key = [self sections][(NSUInteger)indexPath.section][(NSUInteger)indexPath.row];
    BOOL isMenu = [self optionsOfMenu:key] != nil;
    BOOL isOption = [self isOptionKey:key];
    UITableViewCell *cell = [tableView dequeueReusableCellWithIdentifier:key];
    if (cell == nil) {
        cell = [[UITableViewCell alloc] initWithStyle:UITableViewCellStyleDefault reuseIdentifier:key];
        cell.backgroundColor = BG_COLOR;
        cell.contentView.backgroundColor = BG_COLOR;
        cell.selectionStyle = UITableViewCellSelectionStyleNone;

        UIColor *rowBg = isOption ? OPTION_BG_COLOR : CARD_COLOR;

        UIView *bg = [[UIView alloc] init];
        bg.tag = 100;
        bg.backgroundColor = rowBg;
        bg.opaque = YES;
        [cell.contentView addSubview:bg];

        UIView *topCap = [[UIView alloc] init];
        topCap.tag = 105;
        topCap.backgroundColor = rowBg;
        topCap.opaque = YES;
        [bg addSubview:topCap];

        UIView *botCap = [[UIView alloc] init];
        botCap.tag = 106;
        botCap.backgroundColor = rowBg;
        botCap.opaque = YES;
        [bg addSubview:botCap];

        UILabel *title = [[UILabel alloc] init];
        title.tag = 102;
        title.backgroundColor = [UIColor clearColor];
        title.opaque = NO;
        title.textColor = TEXT_COLOR;
        title.font = [UIFont systemFontOfSize:(isOption ? 15 : 17)];
        title.numberOfLines = 2;
        [bg addSubview:title];

        if (isMenu) {
            UILabel *detail = [[UILabel alloc] init];
            detail.tag = 103;
            detail.backgroundColor = [UIColor clearColor];
            detail.opaque = NO;
            detail.textColor = TEXT_SUB_COLOR;
            detail.font = [UIFont systemFontOfSize:15];
            detail.textAlignment = NSTextAlignmentRight;
            [bg addSubview:detail];

            ChevronView *chev = [[ChevronView alloc] init];
            chev.tag = 104;
            [bg addSubview:chev];
        } else if (isOption) {
            UILabel *chk = [[UILabel alloc] initWithFrame:CGRectMake(0, 0, 22, 22)];
            chk.tag = 104;
            chk.backgroundColor = [UIColor clearColor];
            chk.opaque = NO;
            chk.font = [UIFont boldSystemFontOfSize:16];
            chk.textColor = ACCENT_COLOR;
            chk.textAlignment = NSTextAlignmentRight;
            [bg addSubview:chk];
        } else if ([self defaultsKeyForRow:key] != nil) {
            UISwitch *sw = [[UISwitch alloc] init];
            sw.tag = 104;
            sw.onTintColor = ACCENT_COLOR;
            [sw addTarget:self action:@selector(h264Toggled:) forControlEvents:UIControlEventValueChanged];
            [bg addSubview:sw];
        } else if ([key isEqualToString:@"dev_settings"] || [key isEqualToString:@"about"]) {
            UILabel *discl = [[UILabel alloc] initWithFrame:CGRectMake(0, 0, 14, 22)];
            discl.tag = 104;
            discl.backgroundColor = [UIColor clearColor];
            discl.opaque = NO;
            discl.text = @"›";
            discl.textColor = TEXT_SUB_COLOR;
            discl.font = [UIFont systemFontOfSize:22];
            discl.textAlignment = NSTextAlignmentRight;
            [bg addSubview:discl];
        }

        // Add separator last so opaque title/detail labels never occlude it on 1x screens
        UIView *sep = [[UIView alloc] init];
        sep.tag = 101;
        sep.backgroundColor = SEPARATOR_COLOR;
        sep.opaque = YES;
        [bg addSubview:sep];
    }

    UIView *bg = [cell.contentView viewWithTag:100];
    ((UILabel *)[bg viewWithTag:102]).text = L(key);
    if (isMenu) {
        ((UILabel *)[bg viewWithTag:103]).text = [self currentChoiceOfMenu:key];
        [bg viewWithTag:104].transform = [ChevronView transformForOpen:[self isMenuOpen:key]];
    }
    if (isOption) {
        ((UILabel *)[bg viewWithTag:104]).text = [self optionSelected:key] ? @"✓" : @"";
    }
    NSString *defaultsKey = [self defaultsKeyForRow:key];
    if (defaultsKey != nil) {
        UISwitch *sw = (UISwitch *)[bg viewWithTag:104];
        sw.accessibilityIdentifier = key;
        sw.on = [[NSUserDefaults standardUserDefaults] boolForKey:defaultsKey];
    }
    [self applyThemeToCell:cell key:key];
    [self applyGroupingToCell:cell atIndexPath:indexPath isOption:isOption];
    return cell;
}

- (void)tableView:(UITableView *)tableView willDisplayCell:(UITableViewCell *)cell forRowAtIndexPath:(NSIndexPath *)indexPath {
    NSString *key = [self sections][(NSUInteger)indexPath.section][(NSUInteger)indexPath.row];
    [self applyThemeToCell:cell key:key];
    [self applyGroupingToCell:cell atIndexPath:indexPath isOption:[self isOptionKey:key]];
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGFloat w = self.tableView.bounds.size.width;
    if (fabs(w - _lastLayoutW) < 0.5) return;
    _lastLayoutW = w;
    for (UITableViewCell *cell in self.tableView.visibleCells) {
        NSIndexPath *ip = [self.tableView indexPathForCell:cell];
        if (!ip) continue;
        NSString *key = [self sections][(NSUInteger)ip.section][(NSUInteger)ip.row];
        [self applyGroupingToCell:cell atIndexPath:ip isOption:[self isOptionKey:key]];
    }
}

- (void)h264Toggled:(UISwitch *)sender {
    NSString *row = sender.accessibilityIdentifier;
    NSString *defaultsKey = [self defaultsKeyForRow:row];
    if (defaultsKey) [[NSUserDefaults standardUserDefaults] setBool:sender.isOn forKey:defaultsKey];
    if (_appearanceOpen) [self toggleMenu:@"appearance"];
    if (_devScreen && [row isEqualToString:@"dev_mode_switch"] && !sender.isOn) {
        [self.navigationController popViewControllerAnimated:YES];
    }
}

- (void)toggleMenu:(NSString *)menu {
    NSUInteger parent = [[self sections][0] indexOfObject:menu];
    NSArray *opts = [self optionsOfMenu:menu];
    NSMutableArray *paths = [NSMutableArray array];
    for (NSUInteger k = 0; k < opts.count; k++) [paths addObject:[NSIndexPath indexPathForRow:(NSInteger)(parent + 1 + k) inSection:0]];
    BOOL opening = ![self isMenuOpen:menu];
    [self setMenu:menu open:opening];
    [self rebuildSections];
    [self.tableView beginUpdates];
    if (opening) [self.tableView insertRowsAtIndexPaths:paths withRowAnimation:UITableViewRowAnimationFade];
    else [self.tableView deleteRowsAtIndexPaths:paths withRowAnimation:UITableViewRowAnimationFade];
    [self.tableView endUpdates];
    for (UITableViewCell *c in self.tableView.visibleCells) {
        NSIndexPath *ip = [self.tableView indexPathForCell:c];
        if (ip && ip.section == 0) {
            NSString *k = [self sections][0][(NSUInteger)ip.row];
            [self applyGroupingToCell:c atIndexPath:ip isOption:[self isOptionKey:k]];
        }
    }
    UITableViewCell *cell = [self.tableView cellForRowAtIndexPath:[NSIndexPath indexPathForRow:(NSInteger)parent inSection:0]];
    UIView *bg = [cell.contentView viewWithTag:100];
    ((UILabel *)[bg viewWithTag:103]).text = [self currentChoiceOfMenu:menu];
    [self applyGroupingToCell:cell atIndexPath:[NSIndexPath indexPathForRow:(NSInteger)parent inSection:0] isOption:NO];
    [UIView animateWithDuration:0.25 animations:^{
        [bg viewWithTag:104].transform = [ChevronView transformForOpen:opening];
    }];
}

- (void)tableView:(UITableView *)tableView didSelectRowAtIndexPath:(NSIndexPath *)indexPath {
    [tableView deselectRowAtIndexPath:indexPath animated:YES];
    NSString *key = [self sections][(NSUInteger)indexPath.section][(NSUInteger)indexPath.row];
    if ([self optionsOfMenu:key] != nil) {
        if (_appearanceOpen && ![key isEqualToString:@"appearance"]) {
            [self toggleMenu:@"appearance"];
        }
        [self toggleMenu:key];
    } else if ([self isOptionKey:key]) {
        NSString *parentMenu = [self parentMenuForOption:key];
        [self selectOption:key];
        for (NSString *opt in [self optionsOfMenu:parentMenu]) {
            NSUInteger r = [[self sections][0] indexOfObject:opt];
            if (r != NSNotFound) {
                UITableViewCell *c = [self.tableView cellForRowAtIndexPath:[NSIndexPath indexPathForRow:(NSInteger)r inSection:0]];
                UIView *bg = [c.contentView viewWithTag:100];
                ((UILabel *)[bg viewWithTag:104]).text = [self optionSelected:opt] ? @"✓" : @"";
            }
        }
        if ([parentMenu isEqualToString:@"appearance"]) {
            // Keep Appearance menu expanded after selection; user closes it by tapping outside or tapping Appearance again
            NSUInteger parentRow = [[self sections][0] indexOfObject:parentMenu];
            if (parentRow != NSNotFound) {
                NSIndexPath *pIP = [NSIndexPath indexPathForRow:(NSInteger)parentRow inSection:0];
                UITableViewCell *c = [self.tableView cellForRowAtIndexPath:pIP];
                if (c != nil) {
                    [self applyThemeToCell:c key:parentMenu];
                    [self applyGroupingToCell:c atIndexPath:pIP isOption:NO];
                }
            }
            return;
        }
        [self toggleMenu:parentMenu];
        if (_appearanceOpen) [self toggleMenu:@"appearance"];
    } else if ([key isEqualToString:@"dev_settings"]) {
        if (_appearanceOpen) [self toggleMenu:@"appearance"];
        [self.navigationController pushViewController:[[SettingsViewController alloc] initDeveloperSettings] animated:YES];
    } else if ([key isEqualToString:@"about"]) {
        if (_appearanceOpen) [self toggleMenu:@"appearance"];
        [self.navigationController pushViewController:[[AboutViewController alloc] init] animated:YES];
    } else if (_appearanceOpen) {
        [self toggleMenu:@"appearance"];
    }
}

@end
