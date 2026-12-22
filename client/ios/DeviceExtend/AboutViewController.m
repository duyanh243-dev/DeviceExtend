#import "AboutViewController.h"
#import "Toaster.h"
#import "Config.h"

static NSString *const kChangelog =
    @"Build 16 - Discovery protocol renamed to DEVICEEXTEND\n"
    @"Build 15 - Renamed to DeviceExtend; reports battery to the PC; handles Disconnect from the PC\n"
    @"Build 14 - Connection security: PIN and approval on the computer\n"
    @"Build 13 - New app icon, home logo, settings icon and menu icon\n"
    @"Build 12 - Home page two-column layout on short landscape screens (iPhone); draggable disconnect button\n"
    @"Build 11 - Auto-discovery of servers (UDP 1219) with connect animation\n"
    @"Build 10 - Menu arrows redrawn (down when closed, up when open)\n"
    @"Build 9 - Settings menus (Select decoder, Interactive mode), new About page\n"
    @"Build 8 - Auto-rotate sync (Experimental): PC display rotates 0/90 with the device\n"
    @"Build 7 - iPhone/iPod app icons (resized from the iPad icon)\n"
    @"Build 6 - Automatic resolution (app reports its screen to the server); installable on iPhone/iPod; dev overlay shows all audio lines\n"
    @"Build 5 - About screen with build number and changelog\n"
    @"Build 4 - Now Playing controls (Control Center / lock screen), audio session diagnostics\n"
    @"Build 3 - App Developer Settings; pause video while the screen is off\n"
    @"Build 2 - Background audio, audio auto-restart, session-wide stall counters\n"
    @"Build 1 - H.264, touch mode, audio, developer mode";

@interface AboutViewController () {
    NSInteger _taps;
    UILabel *_title, *_version;
    UIScrollView *_scroll;
    UIView *_missionCard, *_linksCard, *_changelogCard;
    UILabel *_body, *_ghLabel, *_donateLabel, *_changelogHeader;
    UIButton *_ghButton, *_donateButton;
    UITextView *_changelog;
}
@end

@implementation AboutViewController

- (UIStatusBarStyle)preferredStatusBarStyle {
    return [Theme isDark] ? UIStatusBarStyleLightContent : UIStatusBarStyleDefault;
}

- (BOOL)devModeOn { return [[NSUserDefaults standardUserDefaults] boolForKey:kDevModeKey]; }

- (UIButton *)linkButtonWithTitle:(NSString *)title {
    UIButton *b = [UIButton buttonWithType:UIButtonTypeSystem];
    [b setTitle:title forState:UIControlStateNormal];
    b.titleLabel.font = [UIFont systemFontOfSize:15];
    b.tintColor = ACCENT_COLOR;
    b.contentHorizontalAlignment = UIControlContentHorizontalAlignmentRight;
    return b;
}

- (void)applyTheme {
    self.view.backgroundColor = BG_COLOR;
    _title.textColor = TEXT_COLOR;
    _version.textColor = TEXT_SUB_COLOR;
    _missionCard.backgroundColor = CARD_COLOR;

    NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
    ps.alignment = NSTextAlignmentJustified;
    ps.lineBreakMode = NSLineBreakByWordWrapping;
    ps.lineSpacing = 3;
    _body.attributedText = [[NSAttributedString alloc] initWithString:L(@"about_body") attributes:@{
        NSFontAttributeName: [UIFont systemFontOfSize:15],
        NSForegroundColorAttributeName: TEXT_BODY_COLOR,
        NSParagraphStyleAttributeName: ps,
        NSBaselineOffsetAttributeName: @0 }];

    _linksCard.backgroundColor = CARD_COLOR;
    _ghLabel.textColor = TEXT_COLOR;
    _ghButton.tintColor = ACCENT_COLOR;
    [_linksCard viewWithTag:99].backgroundColor = SEPARATOR_COLOR;
    _donateLabel.textColor = TEXT_COLOR;
    _donateButton.tintColor = ACCENT_COLOR;

    _changelogCard.backgroundColor = CARD_COLOR;
    _changelogHeader.textColor = TEXT_SUB_COLOR;
    _changelog.textColor = CHANGELOG_TEXT_COLOR;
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
    self.title = L(@"about");
    self.view.backgroundColor = BG_COLOR;

    _title = [[UILabel alloc] init];
    _title.text = @"DeviceExtend";
    _title.textColor = TEXT_COLOR;
    _title.font = [UIFont boldSystemFontOfSize:26];
    _title.textAlignment = NSTextAlignmentCenter;
    [self.view addSubview:_title];

    _version = [[UILabel alloc] init];
    _version.textColor = TEXT_SUB_COLOR;
    _version.font = [UIFont systemFontOfSize:13];
    _version.textAlignment = NSTextAlignmentCenter;
    _version.userInteractionEnabled = YES;
    [_version addGestureRecognizer:[[UITapGestureRecognizer alloc] initWithTarget:self action:@selector(versionTapped)]];
    [self.view addSubview:_version];

    _scroll = [[UIScrollView alloc] init];
    _scroll.alwaysBounceVertical = YES;
    [self.view addSubview:_scroll];

    _missionCard = [[UIView alloc] init];
    _missionCard.backgroundColor = CARD_COLOR;
    _missionCard.layer.cornerRadius = 12;
    [_scroll addSubview:_missionCard];

    _body = [[UILabel alloc] init];
    _body.numberOfLines = 0;
    [_missionCard addSubview:_body];

    _linksCard = [[UIView alloc] init];
    _linksCard.backgroundColor = CARD_COLOR;
    _linksCard.layer.cornerRadius = 12;
    [_scroll addSubview:_linksCard];

    _ghLabel = [[UILabel alloc] init];
    _ghLabel.text = L(@"about_github");
    _ghLabel.textColor = TEXT_COLOR;
    _ghLabel.font = [UIFont systemFontOfSize:16];
    [_linksCard addSubview:_ghLabel];
    _ghButton = [self linkButtonWithTitle:L(@"about_github_name")];
    [_ghButton addTarget:self action:@selector(openGitHub) forControlEvents:UIControlEventTouchUpInside];
    [_linksCard addSubview:_ghButton];

    UIView *div = [[UIView alloc] init];
    div.tag = 99;
    div.backgroundColor = SEPARATOR_COLOR;
    [_linksCard addSubview:div];

    _donateLabel = [[UILabel alloc] init];
    _donateLabel.text = L(@"about_donate");
    _donateLabel.textColor = TEXT_COLOR;
    _donateLabel.font = [UIFont systemFontOfSize:16];
    [_linksCard addSubview:_donateLabel];
    _donateButton = [self linkButtonWithTitle:L(@"about_donate_name")];
    [_linksCard addSubview:_donateButton];

    _changelogCard = [[UIView alloc] init];
    _changelogCard.backgroundColor = CARD_COLOR;
    _changelogCard.layer.cornerRadius = 12;
    [self.view addSubview:_changelogCard];

    _changelogHeader = [[UILabel alloc] init];
    _changelogHeader.text = @"CHANGELOG";
    _changelogHeader.textColor = TEXT_SUB_COLOR;
    _changelogHeader.font = [UIFont boldSystemFontOfSize:11];
    [_changelogCard addSubview:_changelogHeader];

    _changelog = [[UITextView alloc] init];
    _changelog.text = kChangelog;
    _changelog.editable = NO;
    _changelog.scrollEnabled = YES;
    _changelog.alwaysBounceVertical = YES;
    _changelog.backgroundColor = [UIColor clearColor];
    _changelog.textColor = CHANGELOG_TEXT_COLOR;
    _changelog.font = [UIFont systemFontOfSize:12];
    [_changelogCard addSubview:_changelog];

    _taps = [self devModeOn] ? 5 : 0;
    [self applyTheme];
    [self refreshMode];
    [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(themeChanged) name:kThemeChangedNotification object:nil];
}

- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    [self applyTheme];
    [self refreshMode];
}

- (void)refreshMode {
    BOOL dev = [self devModeOn];
    NSDictionary *info = [[NSBundle mainBundle] infoDictionary];
    NSString *ver = info[@"CFBundleShortVersionString"];
    _version.text = dev ? [NSString stringWithFormat:@"Build %@ (v%@)", info[@"CFBundleVersion"], ver]
                        : [NSString stringWithFormat:@"v%@", ver];
    _scroll.hidden = dev;
    _changelogCard.hidden = !dev;
    [self.view setNeedsLayout];
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGFloat w = self.view.bounds.size.width, h = self.view.bounds.size.height;
    CGFloat titleY = self.topLayoutGuide.length + (h < 420 ? 14 : 22);
    _title.frame = CGRectMake(0, titleY, w, 30);
    _version.frame = CGRectMake(0, titleY + 34, w, 20);

    CGFloat y0 = CGRectGetMaxY(_version.frame) + 18;
    CGFloat margin = w < 400 ? 16 : 24;
    CGFloat cardW = MIN(520, w - 2 * margin);
    CGFloat cx = (w - cardW) / 2;

    _changelogCard.frame = CGRectMake(cx, y0, cardW, MAX(60, h - y0 - 16));
    _changelogHeader.frame = CGRectMake(16, 12, cardW - 32, 16);
    _changelog.frame = CGRectMake(12, 30, cardW - 24, MAX(30, _changelogCard.bounds.size.height - 40));

    _scroll.frame = CGRectMake(0, y0, w, MAX(40, h - y0));
    CGSize bs = [_body sizeThatFits:CGSizeMake(cardW - 32, CGFLOAT_MAX)];
    CGFloat mH = ceil(bs.height) + 32;
    _missionCard.frame = CGRectMake(cx, 0, cardW, mH);
    _body.frame = CGRectMake(16, 16, cardW - 32, ceil(bs.height));

    CGFloat lY = mH + 14;
    CGFloat px = HAIRLINE_PX;
    _linksCard.frame = CGRectMake(cx, lY, cardW, 96.0 + px);
    _ghLabel.frame = CGRectMake(16, 0, 90, 48);
    _ghButton.frame = CGRectMake(110, 0, cardW - 126, 48);
    [_linksCard viewWithTag:99].frame = CGRectMake(16, 48.0, cardW - 16, px);
    _donateLabel.frame = CGRectMake(16, 48.0 + px, 90, 48);
    _donateButton.frame = CGRectMake(110, 48.0 + px, cardW - 126, 48);
    _scroll.contentSize = CGSizeMake(w, CGRectGetMaxY(_linksCard.frame) + 24);
}

- (void)openGitHub {
    [[UIApplication sharedApplication] openURL:[NSURL URLWithString:@"https://github.com/duyanh243-dev"]];
}

- (void)versionTapped {
    NSUserDefaults *d = [NSUserDefaults standardUserDefaults];
    _taps++;
    if (_taps < 5) return;
    if (![d boolForKey:kDevModeKey]) {
        [d setBool:YES forKey:kDevModeKey];
        [Toaster show:L(@"dev_mode_on") duration:3];
        [self refreshMode];
    } else if (_taps > 5) {
        [Toaster show:L(@"dev_mode_already") duration:3];
    }
}

@end
