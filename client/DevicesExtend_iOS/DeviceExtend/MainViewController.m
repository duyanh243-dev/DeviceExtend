#import "MainViewController.h"
#import "SettingsViewController.h"
#import "StreamViewController.h"
#import "Toaster.h"
#import "Net.h"
#import "Config.h"
#import "ControlClient.h"
#import "Discovery.h"

static NSString *const kLastIP = @"last_ip";

@interface MainViewController () <UITextFieldDelegate> {
    UIImageView *_logo;
    UILabel *_titleLabel;
    UIButton *_settingsButton;

    UIView *_ipBar;
    UITextField *_ipField;
    UIButton *_connectButton;

    UILabel *_sectionLabel;
    UIView *_listContainer;
    UIScrollView *_listScroll;
    UIView *_searchingRow;
    UIActivityIndicatorView *_scanSpinner;
    UILabel *_searching;

    Discovery *_discovery;
    NSArray<NSDictionary *> *_entries;

    UIActivityIndicatorView *_spinner;
    UIButton *_cancelButton;
    UILabel *_statusLabel;
    BOOL _connecting;
    UIView *_movingRow;
    CGRect _movingRowHome;
    int _attempt;
}
@end

@implementation MainViewController

- (UIStatusBarStyle)preferredStatusBarStyle {
    return [Theme isDark] ? UIStatusBarStyleLightContent : UIStatusBarStyleDefault;
}

- (UIImage *)displayGlyphImage {
    CGSize size = CGSizeMake(22, 22);
    UIGraphicsBeginImageContextWithOptions(size, NO, 0);
    UIBezierPath *screen = [UIBezierPath bezierPathWithRoundedRect:CGRectMake(2, 3.5, 18, 12) cornerRadius:2.2];
    screen.lineWidth = 1.6;
    [TEXT_SUB_COLOR setStroke];
    [screen stroke];

    UIBezierPath *stand = [UIBezierPath bezierPath];
    [stand moveToPoint:CGPointMake(11, 15.5)];
    [stand addLineToPoint:CGPointMake(11, 18.5)];
    [stand moveToPoint:CGPointMake(7, 18.5)];
    [stand addLineToPoint:CGPointMake(15, 18.5)];
    stand.lineWidth = 1.6;
    stand.lineCapStyle = kCGLineCapRound;
    [stand stroke];

    UIImage *img = UIGraphicsGetImageFromCurrentImageContext();
    UIGraphicsEndImageContext();
    return img;
}

