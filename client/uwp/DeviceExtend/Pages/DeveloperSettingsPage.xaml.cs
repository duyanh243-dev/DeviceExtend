using System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media.Animation;
using Windows.UI.Xaml.Navigation;

namespace DeviceExtend
{
    public sealed partial class DeveloperSettingsPage : Page
    {
        private bool _loading = true;

        public DeveloperSettingsPage()
        {
            InitializeComponent();
            TitleText.Text = Res.Get("dev_settings");
            SetupSwitch(DevModeTitle, DevModeSwitch, "dev_mode_switch");
            SetupSwitch(KeepVideoTitle, KeepVideoSwitch, "dev_keep_video_off");
        }

        private static void SetupSwitch(TextBlock title, ToggleSwitch s, string key)
        {
            title.Text = Res.Get(key);
            s.OnContent = "";
            s.OffContent = "";
        }

        protected override void OnNavigatedTo(NavigationEventArgs e)
        {
            base.OnNavigatedTo(e);
            _loading = true;
            DevModeSwitch.IsOn = AppSettings.DevMode;
            KeepVideoSwitch.IsOn = AppSettings.KeepVideoScreenOff;
            UpdateKeepVideoEnabled(AppSettings.DevMode, false);
            _loading = false;
            FluentPageSlide.SlideIn(RootGrid, true);
        }

        private void UpdateKeepVideoEnabled(bool enabled, bool animate)
        {
            KeepVideoSwitch.IsEnabled = enabled;
            double target = enabled ? 1.0 : 0.45;
            if (!animate)
            {
                KeepVideoCard.Opacity = target;
                return;
            }
            var sb = new Storyboard();
            var anim = new DoubleAnimation
            {
                To = target,
                Duration = TimeSpan.FromMilliseconds(180),
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            };
            Storyboard.SetTarget(anim, KeepVideoCard);
            Storyboard.SetTargetProperty(anim, "Opacity");
            sb.Children.Add(anim);
            sb.Begin();
        }

        private void Switch_Toggled(object sender, RoutedEventArgs e)
        {
            if (_loading) return;
            if (sender == DevModeSwitch)
            {
                AppSettings.DevMode = DevModeSwitch.IsOn;
                UpdateKeepVideoEnabled(DevModeSwitch.IsOn, true);
            }
            else if (sender == KeepVideoSwitch)
            {
                AppSettings.KeepVideoScreenOff = KeepVideoSwitch.IsOn;
            }
        }
    }
}