- (void)applyTheme {
    BOOL dark = [Theme isDark];
    self.view.backgroundColor = BG_COLOR;
    _logo.image = [Theme homeLogoImage];
    _titleLabel.textColor = TEXT_COLOR;

    _settingsButton.tintColor = TEXT_COLOR;

    _ipBar.backgroundColor = CARD_COLOR;
    _ipField.textColor = TEXT_COLOR;
    _ipField.attributedPlaceholder = [[NSAttributedString alloc]
        initWithString:L(@"enter_ip_hint")
            attributes:@{ NSForegroundColorAttributeName : TEXT_SUB_COLOR }];
    _ipField.keyboardAppearance = dark ? UIKeyboardAppearanceDark : UIKeyboardAppearanceLight;
    _ipField.tintColor = ACCENT_COLOR;
    _connectButton.backgroundColor = ACCENT_COLOR;

    _sectionLabel.textColor = TEXT_SUB_COLOR;
    _listContainer.backgroundColor = CARD_COLOR;
    _scanSpinner.color = TEXT_SUB_COLOR;
    _searching.textColor = TEXT_SUB_COLOR;

    _spinner.color = dark ? [UIColor whiteColor] : TEXT_SUB_COLOR;
    _cancelButton.tintColor = TEXT_SUB_COLOR;
    _statusLabel.textColor = TEXT_SUB_COLOR;

    if (_movingRow != nil) {
        _movingRow.backgroundColor = CARD_COLOR;
        ((UILabel *)[_movingRow viewWithTag:1]).textColor = TEXT_COLOR;
        ((UILabel *)[_movingRow viewWithTag:2]).textColor = TEXT_SUB_COLOR;
        UIButton *mb = (UIButton *)[_movingRow viewWithTag:3];
        [mb setTitleColor:TEXT_COLOR forState:UIControlStateNormal];
        mb.backgroundColor = SURFACE_COLOR;
        ((UIImageView *)[_movingRow viewWithTag:4]).image = [self displayGlyphImage];
    }

    if (!_connecting) {
        UIImage *glyph = [self displayGlyphImage];
        UIColor *textCol = TEXT_COLOR;
        UIColor *subCol = TEXT_SUB_COLOR;
        UIColor *surfCol = SURFACE_COLOR;
        UIColor *sepCol = SEPARATOR_COLOR;
        for (UIView *row in _listScroll.subviews) {
            ((UILabel *)[row viewWithTag:1]).textColor = textCol;
            ((UILabel *)[row viewWithTag:2]).textColor = subCol;
            UIButton *b = (UIButton *)[row viewWithTag:3];
            [b setTitleColor:textCol forState:UIControlStateNormal];
            b.backgroundColor = surfCol;
            ((UIImageView *)[row viewWithTag:4]).image = glyph;
            [row viewWithTag:5].backgroundColor = sepCol;
        }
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
    self.view.backgroundColor = BG_COLOR;

    _logo = [[UIImageView alloc] initWithImage:[Theme homeLogoImage]];
    _logo.contentMode = UIViewContentModeScaleAspectFit;
    _logo.clipsToBounds = YES;
    [self.view addSubview:_logo];

    _titleLabel = [[UILabel alloc] init];
    _titleLabel.text = @"DeviceExtend";
    _titleLabel.textColor = TEXT_COLOR;
    _titleLabel.font = [UIFont boldSystemFontOfSize:26];
    _titleLabel.textAlignment = NSTextAlignmentCenter;
    [self.view addSubview:_titleLabel];

    _settingsButton = [UIButton buttonWithType:UIButtonTypeCustom];
    UIImage *gear = [[UIImage imageNamed:@"settings_ico"] imageWithRenderingMode:UIImageRenderingModeAlwaysTemplate];
    [_settingsButton setImage:gear forState:UIControlStateNormal];
    _settingsButton.tintColor = TEXT_COLOR;
    _settingsButton.imageView.contentMode = UIViewContentModeScaleAspectFit;
    _settingsButton.imageEdgeInsets = UIEdgeInsetsMake(9, 9, 9, 9);
    _settingsButton.accessibilityLabel = L(@"settings");
    [_settingsButton addTarget:self action:@selector(openSettings) forControlEvents:UIControlEventTouchUpInside];
    [self.view addSubview:_settingsButton];

    _ipBar = [[UIView alloc] init];
    _ipBar.backgroundColor = CARD_COLOR;
    _ipBar.layer.cornerRadius = 14;
    [self.view addSubview:_ipBar];

    _ipField = [[UITextField alloc] init];
    _ipField.backgroundColor = [UIColor clearColor];
    _ipField.textColor = TEXT_COLOR;
    _ipField.font = [UIFont systemFontOfSize:15];
    _ipField.attributedPlaceholder = [[NSAttributedString alloc]
        initWithString:L(@"enter_ip_hint")
            attributes:@{ NSForegroundColorAttributeName : TEXT_SUB_COLOR }];
    _ipField.keyboardType = UIKeyboardTypeURL;
    _ipField.keyboardAppearance = [Theme isDark] ? UIKeyboardAppearanceDark : UIKeyboardAppearanceLight;
    _ipField.autocorrectionType = UITextAutocorrectionTypeNo;
    _ipField.autocapitalizationType = UITextAutocapitalizationTypeNone;
    _ipField.returnKeyType = UIReturnKeyGo;
    _ipField.clearButtonMode = UITextFieldViewModeWhileEditing;
    _ipField.tintColor = ACCENT_COLOR;
    _ipField.delegate = self;
    _ipField.text = [[NSUserDefaults standardUserDefaults] stringForKey:kLastIP];
    [_ipBar addSubview:_ipField];

    _connectButton = [UIButton buttonWithType:UIButtonTypeCustom];
    [_connectButton setTitle:L(@"connect") forState:UIControlStateNormal];
    [_connectButton setTitleColor:[UIColor whiteColor] forState:UIControlStateNormal];
    _connectButton.titleLabel.font = [UIFont boldSystemFontOfSize:15];
    _connectButton.backgroundColor = ACCENT_COLOR;
    _connectButton.layer.cornerRadius = 10;
    [_connectButton addTarget:self action:@selector(startConnect) forControlEvents:UIControlEventTouchUpInside];
    [_ipBar addSubview:_connectButton];

    _sectionLabel = [[UILabel alloc] init];
    _sectionLabel.text = @"DEVICES ON NETWORK";
    _sectionLabel.textColor = TEXT_SUB_COLOR;
    _sectionLabel.font = [UIFont boldSystemFontOfSize:11];
    [self.view addSubview:_sectionLabel];

    _listContainer = [[UIView alloc] init];
    _listContainer.backgroundColor = CARD_COLOR;
    _listContainer.layer.cornerRadius = 14;
    _listContainer.clipsToBounds = YES;
    [self.view addSubview:_listContainer];

    _searchingRow = [[UIView alloc] init];
    [_listContainer addSubview:_searchingRow];

    _scanSpinner = [[UIActivityIndicatorView alloc] initWithActivityIndicatorStyle:UIActivityIndicatorViewStyleWhite];
    _scanSpinner.color = TEXT_SUB_COLOR;
    [_scanSpinner startAnimating];
    [_searchingRow addSubview:_scanSpinner];

    _searching = [[UILabel alloc] init];
    _searching.text = L(@"searching");
    _searching.textColor = TEXT_SUB_COLOR;
    _searching.font = [UIFont systemFontOfSize:15];
    [_searchingRow addSubview:_searching];

    _listScroll = [[UIScrollView alloc] init];
    _listScroll.alwaysBounceVertical = NO;
    _listScroll.showsVerticalScrollIndicator = NO;
    [_listContainer addSubview:_listScroll];

    _spinner = [[UIActivityIndicatorView alloc] initWithActivityIndicatorStyle:UIActivityIndicatorViewStyleWhiteLarge];
    _spinner.color = [Theme isDark] ? [UIColor whiteColor] : TEXT_SUB_COLOR;
    _spinner.hidesWhenStopped = YES;
    _spinner.alpha = 0;
    [self.view addSubview:_spinner];

    _cancelButton = [UIButton buttonWithType:UIButtonTypeSystem];
    [_cancelButton setTitle:L(@"cancel") forState:UIControlStateNormal];
    _cancelButton.tintColor = TEXT_SUB_COLOR;
    _cancelButton.titleLabel.font = [UIFont systemFontOfSize:15];
    _cancelButton.alpha = 0;
    [_cancelButton addTarget:self action:@selector(cancelConnect) forControlEvents:UIControlEventTouchUpInside];
    [self.view addSubview:_cancelButton];

    _statusLabel = [[UILabel alloc] init];
    _statusLabel.textColor = TEXT_SUB_COLOR;
    _statusLabel.font = [UIFont systemFontOfSize:14];
    _statusLabel.textAlignment = NSTextAlignmentCenter;
    _statusLabel.numberOfLines = 2;
    _statusLabel.alpha = 0;
    [self.view addSubview:_statusLabel];

    _entries = @[];
    _discovery = [[Discovery alloc] init];
    __weak MainViewController *weakSelf = self;
    _discovery.onChange = ^(NSArray<NSDictionary *> *entries) {
        MainViewController *s = weakSelf;
        if (!s) return;
        s->_entries = entries;
        if (!s->_connecting) [s reloadList];
    };

    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(themeChanged) name:kThemeChangedNotification object:nil];
}

- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    [self.navigationController setNavigationBarHidden:YES animated:animated];
    [self applyTheme];
}

- (void)viewDidAppear:(BOOL)animated {
    [super viewDidAppear:animated];
    _entries = @[];
    if (!_connecting) [self reloadList];
    [_discovery start];
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
    [nc addObserver:self selector:@selector(appBecameActive) name:UIApplicationDidBecomeActiveNotification object:nil];
    [nc addObserver:self selector:@selector(appResigned) name:UIApplicationWillResignActiveNotification object:nil];
}

- (void)viewWillDisappear:(BOOL)animated {
    [super viewWillDisappear:animated];
    NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
    [nc removeObserver:self name:UIApplicationDidBecomeActiveNotification object:nil];
    [nc removeObserver:self name:UIApplicationWillResignActiveNotification object:nil];
    [_discovery stop];
    if (!_connecting) {
        _entries = @[];
        [self reloadList];
    }
}

- (void)appBecameActive { if (self.isViewLoaded && self.view.window) [_discovery start]; }
- (void)appResigned { [_discovery stop]; }

#pragma mark - Discovered server list

static const CGFloat kRowH = 58;

- (UILabel *)rowLabelWithSize:(CGFloat)size color:(UIColor *)color tag:(NSInteger)tag {
    UILabel *l = [[UILabel alloc] init];
    l.font = [UIFont systemFontOfSize:size];
    l.textColor = color;
    l.tag = tag;
    return l;
}

- (void)reloadList {
    for (UIView *v in [_listScroll.subviews copy]) [v removeFromSuperview];
    UIImage *glyph = [self displayGlyphImage];

    for (NSUInteger i = 0; i < _entries.count; i++) {
        NSDictionary *e = _entries[i];
        UIView *row = [[UIView alloc] init];
        row.backgroundColor = [UIColor clearColor];
        row.accessibilityIdentifier = e[@"ip"];

        UIImageView *iv = [[UIImageView alloc] initWithImage:glyph];
        iv.tag = 4;
        iv.contentMode = UIViewContentModeScaleAspectFit;
        [row addSubview:iv];

        UILabel *name = [self rowLabelWithSize:16 color:TEXT_COLOR tag:1];
        name.text = [e[@"name"] length] ? e[@"name"] : @"PC";
        [row addSubview:name];

        UILabel *ip = [self rowLabelWithSize:12 color:TEXT_SUB_COLOR tag:2];
        ip.text = e[@"ip"];
        [row addSubview:ip];

        UIButton *b = [UIButton buttonWithType:UIButtonTypeCustom];
        b.tag = 3;
        [b setTitle:L(@"connect") forState:UIControlStateNormal];
        [b setTitleColor:TEXT_COLOR forState:UIControlStateNormal];
        b.titleLabel.font = [UIFont boldSystemFontOfSize:13];
        b.backgroundColor = SURFACE_COLOR;
        b.layer.cornerRadius = 15;
        [b addTarget:self action:@selector(rowConnectTapped:) forControlEvents:UIControlEventTouchUpInside];
        [row addSubview:b];

        UIView *sep = [[UIView alloc] init];
        sep.tag = 5;
        sep.backgroundColor = SEPARATOR_COLOR;
        sep.hidden = (i == _entries.count - 1);
        [row addSubview:sep];

        [_listScroll addSubview:row];
    }
    _searchingRow.hidden = _entries.count > 0;
    _listScroll.hidden = _entries.count == 0;
    [self.view setNeedsLayout];
}

- (void)layoutRow:(UIView *)row width:(CGFloat)w {
    const CGFloat bw = 78;
    [row viewWithTag:4].frame = CGRectMake(14, (kRowH - 22) / 2, 22, 22);
    [row viewWithTag:3].frame = CGRectMake(w - 14 - bw, (kRowH - 30) / 2, bw, 30);
    CGFloat tx = 48;
    CGFloat tw = MAX(40, w - 14 - bw - 10 - tx);
    [row viewWithTag:1].frame = CGRectMake(tx, 10, tw, 20);
    [row viewWithTag:2].frame = CGRectMake(tx, 31, tw, 16);
    CGFloat px = HAIRLINE_PX;
    [row viewWithTag:5].frame = CGRectMake(tx, kRowH - px, MAX(0, w - tx), px);
}

- (void)rowConnectTapped:(UIButton *)sender {
    UIView *row = sender.superview;
    [self beginConnectToHost:row.accessibilityIdentifier row:row];
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGFloat W = self.view.bounds.size.width, H = self.view.bounds.size.height;
    CGFloat topInset = self.topLayoutGuide.length;
    _settingsButton.frame = CGRectMake(W - 44 - 12, topInset + 10, 44, 44);

    if (_connecting) return;

    CGFloat cw = 0;
    if (W > H && H < 500) {
        CGFloat half = W / 2;
        cw = MIN(300, half - 28);
        CGFloat leftX = (half - cw) / 2;
        CGFloat leftH = 58 + 10 + 24 + 18 + 48;
        CGFloat t = MAX(topInset + 14, (H - leftH) / 2);

        _logo.frame = CGRectMake(leftX + (cw - 64) / 2, t, 64, 58);
        _titleLabel.font = [UIFont boldSystemFontOfSize:20];
        _titleLabel.frame = CGRectMake(leftX, t + 58 + 10, cw, 24);

        CGFloat barY = t + 58 + 10 + 24 + 18;
        _ipBar.frame = CGRectMake(leftX, barY, cw, 48);
        _ipField.frame = CGRectMake(14, 0, cw - 14 - 88 - 10, 48);
        _connectButton.frame = CGRectMake(cw - 88 - 5, 5, 88, 38);

        CGFloat rightX = half + leftX;
        CGFloat secY = topInset + 56;
        _sectionLabel.frame = CGRectMake(rightX + 4, secY, cw - 8, 16);
        CGFloat listTop = secY + 22;
        CGFloat maxListH = MAX(54, H - listTop - 12);
        CGFloat contentH = _entries.count > 0 ? MIN(maxListH, (CGFloat)_entries.count * kRowH) : 54;
        _listContainer.frame = CGRectMake(rightX, listTop, cw, contentH);
    } else {
        cw = MIN(360, W - 40);
        CGFloat x = (W - cw) / 2;
        CGFloat blockH = 92 + 12 + 32 + 24 + 50;
        CGFloat top = MAX(topInset + 38, H * 0.34 - blockH / 2);

        _logo.frame = CGRectMake((W - 96) / 2, top, 96, 92);
        _titleLabel.font = [UIFont boldSystemFontOfSize:26];
        _titleLabel.frame = CGRectMake(20, top + 92 + 12, W - 40, 32);

        CGFloat barY = top + 92 + 12 + 32 + 24;
        _ipBar.frame = CGRectMake(x, barY, cw, 50);
        _ipField.frame = CGRectMake(16, 0, cw - 16 - 92 - 10, 50);
        _connectButton.frame = CGRectMake(cw - 92 - 5, 5, 92, 40);

        CGFloat secY = CGRectGetMaxY(_ipBar.frame) + 26;
        _sectionLabel.frame = CGRectMake(x + 4, secY, cw - 8, 16);
        CGFloat listTop = secY + 22;
        CGFloat maxListH = MAX(54, H - listTop - 16);
        CGFloat contentH = _entries.count > 0 ? MIN(maxListH, (CGFloat)_entries.count * kRowH) : 54;
        _listContainer.frame = CGRectMake(x, listTop, cw, contentH);
    }

    _searchingRow.frame = _listContainer.bounds;
    _scanSpinner.center = CGPointMake(26, 27);
    _searching.frame = CGRectMake(48, 0, MAX(60, cw - 60), 54);

    _listScroll.frame = _listContainer.bounds;
    CGFloat y = 0;
    for (UIView *row in _listScroll.subviews) {
        row.frame = CGRectMake(0, y, cw, kRowH);
        [self layoutRow:row width:cw];
        y += kRowH;
    }
    _listScroll.contentSize = CGSizeMake(cw, y);
}

- (BOOL)textFieldShouldReturn:(UITextField *)textField {
    [self startConnect];
    return NO;
}

- (void)cancelConnect {
    if (!_connecting) return;
    _attempt++;
    [self animateBackFromConnecting];
}

- (void)openSettings {
    [self.navigationController pushViewController:[[SettingsViewController alloc] init] animated:YES];
}

#pragma mark - Connecting

- (void)startConnect {
    NSString *host = [_ipField.text stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    if (host.length == 0) {
        [Toaster show:L(@"error_empty_ip") duration:2];
        return;
    }
    [self beginConnectToHost:host row:nil];
}

- (void)beginConnectToHost:(NSString *)host row:(UIView *)row {
    if (_connecting) return;
    _connecting = YES;
    [[NSUserDefaults standardUserDefaults] setObject:host forKey:kLastIP];
    if (row != nil) _ipField.text = host;
    [_ipField resignFirstResponder];

    const int myId = ++_attempt;
    [self animateToConnectingWithRow:row];
    [self runConnectToHost:host pin:[self savedPinForHost:host] attempt:myId];
}

- (void)runConnectToHost:(NSString *)host pin:(NSString *)pin attempt:(int)myId {
    __weak MainViewController *weakSelf = self;
    const BOOL useH264 = [[NSUserDefaults standardUserDefaults] boolForKey:kUseH264Key];
    CGSize px = [UIScreen mainScreen].nativeBounds.size;
    const BOOL autoRes = [[NSUserDefaults standardUserDefaults] boolForKey:kAutoResKey];
    const BOOL portrait = autoRes && [[NSUserDefaults standardUserDefaults] boolForKey:kAutoRotateKey]
                          && UIInterfaceOrientationIsPortrait([UIApplication sharedApplication].statusBarOrientation);
    const int longSide = (int)MAX(px.width, px.height), shortSide = (int)MIN(px.width, px.height);
    const int devW = autoRes ? (portrait ? shortSide : longSide) : 0;
    const int devH = autoRes ? (portrait ? longSide : shortSide) : 0;
    dispatch_async(dispatch_get_global_queue(DISPATCH_QUEUE_PRIORITY_DEFAULT, 0), ^{
        int cfd = -1;
        ControlStatus status = ControlConnect(host, devW, devH, pin, ^BOOL {
            MainViewController *s = weakSelf;
            return s == nil || s->_attempt != myId;
        }, ^{
            dispatch_async(dispatch_get_main_queue(), ^{
                MainViewController *s = weakSelf;
                if (s == nil || s->_attempt != myId) return;
                s->_statusLabel.text = L(@"waiting_approval");
                [UIView animateWithDuration:0.2 animations:^{ s->_statusLabel.alpha = 1; }];
            });
        }, &cfd);
        int fd = -1;
        if (status == ControlStatusOK || status == ControlStatusUnreachable) {
            fd = NetConnect(host, useH264 ? H264_PORT : MONITOR_PORT, 5000);
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            [weakSelf connectFinished:fd control:cfd status:status host:host pin:pin attempt:myId h264:useH264];
        });
    });
}

- (void)connectFinished:(int)fd control:(int)cfd status:(ControlStatus)status host:(NSString *)host pin:(NSString *)pin
                attempt:(int)attemptId h264:(BOOL)useH264 {
    if (attemptId != _attempt) {
        NetClose(fd);
        if (cfd >= 0) NetClose(cfd);
        return;
    }
    if (status == ControlStatusNeedPin || status == ControlStatusWrongPin) {
        if (status == ControlStatusWrongPin) [self savePin:nil forHost:host];
        [self promptPinForHost:host wrong:status == ControlStatusWrongPin attempt:attemptId];
        return;
    }
    NSString *failure = [self failureMessageForStatus:status];
    if (failure != nil || fd < 0) {
        if (cfd >= 0) NetClose(cfd);
        NetClose(fd);
        [Toaster show:failure ?: L(@"error_connect_failed") duration:3.5];
        [self animateBackFromConnecting];
        return;
    }
    if (status == ControlStatusOK && pin.length > 0) [self savePin:pin forHost:host];
    StreamViewController *vc = [[StreamViewController alloc] initWithHost:host socketFD:fd h264:useH264];
    vc.controlFD = cfd;
    [self presentViewController:vc animated:YES completion:^{
        [self resetConnectUI];
    }];
}

- (NSString *)failureMessageForStatus:(ControlStatus)status {
    switch (status) {
        case ControlStatusLocked: return L(@"error_pin_locked");
        case ControlStatusDenied: return L(@"error_denied");
        case ControlStatusTimeout: return L(@"error_approve_timeout");
        case ControlStatusNoUI: return L(@"error_no_ui");
        case ControlStatusFailed: return L(@"error_connect_failed");
        default: return nil;
    }
}

#pragma mark - PIN

- (NSString *)savedPinForHost:(NSString *)host {
    NSDictionary *pins = [[NSUserDefaults standardUserDefaults] dictionaryForKey:kPinsKey];
    return pins[host];
}

- (void)savePin:(NSString *)pin forHost:(NSString *)host {
    NSUserDefaults *d = [NSUserDefaults standardUserDefaults];
    NSMutableDictionary *pins = [[d dictionaryForKey:kPinsKey] mutableCopy] ?: [NSMutableDictionary dictionary];
    if (pin.length > 0) pins[host] = pin; else [pins removeObjectForKey:host];
    [d setObject:pins forKey:kPinsKey];
}

- (void)promptPinForHost:(NSString *)host wrong:(BOOL)wrong attempt:(int)attemptId {
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:L(@"pin_title")
                                                                   message:wrong ? L(@"pin_wrong") : L(@"pin_message")
                                                            preferredStyle:UIAlertControllerStyleAlert];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.placeholder = L(@"pin_hint");
        field.secureTextEntry = YES;
        field.keyboardType = UIKeyboardTypeASCIICapable;
        field.autocorrectionType = UITextAutocorrectionTypeNo;
        field.autocapitalizationType = UITextAutocapitalizationTypeNone;
    }];
    __weak MainViewController *weakSelf = self;
    __weak UIAlertController *weakAlert = alert;
    [alert addAction:[UIAlertAction actionWithTitle:L(@"cancel") style:UIAlertActionStyleCancel handler:^(UIAlertAction *a) {
        MainViewController *s = weakSelf;
        if (s != nil && s->_attempt == attemptId) [s animateBackFromConnecting];
    }]];
    [alert addAction:[UIAlertAction actionWithTitle:L(@"connect") style:UIAlertActionStyleDefault handler:^(UIAlertAction *a) {
        MainViewController *s = weakSelf;
        if (s == nil || s->_attempt != attemptId) return;
        NSString *entered = weakAlert.textFields.firstObject.text;
        if (entered.length == 0) {
            [s animateBackFromConnecting];
            return;
        }
        [s runConnectToHost:host pin:entered attempt:attemptId];
    }]];
    [self presentViewController:alert animated:YES completion:nil];
}

#pragma mark - Connect animation

- (CGRect)targetRowFrame {
    return CGRectMake(_ipBar.frame.origin.x, _ipBar.frame.origin.y, _ipBar.frame.size.width, kRowH);
}

- (void)animateToConnectingWithRow:(UIView *)row {
    _ipField.userInteractionEnabled = NO;
    const CGFloat W = self.view.bounds.size.width;
    const CGFloat cx = row != nil ? _ipBar.center.x : W / 2;
    const CGFloat spinnerY = CGRectGetMaxY(_ipBar.frame) + 36;
    _spinner.center = CGPointMake(cx, spinnerY);
    _cancelButton.frame = CGRectMake(cx - 60, spinnerY + 30, 120, 36);
    const CGFloat labelY = MIN(spinnerY + 70, self.view.bounds.size.height - 48);
    _statusLabel.frame = CGRectMake(20, labelY, W - 40, 40);
    _statusLabel.alpha = 0;
    [_spinner startAnimating];
    _spinner.alpha = 0;

    CGRect target = [self targetRowFrame];
    if (row != nil) {
        _movingRow = row;
        _movingRowHome = row.frame;
        CGRect inSelf = [_listScroll convertRect:row.frame toView:self.view];
        [row removeFromSuperview];
        row.frame = inSelf;
        row.backgroundColor = CARD_COLOR;
        row.layer.cornerRadius = 14;
        [row viewWithTag:5].hidden = YES;
        [self.view addSubview:row];
        [row viewWithTag:3].userInteractionEnabled = NO;
    }
    [UIView animateWithDuration:0.22 animations:^{
        if (row != nil) self->_ipBar.alpha = 0;
        self->_connectButton.alpha = row != nil ? 1 : 0.45;
        self->_listContainer.alpha = 0;
        self->_sectionLabel.alpha = 0;
    }];
    [UIView animateWithDuration:0.4 delay:0 options:UIViewAnimationOptionCurveEaseInOut animations:^{
        if (row != nil) {
            row.frame = target;
            [self layoutRow:row width:target.size.width];
        }
    } completion:^(BOOL f) {
        if (!self->_connecting) return;
        [UIView animateWithDuration:0.2 animations:^{
            self->_spinner.alpha = 1;
            self->_cancelButton.alpha = 1;
        }];
    }];
}

- (void)animateBackFromConnecting {
    UIView *row = _movingRow;
    [UIView animateWithDuration:0.15 animations:^{
        self->_spinner.alpha = 0;
        self->_cancelButton.alpha = 0;
        self->_statusLabel.alpha = 0;
    }];
    CGRect home = row != nil ? [_listScroll convertRect:_movingRowHome toView:self.view] : CGRectZero;
    [UIView animateWithDuration:0.4 delay:0.1 options:UIViewAnimationOptionCurveEaseInOut animations:^{
        if (row != nil) {
            row.frame = home;
            [self layoutRow:row width:home.size.width];
        }
    } completion:^(BOOL f) {
        [self resetConnectUI];
    }];
    [UIView animateWithDuration:0.25 delay:0.25 options:0 animations:^{
        self->_ipBar.alpha = 1;
        self->_connectButton.alpha = 1;
        self->_listContainer.alpha = 1;
        self->_sectionLabel.alpha = 1;
    } completion:nil];
}

- (void)resetConnectUI {
    [_movingRow removeFromSuperview];
    _movingRow = nil;
    _connecting = NO;
    _ipBar.alpha = _connectButton.alpha = _listContainer.alpha = _sectionLabel.alpha = 1;
    _ipField.userInteractionEnabled = YES;
    [_spinner stopAnimating];
    _spinner.alpha = 0;
    _cancelButton.alpha = 0;
    _statusLabel.alpha = 0;
    [self reloadList];
}

@end
